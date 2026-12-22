//! Windows recovery uses protected ordinary directory and file handles.
use super::super::{BatchContentError, check_local_selection, ordinary_path};
use std::{
    ffi::{OsString, c_void},
    fs::{self, File, OpenOptions},
    mem::{offset_of, size_of},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf},
    ptr,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const NO_FOLLOW: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const REPARSE_POINT: u32 = 0x400;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetVolumeInformationByHandleW(
        handle: *mut c_void,
        volume: *mut u16,
        volume_size: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        filesystem: *mut u16,
        filesystem_size: u32,
    ) -> i32;
    fn GetFileInformationByHandle(handle: *mut c_void, data: *mut NativeFileInfo) -> i32;
    fn GetFinalPathNameByHandleW(handle: *mut c_void, path: *mut u16, count: u32, flags: u32) -> u32;
    fn SetFileInformationByHandle(
        handle: *mut c_void,
        class: i32,
        data: *mut c_void,
        size: u32,
    ) -> i32;
}

/// Deny ordinary directory renames/removals during source read and final
/// commit. Revalidate opened handles rather than trusting only path metadata.
pub(in crate::batch_release) fn pin_dirs(path: &Path) -> Result<Vec<File>, BatchContentError> {
    let path = check_local_selection(path)?;
    let mut prefix = PathBuf::new();
    let mut pins = Vec::new();
    for (index, part) in path.components().enumerate() {
        prefix.push(part.as_os_str());
        if matches!(part, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        if index > 48 || !matches!(part, Component::Normal(name) if super::ordinary_name(name)) {
            return Err(BatchContentError::UnsafeProject);
        }
        let handle = OpenOptions::new()
            .access_mode(0)
            .share_mode(3)
            .custom_flags(NO_FOLLOW | BACKUP_SEMANTICS)
            .open(&prefix)
            .map_err(|_| BatchContentError::UnsafeProject)?;
        let metadata = handle
            .metadata()
            .map_err(|_| BatchContentError::UnsafeProject)?;
        if !metadata.is_dir() || metadata.file_attributes() & REPARSE_POINT != 0 {
            return Err(BatchContentError::UnsafeProject);
        }
        pins.push(handle);
    }
    if pins.is_empty() || !ordinary_path(&path)?.is_dir() {
        return Err(BatchContentError::UnsafeProject);
    }
    Ok(pins)
}

#[repr(C)]
struct RenameInfo {
    replace_existing: i32,
    root: *mut c_void,
    length: u32,
    name: [u16; 1],
}

pub(super) struct Stage {
    pub(super) file: File,
    committed: bool,
}

impl Stage {
    pub(super) fn new(parent: &Path) -> Result<Self, BatchContentError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| BatchContentError::OutputUnavailable)?
            .as_nanos();
        let name = format!(
            ".abf-recovery-{:x}-{stamp:x}-{:x}.stage",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        // Generic write, DELETE for rename/disposition, no sharing or
        // follow, and exclusive creation. Abort cleanup acts on this handle.
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .access_mode(0x4000_0000 | 0x0001_0000)
            .share_mode(0)
            .custom_flags(NO_FOLLOW)
            .open(parent.join(name))
            .map_err(|_| BatchContentError::OutputUnavailable)?;
        Ok(Self {
            file,
            committed: false,
        })
    }

    pub(super) fn commit(mut self, path: &Path) -> Result<(), BatchContentError> {
        self.file
            .sync_all()
            .map_err(|_| BatchContentError::OutputUnavailable)?;
        rename_no_replace(&self.file, path)?;
        // Once Windows reports a successful rename, never delete a destination
        // automatically, even if exact-path verification is unavailable.
        self.committed = true;
        // The still-exclusive owned handle must resolve to the exact intended
        // leaf before we acknowledge success.
        let expected: Vec<u16> = path.as_os_str().encode_wide().collect();
        let mut actual = vec![0u16; expected.len() + 1];
        // SAFETY: both buffers and the exclusive handle remain live throughout the call.
        let returned = unsafe { GetFinalPathNameByHandleW(
            self.file.as_raw_handle(), actual.as_mut_ptr(), actual.len() as u32, 0,
        ) } as usize;
        if returned != expected.len() || actual[..expected.len()] != expected || actual[returned] != 0 {
            return Err(BatchContentError::OutputUnavailable);
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.committed {
            remove_on_close(&self.file);
        }
    }
}

fn rename_no_replace(file: &File, path: &Path) -> Result<(), BatchContentError> {
    let path: OsString = path.as_os_str().to_os_string();
    let mut path: Vec<u16> = path.encode_wide().collect();
    let byte_len = path
        .len()
        .checked_mul(2)
        .filter(|n| *n > 0 && *n <= 65_534)
        .ok_or(BatchContentError::OutputUnavailable)?;
    if path.contains(&0) { return Err(BatchContentError::OutputUnavailable); }
    // This API may inspect the wchar terminator beyond the counted name.
    // Explicitly include it in the supplied storage, not in FileNameLength.
    path.push(0);
    let name_offset = offset_of!(RenameInfo, name);
    let total = (name_offset + byte_len + size_of::<u16>()).max(size_of::<RenameInfo>());
    // Backing words furnish the native struct's pointer alignment.
    let mut words = vec![0usize; total.div_ceil(size_of::<usize>())];
    let buffer = words.as_mut_ptr().cast::<RenameInfo>();
    // SAFETY: size/offset follow FILE_RENAME_INFO C layout, buffer is
    // aligned, bounded and live, with a wchar terminator inside its declared size.
    // Root is null: explicit absolute path.
    // ReplaceIfExists remains FALSE; the source is our exclusive handle.
    unsafe {
        (*buffer).replace_existing = 0;
        (*buffer).root = ptr::null_mut();
        (*buffer).length = byte_len as u32;
        ptr::copy_nonoverlapping(
            path.as_ptr(),
            words
                .as_mut_ptr()
                .cast::<u8>()
                .add(name_offset)
                .cast::<u16>(),
            path.len(),
        );
        if SetFileInformationByHandle(file.as_raw_handle(), 3, buffer.cast(), total as u32) == 0 {
            return Err(BatchContentError::OutputUnavailable);
        }
    }
    Ok(())
}

fn remove_on_close(file: &File) {
    let mut remove = 1i32; // FILE_DISPOSITION_INFO.DeleteFile (Win32 BOOL)
    // The already-held native handle names only our own staged artifact.
    unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            4,
            (&mut remove as *mut i32).cast(),
            size_of::<i32>() as u32,
        )
    };
}

pub(in crate::batch_release) fn require_ntfs(parent: &File) -> Result<(), BatchContentError> {
    let mut filesystem = [0u16; 32];
    // Only the filesystem name is requested from this already pinned local directory.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            parent.as_raw_handle(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    };
    if ok == 0 || filesystem[..5] != [b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0] {
        return Err(BatchContentError::UnsupportedVolume);
    }
    Ok(())
}

#[repr(C)]
#[derive(Default)]
struct NativeFileInfo {
    attributes: u32,
    times: [u32; 6],
    volume: u32,
    size: [u32; 2],
    links: u32,
    index_high: u32,
    index_low: u32,
}

fn owned_identity(file: &File) -> Result<(u32, u32, u32), BatchContentError> {
    let mut info = NativeFileInfo::default();
    // A synchronous BY_HANDLE_FILE_INFORMATION buffer, with FILETIME as six DWORDs.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.attributes & (REPARSE_POINT | 0x10) != 0
        || info.links != 1
    {
        return Err(BatchContentError::OutputUnavailable);
    }
    Ok((info.volume, info.index_high, info.index_low))
}

struct OwnedStagedArtifact {
    leaf: String,
    identity: (u32, u32, u32),
    file: Option<File>,
}

pub(in crate::batch_release) struct DirectoryStage {
    path: PathBuf,
    handle: File,
    files: Vec<OwnedStagedArtifact>,
    committed: bool,
}

impl DirectoryStage {
    /// The destination parent must already be pinned, ordinary and local NTFS.
    pub(in crate::batch_release) fn new(parent: &Path) -> Result<Self, BatchContentError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| BatchContentError::OutputUnavailable)?
                .as_nanos();
            let path = parent.join(format!(
                ".abf-snapshot-stage-{:x}-{stamp:x}-{:x}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(BatchContentError::OutputUnavailable),
            }
            let handle = OpenOptions::new()
                .access_mode(0x0001_0000)
                .share_mode(3)
                .custom_flags(NO_FOLLOW | BACKUP_SEMANTICS)
                .open(&path)
                .map_err(|_| BatchContentError::OutputUnavailable)?;
            let meta = handle
                .metadata()
                .map_err(|_| BatchContentError::OutputUnavailable)?;
            if !meta.is_dir() || meta.file_attributes() & REPARSE_POINT != 0 {
                return Err(BatchContentError::OutputUnavailable);
            }
            return Ok(Self {
                path,
                handle,
                files: Vec::new(),
                committed: false,
            });
        }
        Err(BatchContentError::OutputUnavailable)
    }

    pub(in crate::batch_release) fn create_file(
        &mut self,
        leaf: &str,
    ) -> Result<&mut File, BatchContentError> {
        if !super::ordinary_name(std::ffi::OsStr::new(leaf)) {
            return Err(BatchContentError::OutputUnavailable);
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .access_mode(0x4000_0000 | 0x0001_0000)
            .share_mode(4)
            .custom_flags(NO_FOLLOW)
            .open(self.path.join(leaf))
            .map_err(|_| BatchContentError::OutputUnavailable)?;
        let identity = match owned_identity(&file) {
            Ok(id) => id,
            Err(error) => {
                remove_on_close(&file);
                return Err(error);
            }
        };
        self.files.push(OwnedStagedArtifact {
            leaf: leaf.into(),
            identity,
            file: Some(file),
        });
        Ok(self
            .files
            .last_mut()
            .and_then(|artifact| artifact.file.as_mut())
            .expect("file just opened"))
    }

    pub(in crate::batch_release) fn commit(
        mut self,
        target: &Path,
    ) -> Result<(), BatchContentError> {
        for artifact in &self.files {
            if let Some(file) = &artifact.file {
                file.sync_all()
                    .map_err(|_| BatchContentError::OutputUnavailable)?;
            }
        }
        // NTFS rejects directory renames with any open descendant handle,
        // even a metadata-only handle shared for deletion. Close only our
        // flushed staged children; retain the stage and ancestor pins.
        for artifact in &mut self.files {
            artifact.file.take();
        }
        let mut seen = 0usize;
        for child in fs::read_dir(&self.path).map_err(|_| BatchContentError::OutputUnavailable)? {
            let child = child.map_err(|_| BatchContentError::OutputUnavailable)?;
            let leaf = child.file_name();
            let expected = self
                .files
                .iter()
                .find(|item| std::ffi::OsStr::new(&item.leaf) == leaf.as_os_str())
                .ok_or(BatchContentError::OutputUnavailable)?;
            let check = OpenOptions::new()
                .access_mode(0x80)
                .share_mode(7)
                .custom_flags(NO_FOLLOW)
                .open(child.path())
                .map_err(|_| BatchContentError::OutputUnavailable)?;
            if owned_identity(&check)? != expected.identity {
                return Err(BatchContentError::OutputUnavailable);
            }
            seen += 1;
        }
        if seen != self.files.len() {
            return Err(BatchContentError::OutputUnavailable);
        }
        rename_no_replace(&self.handle, target)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for DirectoryStage {
    fn drop(&mut self) {
        if !self.committed {
            for artifact in self.files.drain(..) {
                if let Some(file) = artifact.file {
                    remove_on_close(&file);
                    continue;
                }
                // If publish failed after flushed children closed, never
                // remove a path-only replacement. Only the same pinned local
                // file identity (single link, ordinary) may be cleaned.
                if let Ok(file) = OpenOptions::new()
                    .access_mode(0x0001_0000 | 0x80)
                    .share_mode(0)
                    .custom_flags(NO_FOLLOW)
                    .open(self.path.join(artifact.leaf))
                {
                    if owned_identity(&file).is_ok_and(|identity| identity == artifact.identity) {
                        remove_on_close(&file);
                    }
                }
            }
            remove_on_close(&self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, io::Write};

    #[test]
    fn no_replace_stage_publishes_exact_unicode_leaf_across_native_alignment_boundaries() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("abf-stage-exact-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let pins = pin_dirs(&dir).unwrap();
        let existing = dir.join("existing.json");
        fs::write(&existing, b"prior").unwrap();

        let mut expected = vec![existing.file_name().unwrap().to_os_string()];
        let mut alignment = BTreeSet::new();
        for index in 0..12 {
            let leaf = format!("review-\u{94a2}{}{}.json", index, "x".repeat(index));
            let target = dir.join(&leaf);
            alignment.insert(target.as_os_str().encode_wide().count() % 4);
            let mut stage = Stage::new(&dir).unwrap();
            stage.file.write_all(leaf.as_bytes()).unwrap();
            stage.commit(&target).unwrap();
            assert_eq!(fs::read(&target).unwrap(), leaf.as_bytes());
            expected.push(target.file_name().unwrap().to_os_string());
        }
        assert_eq!(alignment.len(), 4);
        let mut competing = Stage::new(&dir).unwrap();
        competing.file.write_all(b"candidate").unwrap();
        assert!(competing.commit(&existing).is_err());
        assert_eq!(fs::read(&existing).unwrap(), b"prior");
        let mut observed = fs::read_dir(&dir).unwrap().map(|child| child.unwrap().file_name()).collect::<Vec<_>>();
        expected.sort();
        observed.sort();
        assert_eq!(observed, expected, "unexpected suffixed or staged file");
        drop(pins);
        for leaf in expected { fs::remove_file(dir.join(leaf)).unwrap(); }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn directory_stage_preserves_a_competing_destination_and_cleans_owned_children() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("abf-dir-stage-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let parent = root.canonicalize().unwrap();
        let pins = pin_dirs(&parent).unwrap();
        require_ntfs(pins.last().unwrap()).unwrap();
        let mut stage = DirectoryStage::new(&parent).unwrap();
        let scratch = stage.path.clone();
        stage
            .create_file("early.epub")
            .unwrap()
            .write_all(b"earlier")
            .unwrap();
        let target = parent.join("preserve-existing");
        fs::create_dir(&target).unwrap();
        let competing_file = target.join("latest.epub");
        fs::write(&competing_file, b"competing content").unwrap();
        assert!(stage.commit(&target).is_err());
        assert_eq!(fs::read(&competing_file).unwrap(), b"competing content");
        assert!(!scratch.exists());
        drop(pins);
        fs::remove_file(competing_file).unwrap();
        fs::remove_dir(target).unwrap();
        fs::remove_dir(parent).unwrap();
    }

    #[test]
    fn stage_does_not_replace_a_competing_leaf_and_cleans_only_its_own_scratch() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "abf-recovery-race-{}-{stamp:x}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let parent_pins = pin_dirs(&dir).unwrap();
        let dest = dir.join("first.epub");
        let mut pending = Stage::new(&dir).unwrap();
        pending.file.write_all(b"candidate").unwrap();
        std::fs::write(&dest, b"competing").unwrap();
        assert!(matches!(
            pending.commit(&dest),
            Err(BatchContentError::OutputUnavailable)
        ));
        assert_eq!(std::fs::read(&dest).unwrap(), b"competing");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_file(dest).unwrap();
        drop(parent_pins);
        std::fs::remove_dir(dir).unwrap();
    }
}
