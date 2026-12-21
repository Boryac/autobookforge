//! Local publisher approval log, not an identity provider or publishing API.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use abf_project::publisher::MAX_HANDOFF_BYTES;
use abf_project::{
    EditionHandoff, PUBLISHER_WORKFLOW_FILE, PublisherWorkflow, PublishingAction, PublishingRole,
};
use serde_json::{Value, json};

const LOCK: &str = ".abf-publisher-workflow.cli-lock";
const MAX_ROSTER: u64 = 64 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 工程目录，必须已有 Bookfile.toml。
    project: PathBuf,
    #[arg(long)]
    project_id: String,
    /// 已由调用方验证的本地人员表。命令不会验证实际身份。
    #[arg(long)]
    roster: PathBuf,
    #[command(subcommand)]
    command: Action,
}

#[derive(clap::Subcommand)]
enum Action {
    /// 显式初始化本地审批记录，不覆盖旧记录。
    Init,
    /// 仅读审计；使用可信人员表复算每个动作。
    Audit,
    /// List the given local roster role's available actions without changing the workflow.
    Next {
        #[arg(long)]
        actor: String,
    },
    /// Inspect exact local review-package bytes; emits a receipt to stdout only.
    Handoff {
        #[arg(long)]
        edition_id: String,
        /// Ordinary HTML, EPUB, or ZIP file relative to the selected project.
        #[arg(long)]
        package: PathBuf,
    },
    /// 只记录状态变化，不会真正归档、上传或通知。
    Act {
        #[arg(value_enum)]
        action: Operation,
        #[arg(long)]
        actor: String,
        #[arg(long)]
        expected_revision: usize,
        #[arg(long, default_value = "")]
        note: String,
        /// Explicit edition ID shared with the retained handoff receipt.
        #[arg(long, requires_all = ["package", "handoff_blake3"])]
        edition_id: Option<String>,
        #[arg(long, requires_all = ["edition_id", "handoff_blake3"])]
        package: Option<PathBuf>,
        /// Exact BLAKE3 from the already reviewed handoff receipt.
        #[arg(long, requires_all = ["edition_id", "package"])]
        handoff_blake3: Option<String>,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Operation {
    SubmitDraft,
    ApproveEditorial,
    ApproveProofreading,
    SubmitDesign,
    ApproveArchive,
    ApproveDistribution,
    RequestRevision,
}

impl From<Operation> for PublishingAction {
    fn from(action: Operation) -> Self {
        match action {
            Operation::SubmitDraft => Self::SubmitDraft,
            Operation::ApproveEditorial => Self::ApproveEditorial,
            Operation::ApproveProofreading => Self::ApproveProofreading,
            Operation::SubmitDesign => Self::SubmitDesign,
            Operation::ApproveArchive => Self::ApproveArchive,
            Operation::ApproveDistribution => Self::ApproveDistribution,
            Operation::RequestRevision => Self::RequestRevision,
        }
    }
}

pub(crate) fn run(args: Args) -> Result<()> {
    if !identifier(&args.project_id) {
        return Err("invalid project ID".into());
    }
    let project = std::path::absolute(&args.project)?;
    if !crate::batch::absolute_no_links(&project)?.is_dir() {
        return Err("invalid project directory".into());
    }
    let project = project.canonicalize()?;
    if !crate::batch::absolute_no_links(&project.join("Bookfile.toml"))?.is_file() {
        return Err("missing ordinary project Bookfile".into());
    }
    let roster = load_roster(&args.roster, &args.project_id)?;
    let workflow_path = project.join(PUBLISHER_WORKFLOW_FILE);
    let result = match args.command {
        Action::Init => {
            let _writer = Writer::new(&project)?;
            match fs::symlink_metadata(&workflow_path) {
                Ok(_) => {
                    return Err("workflow is already present; init will not overwrite it".into());
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let workflow = PublisherWorkflow::new(args.project_id.clone(), roster)?;
            workflow.save(&project)?;
            report(&args.project_id, &workflow)
        }
        Action::Audit => {
            ensure_metadata(&workflow_path)?;
            let workflow = PublisherWorkflow::load(&project, args.project_id.clone(), roster)?;
            report(&args.project_id, &workflow)
        }
        Action::Next { actor } => {
            if !identifier(&actor) {
                return Err("invalid actor ID".into());
            }
            ensure_metadata(&workflow_path)?;
            let workflow = PublisherWorkflow::load(&project, args.project_id.clone(), roster)?;
            let mut view = serde_json::to_value(workflow.next_for_actor(&actor)?)?;
            view["schema_version"] = json!(1);
            view["project_id"] = json!(args.project_id);
            view["actor_id"] = json!(actor);
            view["record_only"] = json!(true);
            view
        }
        Action::Handoff {
            edition_id,
            package,
        } => {
            let (handoff, bytes) = read_handoff(&project, &edition_id, &package)?;
            json!({
                "schema_version": 1,
                "project_id": args.project_id,
                "edition_id": handoff.edition_id(),
                "blake3": handoff.digest(),
                "bytes": bytes,
                "record_only": true,
                "publication_approved": false,
            })
        }
        Action::Act {
            action,
            actor,
            expected_revision,
            note,
            edition_id,
            package,
            handoff_blake3,
        } => {
            if !identifier(&actor) || note.len() > 4_000 {
                return Err("invalid actor ID or oversized note".into());
            }
            let _writer = Writer::new(&project)?;
            ensure_metadata(&workflow_path)?;
            let mut workflow = PublisherWorkflow::load(&project, args.project_id.clone(), roster)?;
            match (edition_id, package, handoff_blake3) {
                (None, None, None) => {
                    workflow.apply(expected_revision, &actor, action.into(), &note)?;
                }
                (Some(edition_id), Some(package), Some(expected)) => {
                    if expected.len() != 64
                        || !expected
                            .bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                    {
                        return Err(
                            "expected retained handoff BLAKE3 must be 64 lowercase hex characters"
                                .into(),
                        );
                    }
                    let (handoff, _) = read_handoff(&project, &edition_id, &package)?;
                    if handoff.digest() != expected {
                        return Err(
                            "local package does not match the retained handoff digest".into()
                        );
                    }
                    workflow.apply_to_handoff(
                        expected_revision,
                        &actor,
                        action.into(),
                        &note,
                        &handoff,
                    )?;
                }
                _ => {
                    return Err(
                        "bound actions require edition ID, package, and retained digest".into(),
                    );
                }
            }
            workflow.save(&project)?;
            report(&args.project_id, &workflow)
        }
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

// Trusted local checkout, not an isolation boundary against concurrent
// privileged filesystem changes. Never follows an explicit link or accepts a
// path supplied by a receipt; the operator names an ordinary project file.
fn read_handoff(project: &Path, edition: &str, relative: &Path) -> Result<(EditionHandoff, usize)> {
    #[cfg(windows)]
    if !matches!(project.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("handoff requires a local disk project".into());
    }
    if relative.as_os_str().is_empty()
        || !relative.components().all(|part| {
            let Component::Normal(part) = part else {
                return false;
            };
            part.to_str().is_some_and(|name| {
                !name.ends_with(['.', ' '])
                    && !name.chars().any(|ch| {
                        ch.is_control()
                            || matches!(ch, ':' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    })
            })
        })
        || !relative
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["html", "epub", "zip"]
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
    {
        return Err("choose an ordinary project-relative HTML, EPUB, or ZIP package".into());
    }
    let candidate = project.join(relative);
    if !crate::batch::absolute_no_links(&candidate)?.is_file() {
        return Err("handoff package is not an ordinary file".into());
    }
    let canonical = candidate.canonicalize()?;
    if !canonical.starts_with(project) || !crate::batch::absolute_no_links(&canonical)?.is_file() {
        return Err("handoff package escapes the selected project".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep one read-only handle; prevent normal write/rename while reading.
        options.share_mode(1);
    }
    let file = options.open(canonical)?;
    let meta = file.metadata()?;
    if !meta.is_file() || !(1..=MAX_HANDOFF_BYTES as u64).contains(&meta.len()) {
        return Err("handoff package must be nonempty and at most 64 MiB".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_HANDOFF_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != meta.len() {
        return Err("handoff package length changed while reading".into());
    }
    let handoff = EditionHandoff::for_bytes(edition, &bytes)?;
    Ok((handoff, bytes.len()))
}

fn report(project_id: &str, workflow: &PublisherWorkflow) -> Value {
    json!({
        "schema_version": 1,
        "project_id": project_id,
        "revision": workflow.revision(),
        "stage": workflow.stage(),
        "events": workflow.history(),
        "record_only": true,
    })
}

fn load_roster(path: &Path, project_id: &str) -> Result<BTreeMap<String, PublishingRole>> {
    let path = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&path)?.is_file() {
        return Err("roster is not a regular file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_ROSTER + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_ROSTER {
        return Err("roster exceeds 64 KiB".into());
    }
    let value: Value = serde_json::from_slice(&bytes)?;
    let keys = value.as_object().ok_or("roster must be an object")?;
    if keys.len() != 3
        || value["schema_version"].as_u64() != Some(1)
        || value["project_id"].as_str() != Some(project_id)
        || !keys.contains_key("actors")
    {
        return Err("roster must use schema_version 1 and the selected project_id".into());
    }
    let roster: BTreeMap<String, PublishingRole> = serde_json::from_value(value["actors"].clone())?;
    if roster.is_empty() || roster.len() > 512 || roster.keys().any(|actor| !identifier(actor)) {
        return Err("invalid roster actor IDs or size".into());
    }
    Ok(roster)
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn ensure_metadata(path: &Path) -> Result<()> {
    if !crate::batch::absolute_no_links(path)?.is_file() {
        return Err("workflow metadata is not a regular file".into());
    }
    Ok(())
}

struct Writer {
    path: PathBuf,
    handle: Option<File>,
}

impl Writer {
    fn new(dir: &Path) -> io::Result<Self> {
        let path = dir.join(LOCK);
        let handle = OpenOptions::new().create_new(true).write(true).open(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(error.kind(), "publisher workflow is locked; verify no writer is running before removing a stale CLI lock")
            } else { error }
        })?;
        Ok(Self {
            path,
            handle: Some(handle),
        })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.handle.take());
        let _ = fs::remove_file(&self.path);
    }
}
