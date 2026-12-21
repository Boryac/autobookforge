//! Explicit, metadata-only checkpoints of the controlled editorial audit.
//! Restoring a sidecar is for display: it cannot resume, approve or replay edits.

use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::{EditorialAuditEvent, EditorialSession};

const SCHEMA_VERSION: u8 = 1;
const MAX_RECORDS: usize = 512;
const MAX_CANDIDATES: usize = 128;
const MAX_ENCODED: u64 = 128_000;
static STAGE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditAnchor {
    pub chapter_id: String,
    pub block_id: Option<String>,
}

impl AuditAnchor {
    pub fn new(
        chapter_id: impl Into<String>,
        block_id: Option<String>,
    ) -> Result<Self, AuditCheckpointError> {
        let anchor = Self {
            chapter_id: chapter_id.into(),
            block_id,
        };
        anchor.validate()?;
        Ok(anchor)
    }

    fn validate(&self) -> Result<(), AuditCheckpointError> {
        if !plain_id(&self.chapter_id) || self.block_id.as_ref().is_some_and(|id| !plain_id(id)) {
            return Err(AuditCheckpointError::InvalidAnchor);
        }
        Ok(())
    }
}

fn plain_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() <= 80
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Revisions and counts here are audit descriptions, never live capabilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum CheckpointRecord {
    Previewed {
        revision: u64,
        candidate_count: usize,
    },
    OverlayApplied {
        revision: u64,
        selected_count: usize,
    },
    OverlayRolledBack {
        revision: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditCheckpoint {
    schema_version: u8,
    anchor: AuditAnchor,
    records: Vec<CheckpointRecord>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheckpoint {
    schema_version: u8,
    anchor: AuditAnchor,
    records: Vec<CheckpointRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum AuditCheckpointError {
    #[error("expected a bounded chapter/block ID, not free-form text or a path")]
    InvalidAnchor,
    #[error("checkpoint is for a different chapter or block")]
    AnchorMismatch,
    #[error("unsupported editorial checkpoint version: {0}")]
    UnsupportedVersion(u8),
    #[error("checkpoint exceeds the audit size bound")]
    TooLarge,
    #[error("invalid editorial decision order at record {0}")]
    InvalidHistory(usize),
    #[error("checkpoint directory must be an explicit absolute existing directory without links")]
    InvalidDirectory,
    #[error("checkpoint must be a regular file without links")]
    InvalidFile,
    #[error("checkpoint slot already exists; use a new slot")]
    SlotExists,
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl EditorialSession {
    /// Capture only structural audit metadata when the host explicitly requests it.
    /// Does not record text, source spans, proposal IDs, approval state or undo contents.
    pub fn audit_checkpoint(
        &self,
        anchor: AuditAnchor,
    ) -> Result<AuditCheckpoint, AuditCheckpointError> {
        let records = self
            .audit()
            .iter()
            .map(|entry| match entry {
                EditorialAuditEvent::Previewed {
                    revision,
                    patch_count,
                    ..
                } => CheckpointRecord::Previewed {
                    revision: *revision,
                    candidate_count: *patch_count,
                },
                EditorialAuditEvent::Applied {
                    revision,
                    patch_ids,
                    ..
                } => CheckpointRecord::OverlayApplied {
                    revision: *revision,
                    selected_count: patch_ids.len(),
                },
                EditorialAuditEvent::RolledBack { revision } => {
                    CheckpointRecord::OverlayRolledBack {
                        revision: *revision,
                    }
                }
            })
            .collect();
        AuditCheckpoint::validated(SCHEMA_VERSION, anchor, records)
    }
}

impl AuditCheckpoint {
    pub fn anchor(&self) -> &AuditAnchor {
        &self.anchor
    }
    pub fn records(&self) -> &[CheckpointRecord] {
        &self.records
    }

    pub fn encode(&self) -> Result<Vec<u8>, AuditCheckpointError> {
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 > MAX_ENCODED {
            return Err(AuditCheckpointError::TooLarge);
        }
        Ok(bytes)
    }

    /// Nothing from decoded data is installed in EditorialSession.
    pub fn decode(bytes: &[u8], expected: &AuditAnchor) -> Result<Self, AuditCheckpointError> {
        if bytes.len() as u64 > MAX_ENCODED {
            return Err(AuditCheckpointError::TooLarge);
        }
        expected.validate()?;
        let value: RawCheckpoint = serde_json::from_slice(bytes)?;
        if &value.anchor != expected {
            return Err(AuditCheckpointError::AnchorMismatch);
        }
        Self::validated(value.schema_version, value.anchor, value.records)
    }

    fn validated(
        schema_version: u8,
        anchor: AuditAnchor,
        records: Vec<CheckpointRecord>,
    ) -> Result<Self, AuditCheckpointError> {
        if schema_version != SCHEMA_VERSION {
            return Err(AuditCheckpointError::UnsupportedVersion(schema_version));
        }
        anchor.validate()?;
        if records.len() > MAX_RECORDS {
            return Err(AuditCheckpointError::TooLarge);
        }
        let (mut previous_revision, mut overlay_depth) = (0u64, 0usize);
        let mut candidates = None;
        for (offset, record) in records.iter().enumerate() {
            let invalid = || AuditCheckpointError::InvalidHistory(offset);
            match record {
                CheckpointRecord::Previewed {
                    revision,
                    candidate_count,
                } => {
                    if *revision != previous_revision || *candidate_count > MAX_CANDIDATES {
                        return Err(invalid());
                    }
                    candidates = Some(*candidate_count);
                }
                CheckpointRecord::OverlayApplied {
                    revision,
                    selected_count,
                } => {
                    if *revision != previous_revision + 1
                        || *selected_count == 0
                        || !candidates.take().is_some_and(|n| *selected_count <= n)
                    {
                        return Err(invalid());
                    }
                    previous_revision = *revision;
                    overlay_depth += 1;
                }
                CheckpointRecord::OverlayRolledBack { revision } => {
                    if *revision != previous_revision + 1 || overlay_depth == 0 {
                        return Err(invalid());
                    }
                    previous_revision = *revision;
                    overlay_depth -= 1;
                    candidates = None;
                }
            }
        }
        Ok(Self {
            schema_version,
            anchor,
            records,
        })
    }
}

/// Explicitly save a new, immutable slot in a caller-selected, existing local
/// audit directory. No replacement or source file writes are permitted.
/// The host must keep the selected directory private and stable during the call.
pub fn save_audit_checkpoint(
    directory: &Path,
    slot: u32,
    checkpoint: &AuditCheckpoint,
) -> Result<PathBuf, AuditCheckpointError> {
    check_directory(directory)?;
    let bytes = checkpoint.encode()?;
    let target = directory.join(format!("editorial-audit-{slot}.json"));
    // A same-directory hard link publishes the already synced payload without
    // rename-over-existing behavior. Unsupported filesystems fail closed.
    let (stage, mut file) = stage_file(directory)?;
    let result = (|| -> Result<(), AuditCheckpointError> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        match fs::hard_link(&stage, &target) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                Err(AuditCheckpointError::SlotExists)
            }
            Err(e) => Err(e.into()),
            Ok(()) => Ok(()),
        }
    })();
    let _ = fs::remove_file(&stage);
    result?;
    // File bytes were synced before publication. Directory sync is best-effort
    // where the standard library supports opening directories as files.
    #[cfg(unix)]
    let _ = File::open(directory).and_then(|dir| dir.sync_all());
    Ok(target)
}

/// Explicit read-only restore. The host supplies the expected scope and selects
/// the slot; loading repeatedly yields identical metadata, never an overlay.
pub fn restore_audit_checkpoint(
    directory: &Path,
    slot: u32,
    expected: &AuditAnchor,
) -> Result<AuditCheckpoint, AuditCheckpointError> {
    check_directory(directory)?;
    let path = directory.join(format!("editorial-audit-{slot}.json"));
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(AuditCheckpointError::InvalidFile);
    }
    if metadata.len() > MAX_ENCODED {
        return Err(AuditCheckpointError::TooLarge);
    }
    let file = File::open(&path)?;
    let mut bytes = Vec::new();
    file.take(MAX_ENCODED + 1).read_to_end(&mut bytes)?;
    AuditCheckpoint::decode(&bytes, expected)
}

fn stage_file(directory: &Path) -> Result<(PathBuf, File), AuditCheckpointError> {
    for _ in 0..32 {
        let id = STAGE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let stage = directory.join(format!(
            ".editorial-audit-stage-{}-{id}",
            std::process::id()
        ));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&stage) {
            Ok(file) => return Ok((stage, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot allocate a staging filename",
    )
    .into())
}

fn check_directory(directory: &Path) -> Result<(), AuditCheckpointError> {
    if !directory.is_absolute() {
        return Err(AuditCheckpointError::InvalidDirectory);
    }
    let mut cursor = PathBuf::new();
    for component in directory.components() {
        #[cfg(windows)]
        if let Component::Prefix(prefix) = component {
            use std::path::Prefix;
            // Do not accept direct UNC/network or device namespace paths.
            if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                return Err(AuditCheckpointError::InvalidDirectory);
            }
        }
        if matches!(component, Component::ParentDir) {
            return Err(AuditCheckpointError::InvalidDirectory);
        }
        cursor.push(component.as_os_str());
        if matches!(component, Component::Prefix(_) | Component::CurDir) {
            continue;
        }
        let metadata = fs::symlink_metadata(&cursor)?;
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(AuditCheckpointError::InvalidDirectory);
        }
    }
    Ok(())
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0 || metadata.is_symlink()
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

#[cfg(test)]
#[path = "editorial_audit_tests.rs"]
mod tests;
