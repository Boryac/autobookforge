//! Local legacy snapshot inventory. No deletion, rollback, or output writes.
use super::{ExportHistory, HISTORY_FILE, MAX_ENTRIES, SNAPSHOT_DIR};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};
use thiserror::Error;

const MAX_HISTORY: u64 = 2 * 1024 * 1024;
const MAX_FILES: usize = 32;
const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_READ: u64 = 256 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum SnapshotPreviewError {
    #[error("snapshot and optional retained digest must be exact lowercase BLAKE3 identifiers")]
    Identifier,
    #[error("snapshot and output paths must contain only ordinary local directories and files")]
    UnsafePath,
    #[error("legacy export history could not be read or validated")]
    History,
    #[error("snapshot is not uniquely registered in this local export history")]
    Unregistered,
    #[error("archive files do not match the exact registered snapshot inventory")]
    Archive,
    #[error("snapshot artifact is unreadable or changed during the inspection")]
    Artifact,
    #[error("snapshot preview exceeds its file or aggregate byte limit")]
    Limit,
    #[error("snapshot content does not match the caller-retained digest")]
    Stale,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ArtifactBytes {
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrentStatus {
    Identical,
    Different,
    CurrentMissing,
}

#[derive(Debug, Serialize)]
pub struct SnapshotArtifact {
    pub file: String,
    pub archived: ArtifactBytes,
    pub current: Option<ArtifactBytes>,
    pub current_status: CurrentStatus,
}

#[derive(Debug, Serialize)]
pub struct SnapshotPreview {
    pub schema_version: u8,
    pub snapshot: String,
    pub read_only: bool,
    pub legacy_snapshot_authenticity_verified: bool,
    pub retained_digest_verified: bool,
    pub snapshot_blake3: String,
    pub artifacts: Vec<SnapshotArtifact>,
}

fn exact_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || matches!(v, b'a'..=b'f'))
}

fn linklike(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 || meta.is_symlink()
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn safe_artifact(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 256
        && name.trim() == name
        && !name.chars().any(|ch| {
            ch.is_control()
                || matches!(ch, '/'|'\\'|':'|'<'|'>'|'?'|'*'|'|'|'"'|
           '\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "NUL" | "AUX" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].into_iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|tail| {
                matches!(
                    tail,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
        && [".epub", ".pdf", ".svg", ".rights.html"]
            .into_iter()
            .any(|ext| {
                name.get(..name.len().saturating_sub(ext.len()))
                    .is_some_and(|stem| !stem.is_empty())
                    && name.to_ascii_lowercase().ends_with(ext)
            })
}

fn ordinary_root(path: &Path) -> Result<PathBuf, SnapshotPreviewError> {
    let absolute = std::path::absolute(path).map_err(|_| SnapshotPreviewError::UnsafePath)?;
    #[cfg(windows)]
    if !matches!(absolute.components().next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err(SnapshotPreviewError::UnsafePath);
    }
    let mut cursor = PathBuf::new();
    for (index, part) in absolute.components().enumerate() {
        cursor.push(part.as_os_str());
        if matches!(part, Component::RootDir | Component::Prefix(_)) {
            continue;
        }
        if index > 48 || !matches!(part, Component::Normal(_)) {
            return Err(SnapshotPreviewError::UnsafePath);
        }
        let meta = fs::symlink_metadata(&cursor).map_err(|_| SnapshotPreviewError::UnsafePath)?;
        if linklike(&meta) || !meta.is_dir() {
            return Err(SnapshotPreviewError::UnsafePath);
        }
    }
    absolute
        .canonicalize()
        .map_err(|_| SnapshotPreviewError::UnsafePath)
}

fn ordinary_child_dir(base: &Path, leaf: &str) -> Result<PathBuf, SnapshotPreviewError> {
    let candidate = base.join(leaf);
    let meta = fs::symlink_metadata(&candidate).map_err(|_| SnapshotPreviewError::Archive)?;
    if linklike(&meta) || !meta.is_dir() {
        return Err(SnapshotPreviewError::UnsafePath);
    }
    let checked = candidate
        .canonicalize()
        .map_err(|_| SnapshotPreviewError::UnsafePath)?;
    if checked.parent() != Some(base) {
        return Err(SnapshotPreviewError::UnsafePath);
    }
    Ok(checked)
}

fn ordinary_file(path: &Path) -> Result<Option<(File, u64)>, SnapshotPreviewError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SnapshotPreviewError::Artifact),
    };
    if linklike(&metadata) || !metadata.is_file() {
        return Err(SnapshotPreviewError::UnsafePath);
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1).custom_flags(0x0020_0000);
    }
    let file = opts
        .open(path)
        .map_err(|_| SnapshotPreviewError::Artifact)?;
    let metadata = file
        .metadata()
        .map_err(|_| SnapshotPreviewError::Artifact)?;
    if linklike(&metadata) || !metadata.is_file() {
        return Err(SnapshotPreviewError::UnsafePath);
    }
    Ok(Some((file, metadata.len())))
}

fn measure(path: &Path, budget: &mut u64) -> Result<Option<ArtifactBytes>, SnapshotPreviewError> {
    let Some((mut file, length)) = ordinary_file(path)? else {
        return Ok(None);
    };
    if length > MAX_FILE || length > *budget {
        return Err(SnapshotPreviewError::Limit);
    }
    let mut hasher = blake3::Hasher::new();
    let mut read = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|_| SnapshotPreviewError::Artifact)?;
        if n == 0 {
            break;
        }
        read += n as u64;
        if read > length {
            return Err(SnapshotPreviewError::Artifact);
        }
        hasher.update(&buffer[..n]);
    }
    if read != length
        || file
            .metadata()
            .map_err(|_| SnapshotPreviewError::Artifact)?
            .len()
            != length
    {
        return Err(SnapshotPreviewError::Artifact);
    }
    *budget -= read;
    Ok(Some(ArtifactBytes {
        bytes: read,
        blake3: hasher.finalize().to_hex().to_string(),
    }))
}

/// Inspect exactly one legacy snapshot and the same filenames in the live
/// output directory. It cannot prove snapshot origin or prevent changes after
/// inspection; a retained digest only proves equality of the inspected bytes.
/// Callers should select a trusted quiescent local output directory.
pub fn inspect_snapshot(
    output: &Path,
    snapshot: &str,
    expected: Option<&str>,
) -> Result<SnapshotPreview, SnapshotPreviewError> {
    if !exact_digest(snapshot) || expected.is_some_and(|value| !exact_digest(value)) {
        return Err(SnapshotPreviewError::Identifier);
    }
    let output = ordinary_root(output)?;
    let (history_handle, history_size) =
        ordinary_file(&output.join(HISTORY_FILE))?.ok_or(SnapshotPreviewError::History)?;
    if history_size == 0 || history_size > MAX_HISTORY {
        return Err(SnapshotPreviewError::Limit);
    }
    let mut history_bytes = Vec::with_capacity(history_size as usize);
    (&history_handle)
        .take(MAX_HISTORY + 1)
        .read_to_end(&mut history_bytes)
        .map_err(|_| SnapshotPreviewError::History)?;
    if history_bytes.len() as u64 != history_size {
        return Err(SnapshotPreviewError::History);
    }
    let history: ExportHistory =
        serde_json::from_slice(&history_bytes).map_err(|_| SnapshotPreviewError::History)?;
    if history.entries.len() > MAX_ENTRIES {
        return Err(SnapshotPreviewError::Limit);
    }
    let mut candidates = history
        .entries
        .iter()
        .filter(|entry| entry.snapshot == snapshot);
    let entry = candidates
        .next()
        .ok_or(SnapshotPreviewError::Unregistered)?;
    if candidates.next().is_some() {
        return Err(SnapshotPreviewError::Unregistered);
    }
    if !(1..=MAX_FILES).contains(&entry.files.len()) {
        return Err(SnapshotPreviewError::Archive);
    }
    let mut names = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for name in &entry.files {
        if !safe_artifact(name)
            || !folded.insert(name.to_lowercase())
            || !names.insert(name.as_str())
        {
            return Err(SnapshotPreviewError::Archive);
        }
    }

    let root = ordinary_child_dir(&output, SNAPSHOT_DIR)?;
    let archive = ordinary_child_dir(&root, snapshot)?;
    // Legacy rollback enumerates this directory, so undeclared files prevent
    // an apparently successful preview from understating its overwrite scope.
    let mut actual = BTreeSet::new();
    for child in fs::read_dir(&archive)
        .map_err(|_| SnapshotPreviewError::Archive)?
        .take(MAX_FILES + 1)
    {
        let child = child.map_err(|_| SnapshotPreviewError::Archive)?;
        let leaf = child
            .file_name()
            .into_string()
            .map_err(|_| SnapshotPreviewError::Archive)?;
        if !names.contains(leaf.as_str())
            || !child
                .file_type()
                .map_err(|_| SnapshotPreviewError::Archive)?
                .is_file()
        {
            return Err(SnapshotPreviewError::Archive);
        }
        actual.insert(leaf);
    }
    if actual.len() != names.len() {
        return Err(SnapshotPreviewError::Archive);
    }

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"autobookforge-legacy-snapshot-inspection-v1\0");
    hasher.update(snapshot.as_bytes());
    let mut budget = MAX_READ;
    let mut artifacts = Vec::with_capacity(names.len());
    for name in names {
        let archived = measure(&archive.join(name), &mut budget)?
            .filter(|value| value.bytes != 0)
            .ok_or(SnapshotPreviewError::Archive)?;
        hasher.update(&(name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update(&archived.bytes.to_le_bytes());
        hasher.update(archived.blake3.as_bytes());
        let current = measure(&output.join(name), &mut budget)?;
        let current_status = match current.as_ref() {
            Some(now) if now == &archived => CurrentStatus::Identical,
            Some(_) => CurrentStatus::Different,
            None => CurrentStatus::CurrentMissing,
        };
        artifacts.push(SnapshotArtifact {
            file: name.to_owned(),
            archived,
            current,
            current_status,
        });
    }
    let snapshot_blake3 = hasher.finalize().to_hex().to_string();
    if expected.is_some_and(|other| other != snapshot_blake3) {
        return Err(SnapshotPreviewError::Stale);
    }
    Ok(SnapshotPreview {
        schema_version: 1,
        snapshot: snapshot.to_owned(),
        read_only: true,
        legacy_snapshot_authenticity_verified: false,
        retained_digest_verified: expected.is_some(),
        snapshot_blake3,
        artifacts,
    })
}
