//! Opt-in offline content gate for an already selected, trusted local project.
//! Gate and actual EPUB build use the same owned IR. This does not auto-fix,
//! publish, evaluate distribution compliance, or sandbox an actively edited tree.
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use abf_ingest::{IngestedBook, SourceKind};
use abf_preflight::{PreflightCenter, PreflightOptions, Severity};
use abf_project::Bookfile;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{
    BookfileBuildScope, BuildReport, BuildRequest, PipelineError, prepare_bookfile_request,
};

#[path = "project_preflight.rs"]
mod project_preflight;
pub use project_preflight::preflight_configured_project;

#[path = "batch_receipt.rs"]
mod receipt;
#[path = "edition_history.rs"]
mod edition_history;
pub use edition_history::{inspect_registered_edition_lineage, RegisteredEditionLineage};
#[path = "snapshot_recovery.rs"]
mod snapshot_recovery;
pub use snapshot_recovery::{recover_snapshot_directory, preview_snapshot_sibling, audit_archived_epub, ARCHIVED_EPUB_AUDIT_LIMIT, SnapshotRecovery, RecoveredFile};
#[path = "workspace_starter.rs"]
mod workspace_starter;
pub use workspace_starter::{open_exact_workspace_starter, prepare_workspace_starter, WorkspaceStarterPlan};
#[path = "workspace_series.rs"]
mod workspace_series;
pub use workspace_series::{
    PreparedWorkspaceSeries, SeriesBuildArtifact, SeriesMemberPlan, inspect_workspace_series,
    preflight_workspace_saved_book, inspect_workspace_saved_book_for_proof, prepare_workspace_series, WorkspaceSavedBookCheck, WorkspaceEpubProofPlan, WorkspaceEpubProofObservation, WorkspaceProofVerification, WorkspaceProofComparison,
};

pub use receipt::{
    ATTEMPT_RECEIPT, ArtifactSeal, AttemptReceipt, AttemptSeal, inspect_receipt,
    recover_receipt_epub, VerifiedSealedEpub, read_sealed_epub, read_sealed_epub_for_review, StudioTrialArtifact,
    read_review_round_file, write_review_round_card,
};

#[path = "promo_delivery.rs"]
mod promo_delivery;
pub use promo_delivery::write_fresh_promo_directory;

const MIB: usize = 1024 * 1024;
const MAX_CONFIG: usize = 128 * 1024;
const MAX_SOURCE: usize = 8 * MIB;
const MAX_TOTAL: usize = 16 * MIB;
const MAX_BIB: usize = 512 * 1024;
const MAX_SOURCES: usize = 32;
const MAX_CHAPTERS: usize = 1024;
const MAX_BLOCKS: usize = 20_000;
const MAX_LINES: usize = 32_000;
const MAX_UNBROKEN_LINES: usize = 512;
const MAX_LINE_BYTES: usize = 64 * 1024;
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum BatchContentError {
    #[error("内容门仅支持已验证的本地 Windows 固定磁盘；不读取网络盘、设备路径或重定向路径")]
    UnsupportedVolume,
    #[error("内容门要求工程内普通文件及无链接/重解析点的目录")]
    UnsafeProject,
    #[error("无法读取所选工程中的配置或正文")]
    Unreadable,
    #[error("内容门超出配置、书稿、章节或参考文献的大小上限")]
    InputLimit,
    #[error("batch capture exceeds its remaining raw input allowance; split the selected projects")]
    CohortInputLimit,
    #[error("Bookfile 配置无效，请在本地检查配置（未复制任何原文）")]
    InvalidConfig,
    #[error(
        "内容门仅支持完整 EPUB、TXT/Markdown 章节及可选 UTF-8 BibTeX；PDF、样章及其他输入请单独检查"
    )]
    UnsupportedRecipe,
    #[error("正文存在阻止构建的错误；修订后重试此工程")]
    Blocked,
    #[error("不能创建新的隔离输出目录；既有内容未被替换")]
    OutputUnavailable,
    #[error("未完成 EPUB 构建；本次尝试未作为批量产物报告")]
    Build,
    #[error("尝试尚未完成或无封存回执；不会自动补记")]
    IncompleteAttempt,
    #[error("尝试标识、回执结构或摘要格式无效")]
    InvalidReceipt,
    #[error("回执字节与留存摘要不一致")]
    ReceiptChanged,
    #[error("EPUB 字节与成功尝试的封存回执不一致")]
    ArtifactChanged,
    #[error("expected approved inputs must be an exact lowercase BLAKE3 fingerprint")]
    InvalidInputDigest,
    #[error("current inputs differ from the reviewed snapshot; preflight again before building")]
    InputsChanged,
    #[error("reviewed inputs still have unresolved static export or channel blockers")]
    ReviewedProjectBlocked,
}

/// A locally retained, syntax-checked input digest, not an authorization or
/// claim about manuscript authenticity. The operator selects the exact project.
#[derive(Clone, Debug)]
pub struct ExpectedInputDigest(String);

impl std::str::FromStr for ExpectedInputDigest {
    type Err = BatchContentError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return Err(BatchContentError::InvalidInputDigest);
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentGate {
    pub ready: bool,
    pub errors: BTreeMap<String, usize>,
    pub warnings: BTreeMap<String, usize>,
    pub infos: BTreeMap<String, usize>,
}

pub struct PreparedBatchContent {
    request: BuildRequest,
    gate: ContentGate,
    inputs_blake3: String,
    source_bytes: usize,
}

pub struct GatedBatchBuild {
    pub report: BuildReport,
    pub seal: AttemptSeal,
}

impl PreparedBatchContent {
    pub fn review(&self) -> &ContentGate {
        &self.gate
    }

    /// Exact fingerprint and total input bytes of this already-owned review snapshot.
    pub fn retry_observation(&self) -> (&str, usize) {
        (&self.inputs_blake3, self.source_bytes)
    }

    pub fn build(self) -> Result<BuildReport, BatchContentError> {
        self.build_with_receipt().map(|completed| completed.report)
    }

    /// Build from the already-owned source snapshot only if its exact
    /// fingerprint matches the operator-retained preflight observation.
    pub fn build_with_expected_inputs(
        self,
        expected: &ExpectedInputDigest,
    ) -> Result<GatedBatchBuild, BatchContentError> {
        self.verify_expected_inputs(expected)?;
        self.build_with_receipt()
    }

    /// Check an exact retained input on the owned snapshot without rendering,
    /// reserving a destination, or granting authority to publish.
    pub fn verify_expected_inputs(
        &self,
        expected: &ExpectedInputDigest,
    ) -> Result<(), BatchContentError> {
        if self.inputs_blake3 != expected.0 {
            return Err(BatchContentError::InputsChanged);
        }
        let (formats, channel) = project_preflight::offline_review_parts(&self.request);
        if !self.gate.ready || !project_preflight::offline_checks_allow(&formats, channel.as_ref())
        {
            return Err(BatchContentError::ReviewedProjectBlocked);
        }
        Ok(())
    }

    pub fn build_with_receipt(mut self) -> Result<GatedBatchBuild, BatchContentError> {
        if !self.gate.ready {
            return Err(BatchContentError::Blocked);
        }
        let old_scope = std::mem::take(&mut self.request.out_dir);
        let base = old_scope
            .parent()
            .ok_or(BatchContentError::OutputUnavailable)?;
        let attempt = fresh_attempt(base)?;
        let marker = attempt.join(receipt::MARKER);
        let marker_status = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .and_then(|mut file| {
                file.write_all(b"Not a verified batch artifact. A failed attempt may be partial.\n")
            });
        if marker_status.is_err() {
            return Err(BatchContentError::OutputUnavailable);
        }
        self.request.out_dir = attempt;
        let report = super::build_book(&self.request).map_err(|_| BatchContentError::Build)?;
        let epub = report
            .epub
            .as_deref()
            .filter(|_| report.pdf.is_none())
            .ok_or(BatchContentError::Build)?;
        let seal =
            receipt::write_attempt(&self.request.out_dir, epub, self.gate, self.inputs_blake3)?;
        // Unsealed or interrupted attempts retain INCOMPLETE. Return public
        // metadata only after the create-only receipt is flushed and this marker removed.
        fs::remove_file(marker).map_err(|_| BatchContentError::Build)?;
        Ok(GatedBatchBuild { report, seal })
    }
}

/// Fail before path metadata or discovery can touch UNC, mapped/redirected
/// drives or unsupported platforms. The current verified lane is Windows.
#[cfg(windows)]
pub fn check_local_selection(path: &Path) -> Result<PathBuf, BatchContentError> {
    use std::path::Prefix;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn QueryDosDeviceW(name: *const u16, buffer: *mut u16, count: u32) -> u32;
    }

    let absolute = std::path::absolute(path).map_err(|_| BatchContentError::UnsafeProject)?;
    let mut components = absolute.components();
    let drive = match components.next() {
        Some(Component::Prefix(part)) => match part.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive.to_ascii_uppercase(),
            _ => return Err(BatchContentError::UnsupportedVolume),
        },
        _ => return Err(BatchContentError::UnsupportedVolume),
    };
    if components.next() != Some(Component::RootDir)
        || components
            .any(|component| !matches!(component, Component::Normal(name) if ordinary_name(name)))
    {
        return Err(BatchContentError::UnsafeProject);
    }
    let dos = [u16::from(drive), b':' as u16, 0];
    let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
    let mut mapping = [0u16; 1024];
    // Buffers are synchronous, NUL-terminated UTF-16 and all capacities explicit.
    let n = unsafe { QueryDosDeviceW(dos.as_ptr(), mapping.as_mut_ptr(), mapping.len() as u32) }
        as usize;
    if n == 0 || n > mapping.len() || unsafe { GetDriveTypeW(root.as_ptr()) } != 3 {
        return Err(BatchContentError::UnsupportedVolume);
    }
    let device = mapping[..n].split(|&x| x == 0).next().unwrap_or_default();
    let genuine_drive = String::from_utf16(device)
        .ok()
        .as_deref()
        .and_then(|s| s.strip_prefix(r"\Device\HarddiskVolume"))
        .is_some_and(|num| !num.is_empty() && num.bytes().all(|c| c.is_ascii_digit()));
    if !genuine_drive {
        return Err(BatchContentError::UnsupportedVolume);
    }
    Ok(absolute)
}

#[cfg(not(windows))]
pub fn check_local_selection(_: &Path) -> Result<PathBuf, BatchContentError> {
    Err(BatchContentError::UnsupportedVolume)
}

fn ordinary_name(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\\' | '/' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
    {
        return false;
    }
    // Even filename-looking legacy DOS device aliases are outside this lane.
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
    !["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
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

// Trust boundary: the explicit project and containing directories are trusted
// and quiescent as for ordinary batch. Refuse links instead of following them;
// validate path components before metadata of the next component is touched.
fn ordinary_path(path: &Path) -> Result<Metadata, BatchContentError> {
    let mut visited = PathBuf::new();
    let mut last = None;
    for (i, part) in path.components().enumerate() {
        if matches!(part, Component::RootDir | Component::Prefix(_)) {
            visited.push(part.as_os_str());
            continue;
        }
        if i > 48
            || last.as_ref().is_some_and(|meta: &Metadata| !meta.is_dir())
            || !matches!(part, Component::Normal(name) if ordinary_name(name))
        {
            return Err(BatchContentError::UnsafeProject);
        }
        visited.push(part.as_os_str());
        let meta = fs::symlink_metadata(&visited).map_err(|_| BatchContentError::Unreadable)?;
        if linklike(&meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(BatchContentError::UnsafeProject);
        }
        last = Some(meta);
    }
    last.ok_or(BatchContentError::UnsafeProject)
}

fn scoped_input(base: &Path, raw: &str) -> Result<PathBuf, BatchContentError> {
    let rel = Path::new(raw);
    if raw.is_empty()
        || rel
            .components()
            .any(|c| !matches!(c, Component::Normal(name) if ordinary_name(name)))
    {
        return Err(BatchContentError::UnsafeProject);
    }
    let path = base.join(rel);
    if !ordinary_path(&path)?.is_file() {
        return Err(BatchContentError::UnsafeProject);
    }
    let actual = path
        .canonicalize()
        .map_err(|_| BatchContentError::Unreadable)?;
    if !actual.starts_with(base) {
        return Err(BatchContentError::UnsafeProject);
    }
    Ok(actual)
}

fn open_ordinary_read(path: &Path, cap: u64) -> Result<(File, u64), BatchContentError> {
    let meta = ordinary_path(path)?;
    if !meta.is_file() {
        return Err(BatchContentError::UnsafeProject);
    }
    if meta.len() > cap {
        return Err(BatchContentError::InputLimit);
    }
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Open the final component itself; deny concurrent shared writes/delete
        // while the owned snapshot is read. Parents are checked before traversal.
        open.custom_flags(0x0020_0000).share_mode(1);
    }
    let file: File = open.open(path).map_err(|_| BatchContentError::Unreadable)?;
    let open_meta = file.metadata().map_err(|_| BatchContentError::Unreadable)?;
    if linklike(&open_meta) || !open_meta.is_file() {
        return Err(BatchContentError::UnsafeProject);
    }
    if open_meta.len() > cap {
        return Err(BatchContentError::InputLimit);
    }
    Ok((file, open_meta.len()))
}

fn bounded_read(path: &Path, cap: usize) -> Result<Vec<u8>, BatchContentError> {
    let (file, expected_len) = open_ordinary_read(path, cap as u64)?;
    let mut owned = Vec::with_capacity(expected_len as usize);
    file.take(cap as u64 + 1)
        .read_to_end(&mut owned)
        .map_err(|_| BatchContentError::Unreadable)?;
    if owned.len() > cap {
        return Err(BatchContentError::InputLimit);
    }
    if owned.len() as u64 != expected_len {
        return Err(BatchContentError::Unreadable);
    }
    Ok(owned)
}

pub(super) struct EditionInputs {
    total: usize,
    limit: usize,
    cohort_limited: bool,
    chapters: usize,
    blocks: usize,
    lines: usize,
    fingerprint: blake3::Hasher,
}
impl EditionInputs {
    fn read_source(&self, path: &Path, member_cap: usize) -> Result<Vec<u8>, BatchContentError> {
        let remaining = self.limit - self.total;
        match bounded_read(path, member_cap.min(remaining)) {
            Err(BatchContentError::InputLimit) if self.cohort_limited && remaining < member_cap =>
                Err(BatchContentError::CohortInputLimit),
            result => result,
        }
    }

    fn remember(&mut self, role: u8, bytes: &[u8]) {
        // Explicit framing preserves role, input order, length and exact bytes,
        // with no filenames, original text, or paths in the emitted receipt.
        self.fingerprint.update(&[role]);
        self.fingerprint.update(&(bytes.len() as u64).to_le_bytes());
        self.fingerprint.update(bytes);
    }

    pub(super) fn chapter(
        &mut self,
        base: &Path,
        source: &str,
    ) -> Result<IngestedBook, BatchContentError> {
        let file = scoped_input(base, source)?;
        let source = match file
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "txt" | "text" => SourceKind::Txt,
            "md" | "markdown" => SourceKind::Markdown,
            _ => return Err(BatchContentError::UnsupportedRecipe),
        };
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名");
        let bytes = self.read_source(&file, MAX_SOURCE)?;
        self.total += bytes.len();
        self.remember(b'T', &bytes);
        let (text, guess) = abf_ingest::decode(&bytes);
        // Bound raw-line lookahead before shared structure reconstruction, not
        // just the number of blocks it produces after a possibly long run.
        let mut unbroken = 0;
        for line in text.lines() {
            self.lines += 1;
            if line.trim().is_empty() {
                unbroken = 0;
            } else {
                unbroken += 1;
            }
            if self.lines > MAX_LINES
                || unbroken > MAX_UNBROKEN_LINES
                || line.len() > MAX_LINE_BYTES
            {
                return Err(BatchContentError::InputLimit);
            }
        }
        let (book, stats) = abf_ingest::structure::reconstruct(&text, stem);
        self.chapters += book.chapters.len();
        self.blocks += book.total_blocks();
        if self.chapters > MAX_CHAPTERS || self.blocks > MAX_BLOCKS {
            return Err(BatchContentError::InputLimit);
        }
        Ok(IngestedBook {
            book,
            encoding: Some(guess),
            source,
            stats,
        })
    }

    pub(super) fn bibliography(
        &mut self,
        base: &Path,
        path: &str,
    ) -> Result<String, BatchContentError> {
        let file = scoped_input(base, path)?;
        let bytes = self.read_source(&file, MAX_BIB)?;
        self.total += bytes.len();
        self.remember(b'B', &bytes);
        String::from_utf8(bytes).map_err(|_| BatchContentError::UnsupportedRecipe)
    }
}

pub fn prepare_bookfile(path: &Path) -> Result<PreparedBatchContent, BatchContentError> {
    prepare_bookfile_with_remaining_input(path, MAX_TOTAL)
}

/// Capture a local project's raw sources without exceeding the caller's
/// remaining batch allowance. The legacy per-project limits still apply.
pub fn prepare_bookfile_with_remaining_input(
    path: &Path,
    remaining_bytes: usize,
) -> Result<PreparedBatchContent, BatchContentError> {
    if remaining_bytes == 0 {
        return Err(BatchContentError::CohortInputLimit);
    }
    let (base, bookfile, bytes) = load_bounded_project(path)?;
    check_output_scope(&base)?;
    prepare_effective_member(&bookfile, &base, &bytes, InputCaptureBudget {
        raw_bytes: remaining_bytes,
        cohort_limited: remaining_bytes < MAX_TOTAL,
    })
}

#[derive(Clone, Copy)]
struct InputCaptureBudget {
    raw_bytes: usize,
    cohort_limited: bool,
}

impl From<usize> for InputCaptureBudget {
    fn from(raw_bytes: usize) -> Self {
        Self { raw_bytes, cohort_limited: false }
    }
}

fn load_bounded_project(path: &Path) -> Result<(PathBuf, Bookfile, Vec<u8>), BatchContentError> {
    let path = check_local_selection(path)?;
    if !ordinary_path(&path)?.is_file() {
        return Err(BatchContentError::UnsafeProject);
    }
    let path = path
        .canonicalize()
        .map_err(|_| BatchContentError::UnsafeProject)?;
    let base = path.parent().ok_or(BatchContentError::UnsafeProject)?;
    let bytes = bounded_read(&path, MAX_CONFIG)?;
    let bookfile = Bookfile::parse_validated(
        std::str::from_utf8(&bytes).map_err(|_| BatchContentError::InvalidConfig)?,
    )
    .map_err(|_| BatchContentError::InvalidConfig)?;
    Ok((base.to_path_buf(), bookfile, bytes))
}

fn prepare_effective_member(
    bookfile: &Bookfile,
    base: &Path,
    config_identity: &[u8],
    input_limit: impl Into<InputCaptureBudget>,
) -> Result<PreparedBatchContent, BatchContentError> {
    if !ordinary_name(std::ffi::OsStr::new(&super::safe_name(
        &bookfile.book.title,
    ))) || bookfile.export.formats.len() != 1
        || !bookfile.export.formats[0].eq_ignore_ascii_case("epub")
        || bookfile.export.sample_chapters.is_some()
    {
        return Err(BatchContentError::UnsupportedRecipe);
    }
    let (request, inputs) = prepare_bounded_request(bookfile, base, config_identity, input_limit)?;
    let quality = PreflightCenter::run(
        &request.book,
        &PreflightOptions {
            commercial: request.commercial,
            run_proofread: false,
            ..PreflightOptions::default()
        },
    );
    let gate = content_counts(&quality);
    Ok(PreparedBatchContent {
        request,
        gate,
        inputs_blake3: inputs.fingerprint.finalize().to_hex().to_string(),
        source_bytes: inputs.total,
    })
}

fn prepare_bounded_request(
    bookfile: &Bookfile,
    base: &Path,
    config_identity: &[u8],
    input_limit: impl Into<InputCaptureBudget>,
) -> Result<(BuildRequest, EditionInputs), BatchContentError> {
    if bookfile.chapters.len() > MAX_SOURCES
        || bookfile.book.title.len() > 256
        || bookfile.visual.width > 8192
        || bookfile.visual.height > 8192
    {
        return Err(BatchContentError::InputLimit);
    }
    let input_limit = input_limit.into();
    let mut inputs = EditionInputs {
        total: 0,
        limit: input_limit.raw_bytes.min(MAX_TOTAL),
        cohort_limited: input_limit.cohort_limited,
        chapters: 0,
        blocks: 0,
        lines: 0,
        fingerprint: blake3::Hasher::new_derive_key("AutoBookForge gated batch inputs v1"),
    };
    inputs.remember(b'C', config_identity);
    let scope = BookfileBuildScope {
        output: base.join("output"),
        workspace_root: None,
        workspace_fingerprint: None,
    };
    let request =
        prepare_bookfile_request(bookfile, base, &scope, Some(&mut inputs)).map_err(|error| {
            match error {
                PipelineError::BatchContent(error) => error,
                _ => BatchContentError::InvalidConfig,
            }
        })?;
    Ok((request, inputs))
}

fn content_counts(quality: &abf_preflight::GateReport) -> ContentGate {
    let mut gate = ContentGate {
        ready: quality.ready,
        errors: BTreeMap::new(),
        warnings: BTreeMap::new(),
        infos: BTreeMap::new(),
    };
    for check in &quality.diagnostics {
        let bucket = match check.severity {
            Severity::Error => &mut gate.errors,
            Severity::Warning => &mut gate.warnings,
            Severity::Info => &mut gate.infos,
        };
        *bucket.entry(check.code.clone()).or_insert(0) += 1;
    }
    gate
}

fn check_output_scope(base: &Path) -> Result<(), BatchContentError> {
    let output = base.join("output");
    let namespace = output.join("batch-content");
    for dir in [&output, &namespace] {
        match fs::symlink_metadata(dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Ok(meta)
                if meta.is_dir()
                    && !linklike(&meta)
                    && fs::canonicalize(dir).ok().as_deref() == Some(dir.as_path()) => {}
            _ => return Err(BatchContentError::UnsafeProject),
        }
    }
    Ok(())
}

fn fresh_attempt(base: &Path) -> Result<PathBuf, BatchContentError> {
    check_output_scope(base)?;
    check_local_selection(base)?;
    if !ordinary_path(base)?.is_dir() {
        return Err(BatchContentError::UnsafeProject);
    }
    let output = base.join("output");
    let namespace = output.join("batch-content");
    for directory in [&output, &namespace] {
        match fs::create_dir(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if !ordinary_path(directory).is_ok_and(|m| m.is_dir())
                    || fs::canonicalize(directory).ok().as_deref() != Some(directory.as_path())
                {
                    return Err(BatchContentError::UnsafeProject);
                }
            }
            Err(_) => return Err(BatchContentError::OutputUnavailable),
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| BatchContentError::OutputUnavailable)?
        .as_nanos();
    let seq = ATTEMPT.fetch_add(1, Ordering::Relaxed);
    let fresh = namespace.join(format!("run-{stamp:x}-{:x}-{seq:x}", std::process::id()));
    fs::create_dir(&fresh).map_err(|_| BatchContentError::OutputUnavailable)?;
    Ok(fresh)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reviewed_capture_applies_remaining_source_budget_before_preparing() {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = parent.join(format!("abf-capture-budget-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let config = root.join("Bookfile.toml");
        let a = root.join("a.md");
        let b = root.join("b.md");
        fs::write(&config, "[book]\ntitle='Budget Review'\n[[chapters]]\nsource='a.md'\n[[chapters]]\nsource='b.md'\n[visual]\nemit_artwork=false\n").unwrap();
        let part_a = b"# First\n\nAn original paragraph.";
        let part_b = b"# Second\n\nAnother original paragraph.";
        fs::write(&a, part_a).unwrap();
        fs::write(&b, part_b).unwrap();
        let total = part_a.len() + part_b.len();
        let plain = prepare_bookfile(&config).unwrap();
        let exact = prepare_bookfile_with_remaining_input(&config, total).unwrap();
        assert_eq!(plain.retry_observation(), exact.retry_observation());
        assert_eq!(exact.retry_observation().1, total);
        assert!(matches!(prepare_bookfile_with_remaining_input(&config, total - 1),
                         Err(BatchContentError::CohortInputLimit)));
        assert!(matches!(prepare_bookfile_with_remaining_input(&config, 0),
                         Err(BatchContentError::CohortInputLimit)));
        assert!(!root.join("output").exists());
        assert_eq!(fs::read(&a).unwrap(), part_a);
        assert_eq!(fs::read(&b).unwrap(), part_b);
        for file in [config, a, b] {
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn successful_gate_builds_the_owned_snapshot_not_a_second_source_read() {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = parent.join(format!("abf-gate-snapshot-{}-{nanos}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let config = root.join("Bookfile.toml");
        let chapter = root.join("chapter.md");
        fs::write(&config, "[book]\ntitle='Owned Book'\n[[chapters]]\nsource='chapter.md'\n[visual]\nemit_artwork=false\n").unwrap();
        fs::write(&chapter, b"# Owned\n\nGateSnapshotExact prose.\n").unwrap();
        let planned = prepare_bookfile(&config).unwrap();
        assert!(planned.review().ready);
        assert!(!root.join("output").exists());
        let input_digest = planned.inputs_blake3.clone();
        fs::write(&chapter, b"# Changed\n\nNewUnreviewedFixture prose.\n").unwrap();
        assert_ne!(
            prepare_bookfile(&config).unwrap().inputs_blake3,
            input_digest
        );
        let completed = planned.build_with_receipt().unwrap();
        let seal = completed.seal;
        let epub = completed.report.epub.unwrap();
        assert_eq!(seal.receipt.inputs_blake3, input_digest);
        assert!(!seal.receipt.publication_approved);
        let mut archive = zip::ZipArchive::new(fs::File::open(&epub).unwrap()).unwrap();
        let mut chapter_xml = String::new();
        archive
            .by_name("OEBPS/text/chapter-000.xhtml")
            .unwrap()
            .read_to_string(&mut chapter_xml)
            .unwrap();
        assert!(chapter_xml.contains("GateSnapshotExact"));
        assert!(!chapter_xml.contains("NewUnreviewedFixture"));
        drop(archive);

        let out = epub.parent().unwrap();
        let receipt_path = out.join(ATTEMPT_RECEIPT);
        let receipt_bytes = fs::read(&receipt_path).unwrap();
        let original_epub = fs::read(&epub).unwrap();
        let run = &seal.receipt.run_id;
        let expected = &seal.receipt_blake3;
        let read = inspect_receipt(&root, run, expected).unwrap();
        assert_eq!(read.receipt_blake3, *expected);
        assert_eq!(
            read.receipt.artifact.blake3,
            abf_ir::content_fingerprint(&original_epub)
        );
        assert_eq!(fs::read(&receipt_path).unwrap(), receipt_bytes);
        assert_eq!(fs::read(&epub).unwrap(), original_epub);
        assert!(!out.join(receipt::MARKER).exists());
        assert!(matches!(
            inspect_receipt(&root, "../run-1-2-3", expected),
            Err(BatchContentError::InvalidReceipt)
        ));

        let mut changed_artifact = original_epub.clone();
        *changed_artifact.last_mut().unwrap() ^= 1;
        fs::write(&epub, changed_artifact).unwrap();
        assert!(matches!(
            inspect_receipt(&root, run, expected),
            Err(BatchContentError::ArtifactChanged)
        ));
        fs::write(&epub, &original_epub).unwrap();

        let mut changed = receipt_bytes.clone();
        changed.push(b' ');
        fs::write(&receipt_path, changed).unwrap();
        assert!(matches!(
            inspect_receipt(&root, run, expected),
            Err(BatchContentError::ReceiptChanged)
        ));
        let mut forged = seal.receipt.clone();
        forged.artifact.filename = "../outside.epub".into();
        let forged = serde_json::to_vec(&forged).unwrap();
        fs::write(&receipt_path, &forged).unwrap();
        assert!(matches!(
            inspect_receipt(&root, run, &abf_ir::content_fingerprint(&forged)),
            Err(BatchContentError::InvalidReceipt)
        ));
        fs::write(&receipt_path, &receipt_bytes).unwrap();

        let incomplete = out.join(receipt::MARKER);
        fs::write(&incomplete, b"synthetic incomplete state").unwrap();
        assert!(matches!(
            inspect_receipt(&root, run, expected),
            Err(BatchContentError::IncompleteAttempt)
        ));
        assert_eq!(
            fs::read(&incomplete).unwrap(),
            b"synthetic incomplete state"
        );
        fs::remove_file(&incomplete).unwrap();
        fs::remove_file(&receipt_path).unwrap();
        assert!(matches!(
            inspect_receipt(&root, run, expected),
            Err(BatchContentError::IncompleteAttempt)
        ));
        assert!(!receipt_path.exists());

        assert_eq!(
            fs::read(&chapter).unwrap(),
            b"# Changed\n\nNewUnreviewedFixture prose.\n"
        );
        assert!(matches!(
            scoped_input(&root, "../outside.md"),
            Err(BatchContentError::UnsafeProject)
        ));
        fs::write(&chapter, "text\n".repeat(MAX_UNBROKEN_LINES + 1)).unwrap();
        assert!(matches!(
            prepare_bookfile(&config),
            Err(BatchContentError::InputLimit)
        ));
        assert!(
            root.canonicalize()
                .unwrap()
                .parent()
                .is_some_and(|p| p == parent)
        );
        assert!(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("abf-gate-snapshot-")
        );
        fs::remove_dir_all(root).unwrap();
    }
}
