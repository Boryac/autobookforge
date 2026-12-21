//! Read-only edition inspection and explicit local snapshot registration.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use abf_project::bookfile_diff::MANIFEST_COMPARE_MAX_BYTES;
use abf_project::distribution::IDENTIFIER_SNAPSHOT_LIMIT;
use abf_project::history::{HISTORY_FILE, SNAPSHOT_DIR, find_entry, load_history};
use abf_project::{EDITIONS_FILE, Edition, EditionKind, EditionLineage};
use serde_json::json;

const LOCK: &str = ".abf-editions.cli-lock";

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 已有构建输出目录（本地导出历史与快照所在目录）。
    directory: PathBuf,
    #[command(subcommand)]
    command: Option<Action>,
}

#[derive(clap::Subcommand)]
enum Action {
    /// 查看版本元数据、子版本及父/子快照引用；不执行回滚。
    Inspect { id: String },
    /// Trace an edition to its root, or compare two declared branches.
    Trace {
        id: String,
        #[arg(long)]
        relative_to: Option<String>,
    },
    /// Compare the registered parent's and child's exact retained Bookfile bytes.
    Compare {
        child: String,
        #[arg(long)]
        parent_manifest: PathBuf,
        #[arg(long)]
        child_manifest: PathBuf,
    },
    /// 为已有且已登记的本地快照添加版本记录，不改动实际产物。
    Add {
        id: String,
        #[arg(long)]
        title: String,
        #[arg(long, value_enum)]
        kind: Kind,
        #[arg(long)]
        snapshot: String,
        #[arg(long)]
        parent: Option<String>,
        /// 添加前的当前版本数量；首次添加使用 0。
        #[arg(long)]
        expected_count: usize,
        #[arg(long = "change")]
        changes: Vec<String>,
        /// Bind selected Bookfile bytes, without reading their referenced files.
        #[arg(long)]
        manifest: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Kind {
    First,
    NewEdition,
    Revised,
    Expanded,
}

pub(crate) fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let exact = matches!(
        &args.command,
        Some(
            Action::Trace { .. }
                | Action::Compare { .. }
                | Action::Add {
                    manifest: Some(_),
                    ..
                }
        )
    );
    let absolute = if exact {
        ordinary_local_path(&args.directory)?
    } else {
        std::path::absolute(&args.directory)?
    };
    if !crate::batch::absolute_no_links(&absolute)?.is_dir() {
        return Err("invalid export directory".into());
    }
    let directory = absolute.canonicalize()?;
    let json = match args.command {
        None => {
            let lineage = load(&directory)?;
            json!({"schema_version":1,"count":lineage.editions().count(),"editions":lineage.editions().collect::<Vec<_>>()})
        }
        Some(Action::Inspect { id }) => {
            let lineage = load(&directory)?;
            let edition = lineage.get(&id).ok_or("unknown edition")?;
            let comparison = lineage.comparison(&id).map(
                |(parent, current)| json!({"parent_snapshot":parent,"current_snapshot":current}),
            );
            json!({
                "schema_version":1,"edition":edition,"comparison":comparison,
                "children":lineage.children(&id).map(|child| child.id.as_str()).collect::<Vec<_>>(),
            })
        }
        Some(Action::Trace { id, relative_to }) => {
            let lineage = load_exact(&directory)?;
            serde_json::to_value(lineage.trace(&id, relative_to.as_deref())?)?
        }
        Some(Action::Compare {
            child,
            parent_manifest,
            child_manifest,
        }) => {
            let lineage = load_exact(&directory)?;
            let (parent, current) = lineage.manifest_pair(&child)?;
            let before = read_local(&parent_manifest, MANIFEST_COMPARE_MAX_BYTES)?;
            let after = read_local(&child_manifest, MANIFEST_COMPARE_MAX_BYTES)?;
            let diff = lineage.compare_manifests(&child, &before, &after)?;
            json!({
                "schema_version": 1,
                "read_only": true,
                "verified_artifact_provenance": false,
                "before": {"id": parent.id, "snapshot": parent.snapshot},
                "after": {"id": current.id, "snapshot": current.snapshot},
                "diff": diff,
            })
        }
        Some(Action::Add {
            id,
            title,
            kind,
            snapshot,
            parent,
            expected_count,
            changes,
            manifest,
        }) => {
            let _writer = Writer::new(&directory)?;
            let mut lineage = if exact {
                load_exact(&directory)?
            } else {
                load(&directory)?
            };
            if lineage.editions().count() != expected_count {
                return Err("stale edition count; list current editions before retrying".into());
            }
            ensure_registered(&directory, &snapshot, exact)?;
            let kind = match kind {
                Kind::First => EditionKind::First,
                Kind::NewEdition => EditionKind::NewEdition,
                Kind::Revised => EditionKind::Revised,
                Kind::Expanded => EditionKind::Expanded,
            };
            let manifest_blake3 = manifest
                .as_deref()
                .map(|path| {
                    read_local(path, MANIFEST_COMPARE_MAX_BYTES)
                        .and_then(|bytes| Ok(EditionLineage::manifest_fingerprint(&bytes)?))
                })
                .transpose()?;
            let edition = Edition {
                id,
                title,
                kind,
                parent,
                snapshot,
                changes,
                manifest_blake3,
            };
            lineage.record(&directory, edition.clone())?;
            if exact && serde_json::to_vec_pretty(&lineage)?.len() > IDENTIFIER_SNAPSHOT_LIMIT {
                return Err("bound edition lineage would exceed its local comparison limit".into());
            }
            lineage.save(&directory)?;
            json!({"schema_version":1,"count":lineage.editions().count(),"edition":edition})
        }
    };
    println!("{}", serde_json::to_string_pretty(&json)?);
    Ok(())
}

fn ordinary_local_path(path: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    #[cfg(windows)]
    return Ok(abf_pipeline::batch_release::check_local_selection(path)?);
    #[cfg(not(windows))]
    return Ok(std::path::absolute(path)?);
}

fn read_local(path: &Path, limit: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = ordinary_local_path(path)?;
    let ordinary = || "selected local manifest or lineage is not an ordinary readable file";
    if !crate::batch::absolute_no_links(&path)
        .map_err(|_| ordinary())?
        .is_file()
    {
        return Err(ordinary().into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x0020_0000);
    }
    let file = options.open(path).map_err(|_| ordinary())?;
    let meta = file.metadata().map_err(|_| ordinary())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(ordinary().into());
        }
    }
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err("selected local manifest or lineage exceeds bounds".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ordinary())?;
    if bytes.len() > limit || bytes.len() as u64 != meta.len() {
        return Err("selected local manifest or lineage changed or exceeds bounds".into());
    }
    Ok(bytes)
}

fn load_exact(directory: &Path) -> Result<EditionLineage, Box<dyn std::error::Error>> {
    let path = directory.join(EDITIONS_FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(EditionLineage::default()),
        Err(_) => Err("lineage metadata could not be opened".into()),
        Ok(_) => Ok(EditionLineage::from_identifier_snapshot(&read_local(
            &path,
            IDENTIFIER_SNAPSHOT_LIMIT,
        )?)?),
    }
}

fn load(directory: &Path) -> Result<EditionLineage, Box<dyn std::error::Error>> {
    let metadata = directory.join(EDITIONS_FILE);
    match fs::symlink_metadata(&metadata) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) if crate::batch::absolute_no_links(&metadata)?.is_file() => {}
        Ok(_) => return Err("edition metadata is not a regular file".into()),
    }
    Ok(EditionLineage::load(directory)?)
}

fn ensure_registered(
    directory: &Path,
    snapshot: &str,
    bounded: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let key = snapshot.as_bytes();
    if key.is_empty()
        || key.len() > 128
        || !key[0].is_ascii_alphanumeric()
        || !key[key.len() - 1].is_ascii_alphanumeric()
        || !key
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("invalid snapshot identifier".into());
    }
    let history = directory.join(HISTORY_FILE);
    if !crate::batch::absolute_no_links(&history)?.is_file() {
        return Err("export history is not a regular file".into());
    }
    let registered = if bounded {
        let bytes = read_local(&history, 2 * 1024 * 1024)?;
        serde_json::from_slice(&bytes).map_err(|_| "selected edition history is not valid")?
    } else {
        load_history(directory)
    };
    if find_entry(&registered, snapshot).is_none() {
        return Err("snapshot is not registered in this export directory".into());
    }
    let archive = directory.join(SNAPSHOT_DIR).join(snapshot);
    if !crate::batch::absolute_no_links(&archive)?.is_dir() {
        return Err("registered snapshot is not a regular local directory".into());
    }
    Ok(())
}

struct Writer {
    path: PathBuf,
    handle: Option<File>,
}

impl Writer {
    fn new(directory: &Path) -> io::Result<Self> {
        let path = directory.join(LOCK);
        let handle = OpenOptions::new().create_new(true).write(true).open(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(error.kind(), "edition catalog is locked; verify no writer is running before clearing a stale CLI lock")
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
