//! Project-local translation memory commands. No vendor endpoints, manuscript
//! writes, or shell output replay. Only explicit import/review/apply-return write its sidecar.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use abf_project::translation::{
    ExchangeHandoff, ExchangePreview, ExchangeReturn, ExchangeSelection, TranslationMemory,
    TranslationStatus, TRANSLATION_MEMORY_FILE,
};
use serde_json::{json, Value};

#[path = "translation_suggest.rs"]
mod suggest;
#[path = "translation_tmx_export.rs"]
mod tmx_export;
#[path = "translation_project.rs"]
mod bilingual;

const LOCK_NAME: &str = ".abf-translation-memory.cli-lock";
const MAX_INPUT: u64 = 4 * 1024 * 1024;
type Error = Box<dyn std::error::Error>;
type Result<T> = std::result::Result<T, Error>;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 已有工程目录，包含 Bookfile.toml。
    project: PathBuf,
    #[command(subcommand)]
    command: Action,
}

#[derive(clap::Subcommand)]
enum Action {
    /// 导入源段落修订和译文草稿；任何冲突都会取消整批修改。
    Import { manifest: PathBuf },
    /// 审阅当前源码版本的确切草稿；用文本文件指定看到的内容。
    Review {
        id: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        revision: u64,
        #[arg(long)]
        expected_text: PathBuf,
    },
    /// 按查询清单列出段落与目标语言的当前状态。
    Status { query: PathBuf },
    /// 从明确选择的本地翻译记忆提取精确匹配，只输出待复核建议。
    Suggest {
        query: PathBuf,
        #[arg(long = "reference", required = true)]
        references: Vec<PathBuf>,
        #[arg(long)]
        out: String,
    },
    /// 仅导出当前已审阅的译文；输出为工程根下的全新 JSON 文件名。
    Export {
        query: PathBuf,
        #[arg(long)]
        out: String,
    },
    /// 将当前已审阅、原文逐段匹配的双语文本导出为本地 TMX，不覆盖。
    ExportTmx { selection: PathBuf, #[arg(long)] out: String },
    /// Create a local EPUB with explicitly selected current reviewed translations.
    ProjectBilingual {
        #[arg(long)] input: PathBuf,
        selection: PathBuf,
        #[arg(long)] out: String,
        /// Apply the declared target locale and an explicit direction to translated spans only.
        #[arg(long, value_parser = ["ltr", "rtl"])] target_direction: Option<String>,
    },
    /// Inspect an AutoBookForge plaintext TMX against the current local project; never apply it.
    InspectTmx { input: PathBuf },
    /// Prepare a new local review-return JSON from a TMX and the original handoff; never apply it.
    PrepareTmxReturn {
        input: PathBuf,
        #[arg(long)]
        handoff: String,
        #[arg(long)]
        out: String,
    },
    /// Create a new trusted handoff; keep the original and share only a copy.
    Handoff {
        selection: PathBuf,
        #[arg(long)]
        handoff_id: String,
        #[arg(long)]
        out: String,
    },
    /// Generate a new read-only exchange preview for human inspection.
    PreviewReturn {
        #[arg(long)]
        handoff: String,
        #[arg(long)]
        returned: PathBuf,
        #[arg(long)]
        out: String,
    },
    /// Apply only the exact checked preview, as drafts (not reviewed).
    ApplyReturn {
        #[arg(long)]
        handoff: String,
        #[arg(long)]
        returned: PathBuf,
        #[arg(long)]
        checked_preview: String,
    },
}

pub(crate) fn run(args: Args) -> Result<()> {
    let initial_scope = if matches!(&args.command, Action::Suggest { .. } | Action::ExportTmx { .. } | Action::InspectTmx { .. } | Action::PrepareTmxReturn { .. }) {
        suggest::local_scope(&args.project)?
    } else {
        args.project
    };
    let project = project_dir(&initial_scope)?;
    match args.command {
        Action::Import { manifest } => {
            let value = read_json(&manifest)?;
            object(&value, &["schema_version", "sources", "drafts"])?;
            version(&value)?;
            let sources = array(&value["sources"])?;
            let drafts = array(&value["drafts"])?;
            if sources.is_empty() && drafts.is_empty() {
                return Err("empty import".into());
            }
            let _lock = WriteLock::new(&project)?;
            let mut memory = load(&project)?;
            let mut ids = BTreeSet::new();
            for source in sources {
                object(source, &["id", "language", "revision", "text"])?;
                let id = field(source, "id", 128)?;
                let language = field(source, "language", 64)?;
                if !ids.insert(id) {
                    return Err(format!("duplicate source paragraph: {id}").into());
                }
                memory
                    .set_source(
                        id,
                        language,
                        revision_from(source)?,
                        field(source, "text", 65536)?,
                    )
                    .map_err(|e| contextual(id, e))?;
            }
            let mut pairs = BTreeSet::new();
            for draft in drafts {
                object(draft, &["id", "target", "revision", "text"])?;
                let id = field(draft, "id", 128)?;
                let target = field(draft, "target", 64)?;
                if !pairs.insert((id, target.to_ascii_lowercase())) {
                    return Err(format!("duplicate draft pair: {id}/{target}").into());
                }
                memory
                    .set_draft(
                        id,
                        target,
                        revision_from(draft)?,
                        field(draft, "text", 65536)?,
                    )
                    .map_err(|e| contextual(id, e))?;
            }
            memory.save(&project)?;
            println!(
                "{}",
                json!({"sources": sources.len(), "drafts": drafts.len()})
            );
        }
        Action::Review {
            id,
            target,
            revision,
            expected_text,
        } => {
            let expected = String::from_utf8(read_bounded(&expected_text, 65536)?)?;
            let _lock = WriteLock::new(&project)?;
            let mut memory = load(&project)?;
            memory
                .review(&id, &target, revision, &expected)
                .map_err(|e| contextual(&id, e))?;
            memory.save(&project)?;
            println!(
                "{}",
                json!({"id": id, "target": target, "revision": revision, "status": "reviewed"})
            );
        }
        Action::ExportTmx { selection, out } => tmx_export::run(&project, &selection, &out)?,
        Action::InspectTmx { input } => tmx_export::inspect(&project, &input)?,
        Action::PrepareTmxReturn { input, handoff, out } => tmx_export::prepare_return(&project, &input, &handoff, &out)?,
        Action::Suggest { query, references, out } => suggest::run(&project, &query, &references, &out)?,
        Action::ProjectBilingual { input, selection, out, target_direction } => bilingual::run(&project, &input, &selection, &out, target_direction.as_deref())?,
        Action::Status { query } => {
            let query = read_json(&query)?;
            let memory = load(&project)?;
            let rows = query_rows(&memory, &query, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"schema_version": 1, "translations": rows}))?
            );
        }
        Action::Export { query, out } => {
            let path = output_name(&project, &out)?;
            let query = read_json(&query)?;
            let memory = load(&project)?;
            let rows = query_rows(&memory, &query, true)?;
            let bytes =
                serde_json::to_vec_pretty(&json!({"schema_version": 1, "translations": rows}))?;
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)?
                .write_all(&bytes)?;
            println!("{}", json!({"output": path, "translations": rows.len()}));
        }
        Action::Handoff {
            selection,
            handoff_id,
            out,
        } => {
            let output = output_name(&project, &out)?;
            let selection: Vec<ExchangeSelection> =
                serde_json::from_slice(&read_exchange_file(&exchange_input(&selection)?)?)?;
            let handoff = load(&project)?.create_exchange_handoff(&handoff_id, selection)?;
            write_exchange_file(&output, &serde_json::to_vec_pretty(&handoff)?)?;
            println!("{}", json!({"output": output, "handoff_id": handoff_id}));
        }
        Action::PreviewReturn {
            handoff,
            returned,
            out,
        } => {
            let output = output_name(&project, &out)?;
            let (handoff, returned) = read_exchange_pair(&project, &handoff, &returned, None)?;
            let preview = load(&project)?.preview_exchange_return(&handoff, &returned)?;
            write_exchange_file(&output, &checked_preview_bytes(&project, &preview)?)?;
            println!("{}", json!({"preview": output, "applied": false}));
        }
        Action::ApplyReturn {
            handoff,
            returned,
            checked_preview,
        } => {
            let _lock = WriteLock::new(&project)?;
            let checked = exchange_input(&output_name(&project, &checked_preview)?)?;
            let (handoff, returned) =
                read_exchange_pair(&project, &handoff, &returned, Some(&checked))?;
            let accepted = read_exchange_file(&checked)?;
            let mut memory = load(&project)?;
            let preview = memory.preview_exchange_return(&handoff, &returned)?;
            if accepted != checked_preview_bytes(&project, &preview)? {
                return Err("checked preview does not exactly match the current return; regenerate and inspect the preview".into());
            }
            let count = memory.apply_exchange_return(&handoff, &returned, &preview)?;
            if count != 0 {
                memory.save(&project)?;
            }
            println!(
                "{}",
                json!({"drafts_written": count, "reviewed_written": 0})
            );
        }
    }
    Ok(())
}

// Exchange inputs and outputs are bounded separately from the old import schema.
const MAX_EXCHANGE: u64 = 16 * 1024 * 1024;

fn exchange_input(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&absolute)?.is_file() {
        return Err("exchange input must be a regular file with no linked path components".into());
    }
    Ok(absolute.canonicalize()?)
}

fn read_exchange_file(path: &Path) -> Result<Vec<u8>> {
    read_bounded(path, MAX_EXCHANGE)
}

fn read_exchange_pair(
    project: &Path,
    original: &str,
    returned: &Path,
    accepted: Option<&Path>,
) -> Result<(ExchangeHandoff, ExchangeReturn)> {
    let original = exchange_input(&output_name(project, original)?)?;
    let returned = exchange_input(returned)?;
    if original == returned || accepted.is_some_and(|path| path == original || path == returned) {
        return Err("trusted original, return and checked preview must be separate files".into());
    }
    Ok((
        serde_json::from_slice(&read_exchange_file(&original)?)?,
        serde_json::from_slice(&read_exchange_file(&returned)?)?,
    ))
}

fn checked_preview_bytes(project: &Path, preview: &ExchangePreview) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(&json!({
        "schema_version": 1,
        "project": project,
        "reconciliation": preview,
    }))?)
}

fn write_exchange_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 > MAX_EXCHANGE {
        return Err("exchange output exceeds size limit; use a smaller selection".into());
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Publish only after the entire local artifact is flushed; a hard link
    // in the same directory cannot replace an existing file.
    let stage = path.with_file_name(format!(
        ".abf-exchange-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::hard_link(&stage, path));
    let _ = fs::remove_file(&stage);
    Ok(result?)
}

fn project_dir(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&absolute)?.is_dir() {
        return Err("invalid project directory".into());
    }
    let path = absolute.canonicalize()?;
    if !crate::batch::absolute_no_links(&path.join("Bookfile.toml"))?.is_file() {
        return Err("project must contain a regular Bookfile.toml".into());
    }
    Ok(path)
}

fn load(dir: &Path) -> Result<TranslationMemory> {
    let path = dir.join(TRANSLATION_MEMORY_FILE);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) if crate::batch::absolute_no_links(&path)?.is_file() => {}
        Ok(_) => return Err("translation memory sidecar is not a regular file".into()),
    }
    Ok(TranslationMemory::load(dir)?)
}

struct WriteLock {
    path: PathBuf,
    handle: Option<File>,
}

impl WriteLock {
    fn new(dir: &Path) -> Result<Self> {
        let path = dir.join(LOCK_NAME);
        let handle = OpenOptions::new().create_new(true).write(true).open(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(error.kind(), "translation memory is locked; verify no writer is running before clearing a stale CLI lock")
            } else { error }
        })?;
        Ok(Self {
            path,
            handle: Some(handle),
        })
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        drop(self.handle.take());
        let _ = fs::remove_file(&self.path);
    }
}

fn output_name(project: &Path, out: &str) -> Result<PathBuf> {
    output_name_with_extension(project, out, "json")
}

fn output_name_with_extension(project: &Path, out: &str, extension: &str) -> Result<PathBuf> {
    let ext = Path::new(out).extension().and_then(|s| s.to_str());
    let filename = Path::new(out).components().collect::<Vec<_>>();
    let legal = !out.is_empty()
        && out.len() <= 128
        && out.as_bytes()[0].is_ascii_alphanumeric()
        && out
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    let stem = out
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
        });
    if !legal
        || reserved
        || ext != Some(extension)
        || !matches!(filename.as_slice(), [Component::Normal(_)])
    {
        return Err(
            format!("--out must be a new project-local {extension} filename (e.g. reviewed-en.{extension})").into(),
        );
    }
    Ok(project.join(out))
}

fn query_rows(
    memory: &TranslationMemory,
    value: &Value,
    reviewed_only: bool,
) -> Result<Vec<Value>> {
    object(value, &["schema_version", "pairs"])?;
    version(value)?;
    let pairs = array(&value["pairs"])?;
    if pairs.is_empty() {
        return Err("empty query".into());
    }
    let mut distinct = BTreeSet::new();
    let mut rows = Vec::new();
    for pair in pairs {
        object(pair, &["id", "target"])?;
        let id = field(pair, "id", 128)?;
        let target = field(pair, "target", 64)?;
        if !valid_language(target) {
            return Err(format!("invalid language: {target}").into());
        }
        if !distinct.insert((id, target.to_ascii_lowercase())) {
            return Err(format!("duplicate query pair: {id}/{target}").into());
        }
        if reviewed_only && memory.reviewed_for_export(id, target).is_none() {
            return Err(
                format!("translation is missing, stale, or not reviewed: {id}/{target}").into(),
            );
        }
        let result = memory.get(id, target);
        let status = result
            .as_ref()
            .map(|view| match view.status {
                TranslationStatus::Draft => "draft",
                TranslationStatus::Reviewed => "reviewed",
                TranslationStatus::Stale => "stale",
            })
            .unwrap_or("missing");
        rows.push(json!({
            "id": id, "target": target, "status": status,
            "revision": result.as_ref().map(|view| view.source_revision),
            "text": result.map(|view| view.text),
        }));
    }
    Ok(rows)
}

fn valid_language(tag: &str) -> bool {
    let mut parts = tag.split('-');
    parts.next().is_some_and(|base| {
        (2..=8).contains(&base.len()) && base.bytes().all(|b| b.is_ascii_alphabetic())
    }) && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err("input exceeds size limit".into());
    }
    Ok(bytes)
}

fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&read_bounded(path, MAX_INPUT)?)?)
}

fn version(value: &Value) -> Result<()> {
    if value["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version = 1".into());
    }
    Ok(())
}

fn object(value: &Value, names: &[&str]) -> Result<()> {
    let fields = value.as_object().ok_or("expected a JSON object")?;
    if fields.len() != names.len() || names.iter().any(|name| !fields.contains_key(*name)) {
        return Err(format!("expected exact object fields: {}", names.join(", ")).into());
    }
    Ok(())
}

fn array(value: &Value) -> Result<&[Value]> {
    let fields = value.as_array().ok_or("expected a JSON array")?;
    if fields.len() > 2048 {
        return Err("too many entries".into());
    }
    Ok(fields)
}

fn field<'a>(value: &'a Value, name: &str, max: usize) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|text| !text.trim().is_empty() && text.len() <= max)
        .ok_or_else(|| format!("invalid or oversized {name}").into())
}

fn revision_from(object: &Value) -> Result<u64> {
    object["revision"]
        .as_u64()
        .filter(|revision| *revision > 0)
        .ok_or("expected a positive source revision".into())
}

fn contextual(id: &str, error: impl std::fmt::Display) -> Error {
    format!("{id}: {error}").into()
}
