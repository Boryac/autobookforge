//! Studio archive recovery is non-overwriting. It reads only registered local snapshots.

use abf_pipeline::batch_release::{audit_archived_epub, preview_snapshot_sibling, recover_snapshot_directory, ARCHIVED_EPUB_AUDIT_LIMIT};
pub use abf_ingest::epub::EpubPackageAudit;
pub use abf_project::history::HistoryEntry;
use abf_project::history::{preview::SnapshotArtifact, ExportHistory, HISTORY_FILE};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub use abf_pipeline::batch_release::RegisteredEditionLineage;

pub fn read_registered_edition_lineage(out_dir: &str) -> Result<RegisteredEditionLineage, String> {
    if out_dir.trim().is_empty() || out_dir.len() > 4096 {
        return Err("choose a local export directory first".into());
    }
    abf_pipeline::batch_release::inspect_registered_edition_lineage(&super::resolve_out_dir(
        out_dir,
    ))
}

#[derive(Default)]
struct HistoryScope {
    generation: u64,
    loaded: Option<String>,
}

/// One main Studio window may inspect lineage only for its current successful
/// export-history selection. File input still revalidates the local scope.
#[derive(Clone, Default)]
pub struct EditionHistoryHost(Arc<Mutex<HistoryScope>>);

impl EditionHistoryHost {
    pub fn history(&self, out_dir: &str) -> Result<Vec<HistoryEntry>, String> {
        let generation = {
            let mut scope = self
                .0
                .lock()
                .map_err(|_| "export history scope unavailable")?;
            scope.loaded = None;
            scope.generation = scope
                .generation
                .checked_add(1)
                .ok_or("export history scope exhausted")?;
            scope.generation
        };
        let entries = read_export_history(out_dir)?;
        let mut scope = self
            .0
            .lock()
            .map_err(|_| "export history scope unavailable")?;
        if scope.generation != generation {
            return Err("the export history selection changed; reload it".into());
        }
        scope.loaded = Some(out_dir.to_owned());
        Ok(entries)
    }

    pub fn lineage(&self, out_dir: &str) -> Result<RegisteredEditionLineage, String> {
        let generation = {
            let scope = self
                .0
                .lock()
                .map_err(|_| "export history scope unavailable")?;
            if scope.loaded.as_deref() != Some(out_dir) {
                return Err(
                    "load the selected export history before reading its edition lineage".into(),
                );
            }
            scope.generation
        };
        let lineage = read_registered_edition_lineage(out_dir)?;
        if self
            .0
            .lock()
            .map_err(|_| "export history scope unavailable")?
            .generation
            != generation
        {
            return Err("the export history selection changed before lineage finished".into());
        }
        Ok(lineage)
    }
}

const MAX_HISTORY_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct RecoveryResult {
    pub folder: String,
    pub files: Vec<String>,
}

fn outside() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "archive path is outside the expected directory",
    )
}

fn direct_child(root: &Path, name: &str) -> io::Result<PathBuf> {
    let path = root.join(name);
    if fs::symlink_metadata(&path)?.file_type().is_symlink() {
        return Err(outside());
    }
    let absolute = fs::canonicalize(path)?;
    if absolute.parent() != Some(root) {
        return Err(outside());
    }
    Ok(absolute)
}

fn read_history_at(out: &Path) -> io::Result<ExportHistory> {
    let path = match direct_child(out, HISTORY_FILE) {
        Ok(path) => path,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ExportHistory::default()),
        Err(e) => return Err(e),
    };
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid export history file",
        ));
    }
    let mut json = Vec::new();
    File::open(path)?
        .take(MAX_HISTORY_BYTES + 1)
        .read_to_end(&mut json)?;
    if json.len() as u64 > MAX_HISTORY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "export history is too large",
        ));
    }
    serde_json::from_slice(&json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn read_export_history(out_dir: &str) -> Result<Vec<HistoryEntry>, String> {
    match fs::canonicalize(super::resolve_out_dir(out_dir)) {
        Ok(out) if out.is_dir() => read_history_at(&out)
            .map(|history| history.entries)
            .map_err(|e| e.to_string()),
        Ok(_) => Err("export output is not a directory".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

const CONFIRMATION_TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Serialize)]
pub struct ExportRecoveryPreview {
    pub review_id: u32,
    pub snapshot: String,
    pub snapshot_blake3: String,
    pub folder_name: String,
    pub artifacts: Vec<SnapshotArtifact>,
    pub can_audit_epub: bool,
}

struct Approval {
    id: u32,
    scope: String,
    snapshot: String,
    digest: String,
    source: PathBuf,
    destination: PathBuf,
    epub: Option<(String, u64, String)>,
    expires: Instant,
}

#[derive(Default)]
struct RecoveryState {
    generation: u32,
    approval: Option<Approval>,
    copying: bool,
    auditing: bool,
}

/// One owner window uses this native host. An inspection authorizes no write;
/// the guarded UI must explicitly confirm the same exact, unexpired preview.
#[derive(Clone, Default)]
pub struct ExportRecoveryHost(Arc<Mutex<RecoveryState>>);

impl ExportRecoveryHost {
    pub fn preview(&self, out_dir: &str, snapshot: &str) -> Result<ExportRecoveryPreview, String> {
        if out_dir.trim().is_empty() || out_dir.len() > 4096 {
            return Err("select an ordinary local export directory first".into());
        }
        let id = {
            let mut state = self.0.lock().map_err(|_| "recovery state unavailable")?;
            if state.copying {
                return Err("a recovery copy is already running".into());
            }
            state.approval = None;
            state.generation = state
                .generation
                .checked_add(1)
                .ok_or("recovery session exhausted")?;
            state.generation
        };
        let source = super::resolve_out_dir(out_dir);
        let (report, destination) =
            preview_snapshot_sibling(&source, snapshot).map_err(|error| error.to_string())?;
        let folder_name = destination
            .file_name()
            .and_then(|leaf| leaf.to_str())
            .ok_or("no supported recovery destination name")?
            .to_owned();
        let mut state = self.0.lock().map_err(|_| "recovery state unavailable")?;
        if state.generation != id || state.copying {
            return Err("the recovery selection changed; inspect it again".into());
        }
        let mut candidates = report.artifacts.iter().filter(|item| {
            Path::new(&item.file).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
        });
        let epub = match (candidates.next(), candidates.next()) {
            (Some(item), None) if item.archived.bytes <= ARCHIVED_EPUB_AUDIT_LIMIT => {
                Some((item.file.clone(), item.archived.bytes, item.archived.blake3.clone()))
            }
            _ => None,
        };
        let can_audit_epub = epub.is_some();
        state.approval = Some(Approval {
            id,
            scope: out_dir.to_owned(),
            snapshot: report.snapshot.clone(),
            digest: report.snapshot_blake3.clone(),
            source,
            destination,
            epub,
            expires: Instant::now() + CONFIRMATION_TTL,
        });
        Ok(ExportRecoveryPreview {
            review_id: id,
            snapshot: report.snapshot,
            snapshot_blake3: report.snapshot_blake3,
            folder_name,
            artifacts: report.artifacts,
            can_audit_epub,
        })
    }

    pub fn cancel(&self, review_id: u32) {
        if let Ok(mut state) = self.0.lock() {
            if state
                .approval
                .as_ref()
                .is_some_and(|approval| approval.id == review_id)
            {
                state.approval = None;
            }
        }
    }

    pub fn audit_epub(&self, review_id: u32) -> Result<EpubPackageAudit, String> {
        let (source, snapshot, (leaf, bytes, digest)) = {
            let mut state = self.0.lock().map_err(|_| "recovery state unavailable")?;
            if state.auditing || state.copying {
                return Err("a retained export operation is already running".into());
            }
            let approval = state.approval.as_ref()
                .filter(|grant| grant.id == review_id && Instant::now() < grant.expires)
                .ok_or("the archive selection expired or changed; inspect it again")?;
            let epub = approval.epub.clone().ok_or("need exactly one retained EPUB of at most 32 MiB")?;
            let selected = (approval.source.clone(), approval.snapshot.clone(), epub);
            state.auditing = true;
            selected
        };
        let audited = audit_archived_epub(&source, &snapshot, &leaf, bytes, &digest);
        let mut state = self.0.lock().map_err(|_| "recovery state unavailable")?;
        state.auditing = false;
        if !state.approval.as_ref().is_some_and(|grant| grant.id == review_id && Instant::now() < grant.expires) {
            return Err("the archive selection expired or changed; inspect it again".into());
        }
        audited
    }

    pub fn recover(
        &self,
        out_dir: &str,
        snapshot: &str,
        review_id: u32,
        expected: &str,
    ) -> Result<RecoveryResult, String> {
        let approval = {
            let mut state = self.0.lock().map_err(|_| "recovery state unavailable")?;
            if state.copying || state.auditing
                || !state
                    .approval
                    .as_ref()
                    .is_some_and(|approval| approval.id == review_id)
            {
                return Err("recovery confirmation is stale; inspect that snapshot again".into());
            }
            // One attempted use of this exact grant consumes it, even if a
            // later check or the filesystem refuses. Another ID cannot consume it.
            let approval = state.approval.take().ok_or("recovery preview required")?;
            if approval.scope != out_dir
                || approval.snapshot != snapshot
                || approval.digest != expected
                || Instant::now() >= approval.expires
            {
                return Err("recovery confirmation is stale; inspect that snapshot again".into());
            }
            state.copying = true;
            approval
        };
        let result = recover_snapshot_directory(
            &approval.source,
            &approval.snapshot,
            &approval.digest,
            &approval.destination,
        )
        .map(|report| RecoveryResult {
            folder: approval.destination.display().to_string(),
            files: report.files.into_iter().map(|file| file.file).collect(),
        })
        .map_err(|error| error.to_string());
        self.0
            .lock()
            .map_err(|_| "recovery state unavailable")?
            .copying = false;
        result
    }
}
