//! Recover a registered historical export to a new directory, not into the live output.
use std::path::Path;

#[derive(Debug, serde::Serialize)]
pub struct SnapshotRecovery {
    pub schema_version: u8,
    pub snapshot: String,
    pub snapshot_blake3: String,
    pub files: Vec<RecoveredFile>,
    pub current_output_replaced: bool,
    pub historical_authenticity_verified: bool,
    pub publication_approved: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct RecoveredFile {
    pub file: String,
    pub bytes: u64,
    pub blake3: String,
}

#[cfg(windows)]
fn exact_snapshot(snapshot: &str) -> bool {
    snapshot.len() == 64
        && snapshot
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub const ARCHIVED_EPUB_AUDIT_LIMIT: u64 = 32 * 1024 * 1024;

/// Audit one fixed archive member captured by the host's previous inspection.
/// The caller binds this retained descriptor to its active scope and selection.
pub fn audit_archived_epub(
    output: &Path,
    snapshot: &str,
    leaf: &str,
    archived_bytes: u64,
    archived_blake3: &str,
) -> Result<abf_ingest::epub::EpubPackageAudit, String> {
    #[cfg(not(windows))]
    {
        let _ = (output, snapshot, leaf, archived_bytes, archived_blake3);
        Err("retained EPUB inspection requires fixed local Windows NTFS".into())
    }
    #[cfg(windows)]
    {
        use super::{check_local_selection, open_ordinary_read, ordinary_name, receipt::recovery_windows};
        use std::{ffi::OsStr, io::Read};
        if !exact_snapshot(snapshot)
            || !ordinary_name(OsStr::new(leaf))
            || !Path::new(leaf).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
            || archived_bytes > ARCHIVED_EPUB_AUDIT_LIMIT
            || !exact_snapshot(archived_blake3)
        {
            return Err("expected one bounded, ordinary retained EPUB".into());
        }
        let root = check_local_selection(output).map_err(|_| "could not verify the local export directory")?;
        let archive = root.join(abf_project::history::SNAPSHOT_DIR).join(snapshot);
        let pins = recovery_windows::pin_dirs(&archive).map_err(|_| "could not verify the retained archive directory")?;
        recovery_windows::require_ntfs(pins.last().ok_or("retained archive directory was not pinned")?)
            .map_err(|_| "retained EPUB inspection requires fixed local Windows NTFS")?;
        let (file, len) = open_ordinary_read(&archive.join(leaf), ARCHIVED_EPUB_AUDIT_LIMIT)
            .map_err(|_| "could not verify the retained EPUB file")?;
        if len != archived_bytes {
            return Err("retained EPUB changed; inspect the archive again".into());
        }
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(len + 1).read_to_end(&mut bytes).map_err(|_| "could not read the retained EPUB")?;
        if bytes.len() as u64 != len || blake3::hash(&bytes).to_hex().as_str() != archived_blake3 {
            return Err("retained EPUB changed; inspect the archive again".into());
        }
        abf_ingest::epub::inspect_accessibility_bytes(&bytes)
            .map_err(|_| "the retained EPUB could not be audited".into())
    }
}

/// Read the exact registered archive and determine the only safe sibling name
/// Studio is allowed to show. No output or authoring data is changed.
pub fn preview_snapshot_sibling(
    output: &Path,
    snapshot: &str,
) -> Result<
    (
        abf_project::history::preview::SnapshotPreview,
        std::path::PathBuf,
    ),
    Box<dyn std::error::Error>,
> {
    #[cfg(not(windows))]
    {
        let _ = (output, snapshot);
        Err("verified export recovery is only available on fixed local Windows NTFS".into())
    }
    #[cfg(windows)]
    {
        use super::{check_local_selection, receipt::recovery_windows};
        use abf_project::history::{preview::inspect_snapshot, SNAPSHOT_DIR};
        if !exact_snapshot(snapshot) {
            return Err("expected exactly one registered local snapshot identifier".into());
        }
        let output = check_local_selection(output)?;
        let archive = output.join(SNAPSHOT_DIR).join(snapshot);
        let _pins = recovery_windows::pin_dirs(&archive)?;
        let output = output.canonicalize()?;
        let parent = output
            .parent()
            .ok_or("no safe sibling destination; use an ordinary export directory")?;
        let destination_pins = recovery_windows::pin_dirs(parent)?;
        recovery_windows::require_ntfs(
            destination_pins
                .last()
                .ok_or("destination parent is not pinned")?,
        )?;
        let evidence = inspect_snapshot(&output, snapshot, None)?;
        let destination = parent.join(format!(
            "recovered-{}-{}",
            &snapshot[..10],
            &evidence.snapshot_blake3[..10]
        ));
        match std::fs::symlink_metadata(&destination) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => {
                return Err(
                    "recovery sibling already exists or is unavailable; never overwritten".into(),
                )
            }
        }
        Ok((evidence, destination))
    }
}

pub fn recover_snapshot_directory(
    output: &Path,
    snapshot: &str,
    expected: &str,
    destination: &Path,
) -> Result<SnapshotRecovery, Box<dyn std::error::Error>> {
    #[cfg(not(windows))]
    {
        let _ = (output, snapshot, expected, destination);
        Err("snapshot directory recovery requires a fixed local Windows NTFS destination".into())
    }
    #[cfg(windows)]
    {
        use super::{
            check_local_selection, open_ordinary_read, ordinary_name, receipt::recovery_windows,
        };
        use abf_project::history::{preview::inspect_snapshot, SNAPSHOT_DIR};
        use std::{
            fs,
            io::{self, Read, Write},
        };
        if !exact_snapshot(snapshot) {
            return Err("expected exactly one registered local snapshot identifier".into());
        }
        let output = check_local_selection(output)?;
        let archive = output.join(SNAPSHOT_DIR).join(snapshot);
        let _source_pins = recovery_windows::pin_dirs(&archive)?;
        let output = output.canonicalize()?;
        let before = inspect_snapshot(&output, snapshot, Some(expected))?;

        let requested = check_local_selection(destination)?;
        let name = requested
            .file_name()
            .filter(|name| ordinary_name(name))
            .filter(|name| {
                !name
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .starts_with(".abf-snapshot-stage-")
            })
            .ok_or("choose a safe new destination directory")?;
        let parent = requested.parent().ok_or("destination parent is missing")?;
        let pins = recovery_windows::pin_dirs(parent)?;
        recovery_windows::require_ntfs(pins.last().ok_or("destination parent is not pinned")?)?;
        let parent = parent.canonicalize()?;
        if parent.starts_with(&output) {
            return Err("choose a destination outside the live export directory".into());
        }
        let target = parent.join(name);
        match fs::symlink_metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => {
                return Err(
                    "snapshot destination already exists or is unavailable; never overwritten"
                        .into(),
                );
            }
        }

        let mut stage = recovery_windows::DirectoryStage::new(&parent)?;
        let mut files = Vec::with_capacity(before.artifacts.len());
        let mut buffer = [0u8; 64 * 1024];
        for item in before.artifacts {
            let new = stage.create_file(&item.file)?;
            let (mut source, len) =
                open_ordinary_read(&archive.join(&item.file), item.archived.bytes)?;
            if len != item.archived.bytes {
                return Err("archived snapshot artifact changed during recovery".into());
            }
            let mut hash = blake3::Hasher::new();
            let mut remaining = len;
            while remaining != 0 {
                let take = remaining.min(buffer.len() as u64) as usize;
                let count = source.read(&mut buffer[..take])?;
                if count == 0 {
                    return Err("archived snapshot artifact became shorter during recovery".into());
                }
                let part = &buffer[..count];
                hash.update(part);
                new.write_all(part)?;
                remaining -= count as u64;
            }
            if source.read(&mut buffer[..1])? != 0
                || hash.finalize().to_hex().as_str() != item.archived.blake3
            {
                return Err("archived snapshot artifact bytes changed during recovery".into());
            }
            files.push(RecoveredFile {
                file: item.file,
                bytes: len,
                blake3: item.archived.blake3,
            });
        }
        stage.commit(&target)?;
        Ok(SnapshotRecovery {
            schema_version: 1,
            snapshot: before.snapshot,
            snapshot_blake3: before.snapshot_blake3,
            files,
            current_output_replaced: false,
            historical_authenticity_verified: false,
            publication_approved: false,
        })
    }
}
