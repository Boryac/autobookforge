//! Trusted Windows-only ingress for the native preview bundle, not a Tauri command.
//! No filesystem paths originate in JavaScript and this module never writes.
//! Consumers must still review the returned in-memory snapshot through
//! WholeBookPreviewSession before build, and separately authorize any save.
//! Windows Shell may show other locations; the local grant starts only when a
//! fixed NTFS directory is actually opened and verified after the selection.
//! Capture pins and checks individual member handles, not an atomic filesystem
//! copy. Give native confirmation for the captured receipt, not the picked name.

use std::{
    fs::{File, OpenOptions},
    io::Read,
    mem::size_of,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Path, PathBuf},
};

use abf_export::{
    met_figure_asset_key, validate_editorial_texture, ChapterOpenerAsset, FigurePlacement,
    EpubExporter, WholeBookEdition, WholeBookOptions, WholeBookSource,
};
use abf_ingest::structure::HeadingPolicy;
use abf_layout::{classical_plan::ClassicalChapterPlan, LayoutSettings};
use abf_studio_core::whole_book_preview::{
    SelectedWholeBookFigure, SelectedWholeBookOpener, SelectedWholeBookSnapshot,
};
use abf_visual::offline_cover::CoverDirection;
use serde::Deserialize;
use windows::{
    core::{w, HRESULT, PCWSTR, PWSTR},
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            NtCreateFile, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN,
            FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
        },
    },
    Win32::{
        Foundation::{
            ERROR_CANCELLED, HANDLE, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE, UNICODE_STRING,
        },
        Storage::FileSystem::{
            GetDriveTypeW, GetFileInformationByHandle, GetFileType, GetFinalPathNameByHandleW,
            GetVolumeInformationByHandleW, QueryDosDeviceW, BY_HANDLE_FILE_INFORMATION,
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_READ_DATA, FILE_SHARE_READ, FILE_TRAVERSE, FILE_TYPE_DISK, SYNCHRONIZE,
            VOLUME_NAME_DOS, VOLUME_NAME_NT,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            Threading::GetCurrentThreadId,
            WindowsProgramming::DRIVE_FIXED,
            IO::IO_STATUS_BLOCK,
        },
        UI::Shell::{
            FileOpenDialog, IFileOpenDialog, FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM,
            FOS_NOCHANGEDIR, FOS_NODEREFERENCELINKS, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
            SIGDN_FILESYSPATH,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
};

const MIB: usize = 1024 * 1024;
const MAX_JSON: usize = 128 * 1024;
const SOURCE: &str = "manuscript.md";
const MANIFEST: &str = "edition.json";
const BODY: &str = "figure.jpg";
const OPENER: &str = "opener.jpg";
const PAPER: &str = "paper.png";
const MOON_PLUM: &str = "half-title-moon-plum.jpg";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BundleError {
    PickerUnavailable,
    NotLocalFixedNtfs,
    UnsafeSelection,
    SlotUnavailable(&'static str),
    UnsafeSlot(&'static str),
    Oversized(&'static str),
    InvalidManifest,
    InvalidSource,
    InvalidAsset(&'static str),
}

impl std::fmt::Display for BundleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PickerUnavailable => {
                f.write_str("The native whole-book folder picker is unavailable.")
            }
            Self::NotLocalFixedNtfs => {
                f.write_str("Choose a book bundle below a fixed local NTFS drive.")
            }
            Self::UnsafeSelection => f.write_str(
                "The chosen folder cannot be used without following a redirected or unsafe path.",
            ),
            Self::SlotUnavailable(slot) => {
                write!(f, "Cannot open the required local bundle member {slot}.")
            }
            Self::UnsafeSlot(slot) => write!(
                f,
                "Bundle member {slot} is not an ordinary unlinked local file."
            ),
            Self::Oversized(slot) => write!(
                f,
                "Bundle member {slot} exceeds the native preview size limits."
            ),
            Self::InvalidManifest => {
                f.write_str("edition.json does not match native bundle schema version 1.")
            }
            Self::InvalidSource => f.write_str(
                "The manuscript bytes do not match the edition's reviewed source fingerprint.",
            ),
            Self::InvalidAsset(slot) => write!(
                f,
                "Bundle member {slot} is not the exact approved asset selected by the edition."
            ),
        }
    }
}
impl std::error::Error for BundleError {}

struct Sta;
impl Sta {
    fn initialize() -> Result<Self, BundleError> {
        // S_OK and S_FALSE both require a matching uninitialize; MTA fails closed.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map(|_| Self)
            .map_err(|_| BundleError::PickerUnavailable)
    }
}
impl Drop for Sta {
    fn drop(&mut self) {
        // This local guard is created, used and dropped synchronously on the same thread.
        unsafe { CoUninitialize() };
    }
}

struct ShellString(PWSTR);

impl Drop for ShellString {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 .0.cast())) };
    }
}

/// Invoke synchronously on the owning desktop thread. The result is a live
/// read-only directory capability and cannot be constructed from a caller path
/// outside this module. Cancel is distinct from a failed or refused selection.
pub(crate) fn pick_whole_book_bundle(
    owner: &tauri::WebviewWindow,
) -> Result<Option<PickedWholeBookBundle>, BundleError> {
    if owner.label() != "main" {
        return Err(BundleError::PickerUnavailable);
    }
    let hwnd = owner.hwnd().map_err(|_| BundleError::PickerUnavailable)?;
    // Require the actual native owner thread before entering a modal COM loop.
    if unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() } {
        return Err(BundleError::PickerUnavailable);
    }

    let picked = {
        let _sta = Sta::initialize()?;
        // Pointer and COM lifetime are owned by this synchronous STA scope; show uses HWND.
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| BundleError::PickerUnavailable)?;
            dialog
                .SetOptions(
                    FOS_PICKFOLDERS
                        | FOS_FORCEFILESYSTEM
                        | FOS_PATHMUSTEXIST
                        | FOS_NODEREFERENCELINKS
                        | FOS_DONTADDTORECENT
                        | FOS_NOCHANGEDIR,
                )
                .map_err(|_| BundleError::PickerUnavailable)?;
            dialog
                .SetTitle(w!("Choose a whole-book preview bundle folder"))
                .map_err(|_| BundleError::PickerUnavailable)?;
            if let Err(error) = dialog.Show(Some(hwnd)) {
                if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                    return Ok(None);
                }
                return Err(BundleError::PickerUnavailable);
            }
            let shell_item = dialog
                .GetResult()
                .map_err(|_| BundleError::PickerUnavailable)?;
            let name = ShellString(
                shell_item
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(|_| BundleError::UnsafeSelection)?,
            );
            if name.0.is_null() {
                return Err(BundleError::UnsafeSelection);
            }
            PathBuf::from(std::ffi::OsString::from_wide(name.0.as_wide()))
        }
    };
    PickedWholeBookBundle::open(&picked).map(Some)
}

/// No path leaves the picker boundary. An opened folder handle is required for
/// every file operation, even if the lexical directory is later manipulated.
pub(crate) struct PickedWholeBookBundle {
    // Holding ancestor handles denies rename/delete throughout capture.
    ancestry: Vec<File>,
    volume: u32,
}

fn local_components(path: &Path) -> Result<(u8, Vec<&str>), BundleError> {
    let s = path.to_str().ok_or(BundleError::UnsafeSelection)?;
    let prefix = s.as_bytes();
    if prefix.len() < 4 || !prefix[0].is_ascii_alphabetic() || prefix[1..3] != *b":\\" {
        return Err(BundleError::NotLocalFixedNtfs);
    }
    let components: Vec<_> = s[3..].split('\\').collect();
    if components.len() > 32 || components.iter().any(|name| !ordinary_component(name)) {
        return Err(BundleError::UnsafeSelection);
    }
    Ok((prefix[0].to_ascii_uppercase(), components))
}

fn ordinary_component(name: &str) -> bool {
    if name.is_empty()
        || name.encode_utf16().count() > 255
        || name.ends_with(['.', ' '])
        || name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|tail| {
            matches!(
                tail,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

fn identity(
    file: &File,
    directory: bool,
    volume: Option<u32>,
) -> Option<BY_HANDLE_FILE_INFORMATION> {
    let h = HANDLE(file.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // h is borrowed from a live owned handle; user-mode structs have exact SDK layouts.
    if unsafe { GetFileType(h) } != FILE_TYPE_DISK
        || unsafe { GetFileInformationByHandle(h, &mut info) }.is_err()
        || (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0
        || ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0) != directory
        || volume.is_some_and(|volume| volume != info.dwVolumeSerialNumber)
        || (!directory && info.nNumberOfLinks != 1)
    {
        return None;
    }
    Some(info)
}

fn open_relative(parent: &File, name: &str, directory: bool) -> Option<File> {
    if !ordinary_component(name) {
        return None;
    }
    let mut name: Vec<u16> = name.encode_utf16().collect();
    let len = (name.len() * 2) as u16;
    let unicode = UNICODE_STRING {
        Length: len,
        MaximumLength: len,
        Buffer: PWSTR(name.as_mut_ptr()),
    };
    let oa = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: HANDLE(parent.as_raw_handle()),
        ObjectName: &unicode,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        ..OBJECT_ATTRIBUTES::default()
    };
    let mut h = HANDLE::default();
    let mut io = IO_STATUS_BLOCK::default();
    let object = if directory {
        FILE_DIRECTORY_FILE
    } else {
        FILE_NON_DIRECTORY_FILE
    };
    let access = if directory {
        FILE_TRAVERSE
    } else {
        FILE_READ_DATA
    };
    // The name is one validated relative component, not a path. No parent
    // prefixes are resolved again; the kernel is forbidden to reparse. Only
    // FILE_OPEN is permitted and read sharing excludes writers and rename.
    let status = unsafe {
        NtCreateFile(
            &mut h,
            access | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            &oa,
            &mut io,
            None,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            FILE_SHARE_READ,
            FILE_OPEN,
            object | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
            None,
            0,
        )
    };
    if !status.is_ok() || h.is_invalid() {
        return None;
    }
    // On success NtCreateFile transfers one owned kernel handle; File closes it.
    Some(unsafe { File::from_raw_handle(h.0) })
}

/// Optional read-only text import, using only the protected fixed-volume ancestry
/// and one relative EPUB leaf handle. No path is reopened by the parser.
pub(crate) fn inspect_epub_duplicate_notes(path: &str) -> Result<abf_studio_core::epub_note_review::EpubNoteIntake, String> {
    const MAX_NOTE_REVIEW: u64 = 32 * 1024 * 1024;
    let denied = || "Choose an ordinary .epub file (up to 32 MiB) inside a folder on a fixed local NTFS drive.".to_string();
    let selected = PathBuf::from(path.replace('/', "\\"));
    let (_, names) = local_components(&selected).map_err(|_| denied())?;
    let name = names.last().ok_or_else(denied)?;
    if !Path::new(name).extension().and_then(|ext| ext.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("epub")) {
        return Err(denied());
    }
    let bundle = PickedWholeBookBundle::open(selected.parent().ok_or_else(denied)?).map_err(|_| denied())?;
    let directory = bundle.ancestry.last().ok_or_else(denied)?;
    let file = open_relative(directory, name, false).ok_or_else(denied)?;
    let info = identity(&file, false, Some(bundle.volume)).ok_or_else(denied)?;
    let size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    let mut opened_name = [0u16; 8192];
    let n = unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut opened_name, VOLUME_NAME_DOS) } as usize;
    if size == 0 || size > MAX_NOTE_REVIEW || n == 0 || n >= opened_name.len()
        || !String::from_utf16_lossy(&opened_name[..n]).rsplit('\\').next().is_some_and(|s| s.eq_ignore_ascii_case(name))
    {
        return Err(denied());
    }
    let result = abf_studio_core::epub_note_review::inspect_open_epub_notes(file, Path::new(name));
    drop(bundle);
    result
}

impl PickedWholeBookBundle {
    fn open(path: &Path) -> Result<Self, BundleError> {
        let (drive, names) = local_components(path)?;
        let dos = [u16::from(drive), b':' as u16, 0];
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        let mut translated = [0u16; 1024];
        let translated_len =
            unsafe { QueryDosDeviceW(PCWSTR(dos.as_ptr()), Some(&mut translated)) } as usize;
        let target = if translated_len == 0 {
            None
        } else {
            let first = translated[..translated_len]
                .split(|&ch| ch == 0)
                .next()
                .unwrap_or_default();
            String::from_utf16(first).ok()
        };
        // Reject SUBST drives, DOS namespace alias redirections and network mappings,
        // not merely UNC syntax. Restrict the first release to fixed native NTFS.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED
            || !target
                .as_deref()
                .and_then(|s| s.strip_prefix(r"\Device\HarddiskVolume"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(BundleError::NotLocalFixedNtfs);
        }
        let root_path = PathBuf::from(std::ffi::OsString::from_wide(&root[..3]));
        let root_file = OpenOptions::new()
            .access_mode((FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE).0)
            .share_mode(FILE_SHARE_READ.0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(root_path)
            .map_err(|_| BundleError::NotLocalFixedNtfs)?;
        let volume = identity(&root_file, true, None)
            .ok_or(BundleError::NotLocalFixedNtfs)?
            .dwVolumeSerialNumber;
        let h = HANDLE(root_file.as_raw_handle());
        let mut final_path = [0u16; 16];
        let final_len =
            unsafe { GetFinalPathNameByHandleW(h, &mut final_path, VOLUME_NAME_DOS) } as usize;
        let mut fs_name = [0u16; 16];
        let fs_match =
            unsafe { GetVolumeInformationByHandleW(h, None, None, None, None, Some(&mut fs_name)) }
                .is_ok()
                && fs_name[..5] == [b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0];
        let expected = format!("\\\\?\\{}:\\", char::from(drive));
        // Guard the opened device identity as well as its DOS drive label, so
        // a concurrently remapped DOS alias cannot substitute a different root.
        let mut native_path = [0u16; 128];
        let native_len =
            unsafe { GetFinalPathNameByHandleW(h, &mut native_path, VOLUME_NAME_NT) } as usize;
        let same_device = target.as_deref().is_some_and(|device| {
            native_len > 0
                && native_len < native_path.len()
                && String::from_utf16_lossy(&native_path[..native_len])
                    .trim_end_matches('\\')
                    .eq_ignore_ascii_case(device)
        });
        if !fs_match
            || !same_device
            || final_len == 0
            || final_len >= final_path.len()
            || !String::from_utf16_lossy(&final_path[..final_len]).eq_ignore_ascii_case(&expected)
        {
            return Err(BundleError::NotLocalFixedNtfs);
        }
        let mut ancestry = vec![root_file];
        for component in names {
            let next = open_relative(
                ancestry.last().ok_or(BundleError::UnsafeSelection)?,
                component,
                true,
            )
            .ok_or(BundleError::UnsafeSelection)?;
            identity(&next, true, Some(volume)).ok_or(BundleError::UnsafeSelection)?;
            ancestry.push(next);
        }
        Ok(Self { ancestry, volume })
    }

    fn read_slot(&self, slot: &'static str, cap: usize) -> Result<Box<[u8]>, BundleError> {
        let folder = self.ancestry.last().ok_or(BundleError::UnsafeSelection)?;
        let file = open_relative(folder, slot, false).ok_or(BundleError::SlotUnavailable(slot))?;
        let info =
            identity(&file, false, Some(self.volume)).ok_or(BundleError::UnsafeSlot(slot))?;
        // Verify the opened member's actual long basename as well: a DOS
        // short-name alias must not create a differently named role.
        let mut final_name = [0u16; 8192];
        let h = HANDLE(file.as_raw_handle());
        let n = unsafe { GetFinalPathNameByHandleW(h, &mut final_name, VOLUME_NAME_DOS) } as usize;
        if n == 0
            || n >= final_name.len()
            || !String::from_utf16_lossy(&final_name[..n])
                .rsplit('\\')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(slot))
        {
            return Err(BundleError::UnsafeSlot(slot));
        }
        let len = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        if len == 0 || len > cap as u64 {
            return Err(BundleError::Oversized(slot));
        }
        let mut bytes = Vec::with_capacity(len as usize);
        (&file)
            .take(cap as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BundleError::SlotUnavailable(slot))?;
        if bytes.len() as u64 != len
            || identity(&file, false, Some(self.volume)).is_none()
            || identity(folder, true, Some(self.volume)).is_none()
        {
            return Err(BundleError::UnsafeSlot(slot));
        }
        Ok(bytes.into_boxed_slice())
    }

    /// Consumes the one native selected folder capability. Only manifest-declared
    /// fixed slots are read; path-looking JSON is not part of the format.
    pub(crate) fn capture(self) -> Result<SelectedWholeBookSnapshot, BundleError> {
        let manifest: Edition = serde_json::from_slice(&self.read_slot(MANIFEST, MAX_JSON)?)
            .map_err(|_| BundleError::InvalidManifest)?;
        if manifest.schema_version != 1 {
            return Err(BundleError::InvalidManifest);
        }
        let manuscript = self.read_slot(SOURCE, 8 * MIB)?;
        manifest
            .source
            .metadata_for_bytes(&manuscript, &Default::default())
            .map_err(|_| BundleError::InvalidSource)?;
        let figures = manifest
            .figures
            .map(|figure| {
                let key = match figure.asset_key {
                    BodyAsset::Met70033 => "met-70033",
                    BodyAsset::Met54400 => "met-54400",
                };
                let bytes = self.read_slot(BODY, 8 * MIB)?;
                if met_figure_asset_key(&bytes).ok() != Some(key) {
                    return Err(BundleError::InvalidAsset(BODY));
                }
                Ok(SelectedWholeBookFigure {
                    bytes,
                    placements: figure.placements,
                })
            })
            .transpose()?;
        let chapter_openers = manifest
            .chapter_opener
            .map(|open| {
                let asset = match open.asset_key {
                    OpenerAsset::Met70033 => ChapterOpenerAsset::Met70033,
                    OpenerAsset::Getty104Jbv => ChapterOpenerAsset::Getty104Jbv,
                };
                let bytes = self.read_slot(OPENER, asset.input_limit() as usize)?;
                // Exact opener identity/anchor is validated by the existing native
                // P31 planner before issue of any review ticket; length isn't proof.
                if bytes.len() != asset.input_limit() as usize {
                    return Err(BundleError::InvalidAsset(OPENER));
                }
                Ok(SelectedWholeBookOpener {
                    asset,
                    bytes,
                    placements: open.placements,
                })
            })
            .transpose()?;
        let paper_texture = if manifest.paper_texture {
            let bytes = self.read_slot(PAPER, 128 * 1024)?;
            validate_editorial_texture(&bytes).map_err(|_| BundleError::InvalidAsset(PAPER))?;
            Some(bytes)
        } else {
            None
        };
        let moon_plum_half_title = if manifest.moon_plum_half_title {
            let bytes = self.read_slot(MOON_PLUM, EpubExporter::MOON_PLUM_HALF_TITLE_BYTES as usize)?;
            let edition = WholeBookEdition {
                profile_id: &manifest.profile_id,
                options: &manifest.options,
                figures: None,
            };
            EpubExporter::validate_moon_plum_half_title(&edition, &bytes)
                .map_err(|_| BundleError::InvalidAsset(MOON_PLUM))?;
            Some(bytes)
        } else {
            None
        };
        Ok(SelectedWholeBookSnapshot {
            manuscript,
            source: manifest.source,
            profile_id: manifest.profile_id,
            options: manifest.options,
            heading_policy: if manifest.heading_policy.is_some() {
                HeadingPolicy::MarkdownAtxHierarchy
            } else {
                HeadingPolicy::Legacy
            },
            layout: manifest
                .layout
                .map_or_else(LayoutSettings::default, |choice| LayoutSettings {
                    vertical: choice.vertical,
                    enable_ruby: choice.enable_ruby,
                    enable_bilingual: choice.enable_bilingual,
                }),
            cover_direction: manifest.cover_direction.map(|mode| match mode {
                Cover::ClassicalSpare => CoverDirection::ClassicalSpare,
                Cover::NarrativeWindow => CoverDirection::NarrativeWindow,
            }),
            figures,
            chapter_openers,
            paper_texture,
            moon_plum_half_title,
            classical: manifest.classical,
            system_message_panels: manifest.system_message_panels,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edition {
    schema_version: u16,
    source: WholeBookSource,
    profile_id: String,
    options: WholeBookOptions,
    cover_direction: Option<Cover>,
    heading_policy: Option<Heading>,
    layout: Option<Layout>,
    figures: Option<Figure>,
    chapter_opener: Option<Opener>,
    #[serde(default)]
    paper_texture: bool,
    #[serde(default)]
    moon_plum_half_title: bool,
    classical: Option<ClassicalChapterPlan>,
    #[serde(default)]
    system_message_panels: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    vertical: bool,
    enable_ruby: bool,
    enable_bilingual: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Cover {
    ClassicalSpare,
    NarrativeWindow,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Heading {
    MarkdownAtxHierarchy,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Figure {
    asset_key: BodyAsset,
    placements: Vec<FigurePlacement>,
}

#[derive(Deserialize)]
enum BodyAsset {
    #[serde(rename = "met-70033")]
    Met70033,
    #[serde(rename = "met-54400")]
    Met54400,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Opener {
    asset_key: OpenerAsset,
    placements: Vec<FigurePlacement>,
}

#[derive(Deserialize)]
enum OpenerAsset {
    #[serde(rename = "met-70033")]
    Met70033,
    #[serde(rename = "getty-104jbv")]
    Getty104Jbv,
}

#[cfg(test)]
#[path = "whole_book_bundle_tests.rs"]
mod tests;

#[path = "whole_book_save.rs"]
pub(crate) mod save;
