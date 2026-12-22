//! Offline listing and price records. This never contacts a channel, assigns
//! an ISBN, treats local status as remote verification, or handles payments.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use abf_project::{
    ChannelOffer, DistributionCatalog, EditionProduct, SalesChannel, DISTRIBUTION_CATALOG_FILE,
};
use serde_json::{json, Value};

#[path = "distribution_identifiers.rs"]
mod identifiers;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LOCK: &str = ".abf-distribution.cli-lock";
const MAX_JSON: u64 = 1024 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 已有本地工程目录（含 Bookfile.toml）。
    project: PathBuf,
    #[command(subcommand)]
    command: Action,
}

#[derive(clap::Subcommand)]
enum Action {
    /// 列出本地商品和渠道状态；不会查询平台。
    List,
    /// 核对本地 SKU、ISBN 和可选版次记录，不分配书号或查询平台。
    Identifiers {
        sku: String,
        #[arg(long)]
        candidate: Option<String>,
        #[arg(long)]
        lineage: Option<PathBuf>,
        /// Inspect the explicit ISBN URN inside one exact local EPUB against this SKU.
        #[arg(long)]
        epub: Option<PathBuf>,
    },
    /// 查看某 UTC Unix 秒的本地可见价格。
    Price {
        sku: String,
        #[arg(long)]
        channel: String,
        #[arg(long)]
        at: u64,
    },
    /// 从单个显式 JSON 文件登记版次商品，不替换同 SKU。
    AddProduct { product: PathBuf },
    /// 用显式 JSON 更新渠道记录；需要校验当前记录或确认原记录不存在。
    SetOffer {
        sku: String,
        #[arg(long)]
        channel: String,
        offer: PathBuf,
        #[arg(
            long,
            conflicts_with = "expect_current",
            required_unless_present = "expect_current"
        )]
        expect_absent: bool,
        #[arg(long)]
        expect_current: Option<PathBuf>,
    },
}

pub(crate) fn run(args: Args) -> Result<()> {
    let absolute = if matches!(&args.command, Action::Identifiers { .. }) {
        identifiers::local_path(&args.project)?
    } else {
        std::path::absolute(&args.project)?
    };
    if !crate::batch::absolute_no_links(&absolute)?.is_dir() {
        return Err("invalid project directory".into());
    }
    let project = absolute.canonicalize()?;
    if !crate::batch::absolute_no_links(&project.join("Bookfile.toml"))?.is_file() {
        return Err("missing ordinary project Bookfile".into());
    }
    let result = match args.command {
        Action::Identifiers { sku, candidate, lineage, epub } =>
            identifiers::report(&project, &sku, candidate.as_deref(), lineage.as_deref(), epub.as_deref())?,
        Action::List => {
            let catalog = load(&project)?;
            json!({"products":catalog.products().collect::<Vec<_>>()})
        }
        Action::Price { sku, channel, at } => {
            let channel = parse_channel(&channel)?;
            let catalog = load(&project)?;
            if catalog.product(&sku).is_none() {
                return Err("unknown SKU".into());
            }
            json!({
                "sku":sku, "channel":channel, "utc_seconds":at,
                "offer":catalog.offer(&sku, channel),
                "visible_price":catalog.visible_price(&sku, channel, at),
            })
        }
        Action::AddProduct { product } => {
            let product: EditionProduct = serde_json::from_value(read_json(&product)?)?;
            let sku = product.sku.clone();
            let _lock = Writer::new(&project)?;
            let mut catalog = load(&project)?;
            catalog.add_product(product)?;
            catalog.save(&project)?;
            json!({"product":catalog.product(&sku)})
        }
        Action::SetOffer {
            sku,
            channel,
            offer,
            expect_absent,
            expect_current,
        } => {
            let channel = parse_channel(&channel)?;
            let after: ChannelOffer = serde_json::from_value(read_json(&offer)?)?;
            let expected = match (expect_absent, expect_current) {
                (true, None) => None,
                (false, Some(file)) => {
                    Some(serde_json::from_value::<ChannelOffer>(read_json(&file)?)?)
                }
                _ => return Err("specify --expect-absent or --expect-current".into()),
            };
            let _lock = Writer::new(&project)?;
            let mut catalog = load(&project)?;
            if catalog.product(&sku).is_none() {
                return Err("unknown SKU".into());
            }
            if catalog.offer(&sku, channel) != expected.as_ref() {
                return Err("stale offer; read current state before editing".into());
            }
            catalog.set_offer(&sku, channel, after)?;
            catalog.save(&project)?;
            json!({"sku":sku,"channel":channel,"offer":catalog.offer(&sku, channel)})
        }
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema_version":1, "portal_status":"not_connected", "local_catalog":result
        }))?
    );
    Ok(())
}

fn parse_channel(input: &str) -> Result<SalesChannel> {
    serde_json::from_value(Value::String(input.to_owned()))
        .map_err(|error| format!("unknown channel: {error}").into())
}

fn read_json(path: &Path) -> Result<Value> {
    let absolute = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&absolute)?.is_file() {
        return Err("input is not a regular JSON file".into());
    }
    let mut bytes = Vec::new();
    File::open(absolute)?
        .take(MAX_JSON + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON {
        return Err("input JSON exceeds 1 MiB".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn load(project: &Path) -> Result<DistributionCatalog> {
    let path = project.join(DISTRIBUTION_CATALOG_FILE);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) if crate::batch::absolute_no_links(&path)?.is_file() => {}
        Ok(_) => return Err("catalog is not a regular file".into()),
    }
    Ok(DistributionCatalog::load(project)?)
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
                io::Error::new(error.kind(), "distribution catalog is locked; verify no writer is active before removing a stale CLI lock")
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
