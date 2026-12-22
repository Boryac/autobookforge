//! Offline, deterministic batch discovery, preflight, and per-project reports.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path, PathBuf};

use abf_pipeline::batch_release::{self, AttemptSeal, ContentGate, ExpectedInputDigest};
use abf_project::{Bookfile, bookfile::DEFAULT_BOOKFILE};

#[path = "failed_replay.rs"]
mod failed_replay;
#[path = "reviewed_cohort.rs"]
mod reviewed_cohort;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Bookfile 路径或工程目录（目录只发现自身与一层子目录）。
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    /// 只检查、不输出产物；只有另加 --content-gate 才读取有限的正文。
    #[arg(long)]
    dry_run: bool,
    /// Windows 本地完整 EPUB：查正文后仅构建通过的项目，保留已有产物。
    /// 错误阻止构建；警告与提示仅报告。不精修、不发布。
    #[arg(long)]
    content_gate: bool,
    /// 只检查或重试一个工程：指定一个本地根目录及其精确直属项目名；点号表示根目录自身。
    /// 不接收历史报告、绝对路径、路径分隔符或命令字符串。
    #[arg(long, requires = "content_gate", value_name = "PROJECT_ID")]
    only_project: Option<String>,
    /// Check or build one exact selected project only if its input digest matches reviewed bytes.
    #[arg(long, value_name = "BLAKE3", requires_all = ["content_gate", "only_project"],
        conflicts_with_all = ["inspect_run", "recover_run"])]
    expect_inputs_blake3: Option<ExpectedInputDigest>,
    /// 只读核验一个已完成的内容门尝试。输入必须为单个已选工程根目录；不会扫描其它尝试。
    #[arg(long, value_name = "RUN_ID", requires = "receipt_blake3",
        conflicts_with_all = ["content_gate", "dry_run", "only_project"])]
    inspect_run: Option<String>,
    /// Copy an exact sealed run's EPUB into an explicit fresh local file.
    #[arg(long, value_name = "RUN_ID", requires_all = ["receipt_blake3", "recover_to"],
        conflicts_with_all = ["inspect_run", "content_gate", "dry_run", "only_project"])]
    recover_run: Option<String>,
    /// Destination must not exist; its parent must already exist.
    #[arg(long, value_name = "NEW_EPUB", requires = "recover_run")]
    recover_to: Option<PathBuf>,
    /// 成功批量报告中已留存的回执 BLAKE3，不从目录或历史报告自动选择。
    #[arg(long, value_name = "BLAKE3")]
    receipt_blake3: Option<String>,
    /// Explicit local content-gate report from a previous single-root run.
    #[arg(long, requires_all = ["retry_report_blake3", "content_gate", "json"],
        conflicts_with_all = ["only_project", "expect_inputs_blake3", "inspect_run", "recover_run", "receipt_blake3"])]
    retry_report: Option<PathBuf>,
    /// Lowercase BLAKE3 of the exact prior report; an integrity check, not a signature.
    #[arg(long, requires = "retry_report", value_name = "BLAKE3")]
    retry_report_blake3: Option<String>,
    /// Optional exact previously failed project ID. Repeat to split a large retry set.
    #[arg(long, requires = "retry_report", value_name = "PROJECT_ID")]
    retry_project: Vec<String>,
    /// Fresh reviewed digest for each selected project (PROJECT_ID=BLAKE3). Required to build.
    #[arg(long, requires = "retry_report", conflicts_with = "dry_run", value_name = "PROJECT_ID=BLAKE3")]
    retry_input: Vec<String>,
    /// Explicit direct local project to review or build in this cohort; repeat up to eight.
    #[arg(long, requires_all=["content_gate","json"], conflicts_with_all=["only_project","expect_inputs_blake3","inspect_run","recover_run","receipt_blake3","retry_report"])]
    review_project: Vec<String>,
    /// Exact digest from the cohort dry-run, repeated once per project to build.
    #[arg(long, requires="review_project", conflicts_with="dry_run", value_name="PROJECT_ID=BLAKE3")]
    review_input: Vec<String>,
    /// 将逐工程结果与失败路径清单以 JSON 写入标准输出。
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ready,
    Built,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputReview {
    Unavailable,
    Match,
    Mismatch,
    ReviewBlockers,
}

impl InputReview {
    fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Match => "match",
            Self::Mismatch => "mismatch",
            Self::ReviewBlockers => "review_blockers",
        }
    }
}

struct Job {
    input: PathBuf,
    bookfile: Option<PathBuf>,
    outcome: Outcome,
    message: Option<String>,
    artifacts: Vec<PathBuf>,
    gate: Option<ContentGate>,
    receipt: Option<AttemptSeal>,
    phase: &'static str,
    project_id: Option<String>,
    input_review: InputReview,
}

struct Report {
    schema_version: u8,
    dry_run: bool,
    jobs: Vec<Job>,
    // Paths are data, not shell syntax. The caller selects what to rerun.
    retry_bookfiles: Vec<PathBuf>,
}

pub(crate) fn run(args: Args) -> Result<bool, Box<dyn std::error::Error>> {
    if !args.review_project.is_empty() {
        return reviewed_cohort::run(args);
    }
    if args.retry_report.is_some() {
        return failed_replay::run(args);
    }
    if let Some(run) = args.recover_run.as_deref() {
        let [project] = args.inputs.as_slice() else {
            return Err("--recover-run requires exactly one local project root".into());
        };
        return recover_only(
            project,
            run,
            args.receipt_blake3
                .as_deref()
                .ok_or("missing receipt digest")?,
            args.recover_to
                .as_deref()
                .ok_or("missing explicit EPUB destination")?,
            args.json,
        );
    }

    if let Some(run) = args.inspect_run.as_deref() {
        let [project] = args.inputs.as_slice() else {
            return Err("--inspect-run 需要且仅接受一个本地工程根目录".into());
        };
        let expected = args
            .receipt_blake3
            .as_deref()
            .ok_or("--inspect-run 需要 --receipt-blake3")?;
        return inspect_only(project, run, expected, args.json);
    }
    if args.receipt_blake3.is_some() {
        return Err("--receipt-blake3 requires --inspect-run or --recover-run".into());
    }
    let mut discovered = BTreeSet::new();
    let mut failures = BTreeMap::new();
    const MAX_JOBS: usize = 64;
    if args.content_gate && args.inputs.len() > MAX_JOBS {
        return Err("内容门每次最多处理 64 个输入或项目；请分批运行".into());
    }
    if args.only_project.is_some() && args.inputs.len() != 1 {
        return Err("--only-project 需要且仅接受一个本地根目录".into());
    }
    let selection_root = if args.content_gate && args.inputs.len() == 1 {
        approved_retry_root(&args.inputs[0]).ok()
    } else {
        None
    };
    if let Some(id) = &args.only_project {
        let root = selection_root
            .as_deref()
            .ok_or("--only-project 需要可核验的本地根目录")?;
        if !valid_project_id(id) {
            return Err("--only-project 只接受精确直属项目名或 .，不接受路径".into());
        }
        match select_project(root, id) {
            Ok(path) => {
                discovered.insert(path);
            }
            Err(error) => {
                let path = if id == "." {
                    root.to_path_buf()
                } else {
                    root.join(id)
                };
                failures.insert(path, error);
            }
        }
    } else {
        discover_batch(&args, &mut discovered, &mut failures, MAX_JOBS)?;
    }
    if discovered.is_empty() && failures.is_empty() {
        failures.insert(PathBuf::from("."), "未找到 Bookfile.toml".into());
    }

    let mut counts = BTreeMap::new();
    for path in &discovered {
        if let Some(parent) = path.parent() {
            *counts.entry(parent).or_insert(0usize) += 1;
        }
    }
    let mut jobs: Vec<_> = failures
        .into_iter()
        .map(|(input, message)| failed(input, None, message))
        .collect();
    let mut retry_bookfiles = Vec::new();
    for path in &discovered {
        let project_id = selection_root
            .as_deref()
            .and_then(|root| project_id_for(root, path));
        let mut gate = None;
        let mut receipt = None;
        let mut phase = "configuration";
        let mut input_review = InputReview::Unavailable;
        let parent = path.parent().expect("canonical file paths have a parent");
        let result = if counts.get(parent).copied().unwrap_or(0) > 1 {
            Err("同一工程目录内有多个 Bookfile，无法安全共用 output".into())
        } else if args.content_gate {
            batch_release::prepare_bookfile(path)
                .map_err(|err| err.to_string())
                .and_then(|prepared| {
                    phase = "content_gate";
                    gate = Some(prepared.review().clone());
                    if let Some(expected) = args.expect_inputs_blake3.as_ref() {
                        phase = "input_binding";
                        match prepared.verify_expected_inputs(expected) {
                            Ok(()) => input_review = InputReview::Match,
                            Err(error) => {
                                input_review = match error {
                                    batch_release::BatchContentError::InputsChanged => {
                                        InputReview::Mismatch
                                    }
                                    batch_release::BatchContentError::ReviewedProjectBlocked => {
                                        phase = "review_blockers";
                                        InputReview::ReviewBlockers
                                    }
                                    _ => InputReview::Unavailable,
                                };
                                return Err(error.to_string());
                            }
                        }
                    }
                    if !prepared.review().ready {
                        return Err(batch_release::BatchContentError::Blocked.to_string());
                    }
                    if args.dry_run {
                        return Ok((Outcome::Ready, Vec::new()));
                    }
                    phase = "build";
                    // A bound request above was checked on this exact owned
                    // candidate; build does not reopen its author inputs.
                    let built = prepared
                        .build_with_receipt()
                        .map_err(|error| error.to_string())?;
                    receipt = Some(built.seal);
                    Ok((Outcome::Built, built.report.epub.into_iter().collect()))
                })
        } else {
            preflight(path).and_then(|_| {
                if args.dry_run {
                    return Ok((Outcome::Ready, Vec::new()));
                }
                let built = abf_pipeline::build_from_bookfile(path).map_err(|e| e.to_string())?;
                let artifacts = built.epub.into_iter().chain(built.pdf).collect::<Vec<_>>();
                Ok((Outcome::Built, artifacts))
            })
        };
        match result {
            Ok((outcome, artifacts)) => jobs.push(Job {
                input: path.clone(),
                bookfile: Some(path.clone()),
                outcome,
                message: None,
                artifacts,
                gate,
                receipt,
                phase,
                project_id,
                input_review,
            }),
            Err(message) => {
                retry_bookfiles.push(path.clone());
                let mut job = failed(path.clone(), Some(path.clone()), message);
                job.gate = gate;
                job.phase = phase;
                job.project_id = project_id;
                job.input_review = input_review;
                jobs.push(job);
            }
        }
    }

    let has_failed = jobs.iter().any(|job| job.outcome == Outcome::Failed);
    let report = Report {
        schema_version: 1,
        dry_run: args.dry_run,
        jobs,
        retry_bookfiles,
    };
    if args.json {
        let jobs: Vec<_> = report
            .jobs
            .iter()
            .map(|job| {
                let outcome = match job.outcome {
                    Outcome::Ready => "ready",
                    Outcome::Built => "built",
                    Outcome::Failed => "failed",
                };
                let artifacts: Vec<_> = job
                    .artifacts
                    .iter()
                    .map(|path| path.to_string_lossy())
                    .collect();
                let mut row = serde_json::json!({
                    "input": job.input.to_string_lossy(),
                    "bookfile": job.bookfile.as_ref().map(|path| path.to_string_lossy()),
                    "outcome": outcome,
                    "message": job.message,
                    "artifacts": artifacts,
                });
                if args.content_gate {
                    row["phase"] = serde_json::json!(job.phase);
                    row["content_gate"] = serde_json::json!(job.gate);
                    row["attempt_receipt"] = serde_json::json!(job.receipt);
                    if args.expect_inputs_blake3.is_some() {
                        row["input_review_status"] = serde_json::json!(job.input_review.label());
                        // Preserve P59 build semantics; dry-run explicitly
                        // reports the no-build verification as its own outcome.
                        row["input_binding_verified"] = serde_json::json!(
                            job.receipt.is_some()
                                || (report.dry_run && job.input_review == InputReview::Match)
                        );
                    }
                    if selection_root.is_some() {
                        row["project_id"] = serde_json::json!(job.project_id);
                    }
                }
                row
            })
            .collect();
        let retry_bookfiles: Vec<_> = report
            .retry_bookfiles
            .iter()
            .map(|path| path.to_string_lossy())
            .collect();
        let mut json = serde_json::json!({
            "schema_version": report.schema_version,
            "dry_run": report.dry_run,
            "jobs": jobs,
            "retry_bookfiles": retry_bookfiles,
        });
        if args.content_gate {
            json["content_gate"] = serde_json::json!(true);
            json["publication_approved"] = serde_json::json!(false);
            if let Some(root) = selection_root.as_deref() {
                json["retry_root_blake3"] = serde_json::json!(failed_replay::root_identity(root));
                let retry_projects: Vec<_> = report
                    .jobs
                    .iter()
                    .filter(|job| job.outcome == Outcome::Failed)
                    .filter_map(|job| job.project_id.as_deref())
                    .collect();
                json["retry_projects"] = serde_json::json!(retry_projects);
            }
            if let Some(id) = &args.only_project {
                json["selected_project"] = serde_json::json!(id);
            }
        }
        println!("{}", serde_json::to_string_pretty(&json)?);
    } else {
        for job in &report.jobs {
            let label = match job.outcome {
                Outcome::Ready => "READY",
                Outcome::Built => "OK",
                Outcome::Failed => "FAIL",
            };
            println!(
                "[{label}] {}{}",
                job.input.display(),
                job.message
                    .as_deref()
                    .map_or_else(String::new, |m| format!(": {m}"))
            );
            if job.outcome == Outcome::Failed {
                if let Some(id) = &job.project_id {
                    println!("  可单独重试项目：{id}");
                }
            }
            if let Some(gate) = &job.gate {
                for (level, diagnostics) in [
                    ("ERROR", &gate.errors),
                    ("WARN", &gate.warnings),
                    ("INFO", &gate.infos),
                ] {
                    for (code, count) in diagnostics {
                        println!("  {level} {code} × {count}");
                    }
                }
            }
            if args.expect_inputs_blake3.is_some() {
                println!("  Input review: {}", job.input_review.label());
            }
            if let Some(receipt) = &job.receipt {
                println!(
                    "  {} 回执 BLAKE3：{}",
                    receipt.receipt.run_id, receipt.receipt_blake3
                );
            }
            for output in &job.artifacts {
                println!("  {}", output.display());
            }
        }
        let failed_count = report
            .jobs
            .iter()
            .filter(|job| job.outcome == Outcome::Failed)
            .count();
        println!(
            "批量{}：{} 成功 / {} 失败",
            if args.dry_run { "预检" } else { "构建" },
            report.jobs.len() - failed_count,
            failed_count
        );
    }
    Ok(!has_failed)
}

fn recover_only(
    project: &Path,
    run: &str,
    expected: &str,
    destination: &Path,
    json: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    match batch_release::recover_receipt_epub(project, run, expected, destination) {
        Ok(seal) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "schema_version": 1,
                        "operation": "recover_run",
                        "verified": true,
                        "publication_approved": false,
                        "run_id": seal.receipt.run_id,
                        "artifact": seal.receipt.artifact,
                        "receipt_blake3": seal.receipt_blake3,
                    }))?
                );
            } else {
                println!("Verified sealed EPUB copied to {}", destination.display());
            }
            Ok(true)
        }
        Err(error) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "schema_version": 1,
                        "operation": "recover_run",
                        "verified": false,
                        "publication_approved": false,
                        "error_code": receipt_error_code(&error),
                        "message": error.to_string(),
                    }))?
                );
            } else {
                eprintln!("{error}");
            }
            Ok(false)
        }
    }
}

fn receipt_error_code(error: &batch_release::BatchContentError) -> &'static str {
    use batch_release::BatchContentError;
    match error {
        BatchContentError::InvalidReceipt => "invalid_receipt",
        BatchContentError::IncompleteAttempt => "incomplete_attempt",
        BatchContentError::ReceiptChanged => "receipt_changed",
        BatchContentError::ArtifactChanged => "artifact_changed",
        BatchContentError::UnsupportedVolume => "unsupported_volume",
        BatchContentError::UnsafeProject => "unsafe_project",
        BatchContentError::InputLimit => "size_limit",
        BatchContentError::OutputUnavailable => "output_unavailable",
        _ => "unreadable",
    }
}

fn inspect_only(
    project: &Path,
    run: &str,
    expected: &str,
    json: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let seal = match batch_release::inspect_receipt(project, run, expected) {
        Ok(seal) => seal,
        Err(error) => {
            let code = receipt_error_code(&error);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "schema_version": 1,
                        "operation": "inspect_run",
                        "verified": false,
                        "read_only": true,
                        "publication_approved": false,
                        "error_code": code,
                        "message": error.to_string(),
                    }))?
                );
            } else {
                eprintln!("{error}");
            }
            return Ok(false);
        }
    };
    let receipt = &seal.receipt;
    // This is a label relative to the explicitly chosen project, not a path
    // passed back into execution. The verifier already validated both leaves.
    let label = format!(
        "output/batch-content/{}/{}",
        receipt.run_id, receipt.artifact.filename
    );
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "operation": "inspect_run",
                "verified": true,
                "read_only": true,
                "publication_approved": false,
                "run_id": receipt.run_id,
                "artifact_label": label,
                "artifact": { "bytes": receipt.artifact.bytes, "blake3": receipt.artifact.blake3 },
                "content_gate": receipt.gate,
                "inputs_blake3": receipt.inputs_blake3,
                "receipt_blake3": seal.receipt_blake3,
            }))?
        );
    } else {
        println!("核验通过（只读，非发行许可）");
        println!("{label} · {} 字节", receipt.artifact.bytes);
        println!("EPUB BLAKE3：{}", receipt.artifact.blake3);
        println!("回执 BLAKE3：{}", seal.receipt_blake3);
        println!("输入 BLAKE3：{}", receipt.inputs_blake3);
        let count = |codes: &BTreeMap<String, usize>| {
            codes.values().copied().fold(0usize, usize::saturating_add)
        };
        println!(
            "正文检查记录：{} 错误 / {} 警告 / {} 提示",
            count(&receipt.gate.errors),
            count(&receipt.gate.warnings),
            count(&receipt.gate.infos)
        );
    }
    Ok(true)
}

fn discover_batch(
    args: &Args,
    discovered: &mut BTreeSet<PathBuf>,
    failures: &mut BTreeMap<PathBuf, String>,
    max_jobs: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    for input in &args.inputs {
        if args.content_gate {
            let mut paths = BTreeSet::new();
            let mut errors = BTreeMap::new();
            let attempt = batch_release::check_local_selection(input)
                .map_err(|error| error.to_string())
                .and_then(|input| discover(&input, &mut paths, &mut errors, Some(1024)));
            match attempt {
                Ok(()) => {
                    discovered.extend(paths);
                    failures.extend(errors);
                }
                Err(error) => {
                    failures.insert(input.clone(), error);
                }
            }
            if discovered.len() + failures.len() > max_jobs {
                return Err("内容门每次最多处理 64 个输入或项目；请分批运行".into());
            }
        } else if let Err(message) = discover(input, discovered, failures, None) {
            failures.insert(input.clone(), message);
        }
    }
    Ok(())
}

pub(crate) fn approved_retry_root(input: &Path) -> Result<PathBuf, String> {
    let local = batch_release::check_local_selection(input).map_err(|error| error.to_string())?;
    if !absolute_no_links(&local)?.is_dir() {
        return Err("重试根必须是本地普通目录".into());
    }
    local.canonicalize().map_err(|error| error.to_string())
}

pub(crate) fn valid_project_id(id: &str) -> bool {
    id == "."
        || (!id.is_empty()
            && id.encode_utf16().count() <= 255
            && !id.ends_with(['.', ' '])
            && !id.chars().any(|c| {
                c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '?' | '*' | '"' | '|') || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            && matches!(Path::new(id).components().next(), Some(Component::Normal(name)) if name == OsStr::new(id)))
}

pub(crate) fn select_project_directory(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_project_id(id) {
        return Err("重试项目名不是一个精确的相对标识".into());
    }
    let candidate = if id == "." {
        root.to_path_buf()
    } else {
        root.join(id)
    };
    let checked =
        batch_release::check_local_selection(&candidate).map_err(|error| error.to_string())?;
    if !absolute_no_links(&checked)?.is_dir() {
        return Err("选择的重试项目必须是普通目录".into());
    }
    let directory = checked.canonicalize().map_err(|error| error.to_string())?;
    let correct_id = if id == "." {
        directory == root
    } else {
        directory.parent() == Some(root) && directory.file_name() == Some(OsStr::new(id))
    };
    if !correct_id {
        return Err("重试项目必须与根内实际项目名完全一致（包括大小写）".into());
    }
    Ok(directory)
}

fn select_project(root: &Path, id: &str) -> Result<PathBuf, String> {
    let directory = select_project_directory(root, id)?;
    let input = directory.join(DEFAULT_BOOKFILE);
    if !absolute_no_links(&input)?.is_file() {
        return Err("所选工程没有普通的 Bookfile.toml".into());
    }
    let actual = input.canonicalize().map_err(|error| error.to_string())?;
    if actual.parent() != Some(directory.as_path())
        || !actual
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.eq_ignore_ascii_case(DEFAULT_BOOKFILE))
    {
        return Err("所选工程的 Bookfile.toml 不是其自身的普通配置文件".into());
    }
    Ok(actual)
}

fn project_id_for(root: &Path, bookfile: &Path) -> Option<String> {
    if !bookfile
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case(DEFAULT_BOOKFILE)
    {
        return None;
    }
    let path = bookfile.parent()?.strip_prefix(root).ok()?;
    let mut parts = path.components();
    match (parts.next(), parts.next()) {
        (None, None) => Some(".".to_owned()),
        (Some(Component::Normal(name)), None) => name
            .to_str()
            .filter(|name| valid_project_id(name))
            .map(str::to_owned),
        _ => None,
    }
}

fn failed(input: PathBuf, bookfile: Option<PathBuf>, message: String) -> Job {
    Job {
        input,
        bookfile,
        outcome: Outcome::Failed,
        message: Some(message),
        artifacts: Vec::new(),
        gate: None,
        receipt: None,
        phase: "discovery",
        project_id: None,
        input_review: InputReview::Unavailable,
    }
}

fn discover(
    input: &Path,
    paths: &mut BTreeSet<PathBuf>,
    failures: &mut BTreeMap<PathBuf, String>,
    max_entries: Option<usize>,
) -> Result<(), String> {
    let absolute = std::path::absolute(input).map_err(|e| e.to_string())?;
    let metadata = absolute_no_links(&absolute)?;
    if metadata.is_file() {
        paths.insert(absolute.canonicalize().map_err(|e| e.to_string())?);
        return Ok(());
    }
    if !metadata.is_dir() {
        return Err("输入既不是普通文件也不是目录".into());
    }
    try_bookfile(&absolute, paths, failures);
    for (index, entry) in fs::read_dir(&absolute)
        .map_err(|e| e.to_string())?
        .enumerate()
    {
        if max_entries.is_some_and(|limit| index >= limit) {
            return Err("内容门目录发现超过 1024 个条目，请选更小的工程目录".into());
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                failures.insert(absolute.clone(), error.to_string());
                continue;
            }
        };
        let path = entry.path();
        match fs::symlink_metadata(&path) {
            Ok(meta) if link(&meta) => {
                // Do not probe the target to decide whether it is a directory.
                failures.insert(path, "跳过符号链接或重解析点".into());
            }
            Ok(meta) if meta.is_dir() => try_bookfile(&path, paths, failures),
            Ok(_) => {}
            Err(error) => {
                failures.insert(path, error.to_string());
            }
        }
    }
    Ok(())
}

fn try_bookfile(
    directory: &Path,
    paths: &mut BTreeSet<PathBuf>,
    failures: &mut BTreeMap<PathBuf, String>,
) {
    let path = directory.join(DEFAULT_BOOKFILE);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !link(&meta) && meta.is_file() => match path.canonicalize() {
            Ok(path) => {
                paths.insert(path);
            }
            Err(error) => {
                failures.insert(path, error.to_string());
            }
        },
        Ok(_) => {
            failures.insert(path, "Bookfile 不是普通文件或属于链接".into());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            failures.insert(path, error.to_string());
        }
    }
}

fn preflight(path: &Path) -> Result<(), String> {
    // The selected repo/folder must be trusted and quiescent while building.
    // Preflight does not make the existing renderer a security sandbox.
    let meta = absolute_no_links(path)?;
    if !meta.is_file() {
        return Err("Bookfile 不是普通文件".into());
    }
    let book = Bookfile::load_validated(path).map_err(|e| e.to_string())?;
    if book.chapters.is_empty() {
        return Err("未配置章节来源".into());
    }
    let base = path
        .parent()
        .ok_or_else(|| "Bookfile 缺少工程目录".to_owned())?;
    for source in book
        .chapters
        .iter()
        .map(|chapter| chapter.source.as_str())
        .chain(
            book.assets
                .bibliography
                .as_deref()
                .filter(|p| !p.trim().is_empty()),
        )
    {
        let relative = Path::new(source.trim());
        if relative.as_os_str().is_empty()
            || relative.components().any(|part| match part {
                Component::Normal(name) => name.to_string_lossy().contains(':'),
                Component::CurDir => false,
                _ => true,
            })
        {
            return Err(format!("批量输入要求工程内相对路径：{source}"));
        }
        let path = base.join(relative);
        let meta = absolute_no_links(&path)?;
        if !meta.is_file()
            || !path
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(base)
        {
            return Err(format!("章节或文献不是工程内普通文件：{source}"));
        }
    }
    validate_output(&base.join("output"))?;
    Ok(())
}

pub(crate) fn validate_output(path: &Path) -> Result<(), String> {
    // Explicit batch output scope only; never visit symlink targets. A bound
    // avoids keeping a huge unrelated output tree in memory indefinitely.
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("无法检查输出目录 {}: {error}", path.display())),
        Ok(meta) if !link(&meta) && meta.is_dir() => {}
        Ok(_) => return Err(format!("输出位置不是普通目录：{}", path.display())),
    }
    let mut queue = vec![(path.to_path_buf(), 0)];
    let mut entries = 0usize;
    while let Some((dir, depth)) = queue.pop() {
        if depth >= 32 {
            return Err("输出目录超过安全检查深度".into());
        }
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            entries += 1;
            if entries > 10_000 {
                return Err("输出目录超过安全检查条目上限".into());
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if link(&meta) || (!meta.is_file() && !meta.is_dir()) {
                return Err(format!("输出目录包含链接或特殊条目：{}", path.display()));
            }
            if meta.is_dir() {
                queue.push((path, depth + 1));
            }
        }
    }
    Ok(())
}

pub(crate) fn absolute_no_links(path: &Path) -> Result<Metadata, String> {
    let mut current = PathBuf::new();
    let mut last = None;
    for part in path.components() {
        if part == Component::ParentDir {
            current.pop();
            last = None;
            continue;
        }
        current.push(part.as_os_str());
        // A Windows drive prefix (C:) by itself has no absolute root.
        if matches!(part, Component::Prefix(_) | Component::CurDir) {
            continue;
        }
        let metadata =
            fs::symlink_metadata(&current).map_err(|e| format!("{}: {e}", current.display()))?;
        if link(&metadata) {
            return Err(format!("跳过符号链接或重解析点：{}", current.display()));
        }
        last = Some(metadata);
    }
    match last {
        Some(meta) => Ok(meta),
        None => fs::symlink_metadata(&current).map_err(|e| format!("{}: {e}", current.display())),
    }
}

fn link(metadata: &Metadata) -> bool {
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
