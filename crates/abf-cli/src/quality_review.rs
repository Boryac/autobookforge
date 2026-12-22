//! Quality evidence evaluation only. No badge, approval, certification, or
//! independent validation of the supplied evidence is implied.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use abf_preflight::{evaluate_quality_review, QualityReviewInput};
use serde_json::Value;

const MAX_INPUT: u64 = 4 * 1024 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 本地 JSON：schema_version 为 1，evidence 为质量证据对象。
    evidence: PathBuf,
    /// 可选的新 JSON 报告路径；已有文件不会覆盖。
    #[arg(long)]
    out: Option<PathBuf>,
}

pub(crate) fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::absolute(&args.evidence)?;
    if !crate::batch::absolute_no_links(&path)?.is_file() {
        return Err("quality evidence must be a regular local JSON file".into());
    }
    let mut bytes = Vec::new();
    File::open(&path)?
        .take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err("quality evidence exceeds 4 MiB".into());
    }
    let value: Value = serde_json::from_slice(&bytes)?;
    let envelope = value
        .as_object()
        .ok_or("quality evidence must be a JSON object")?;
    if envelope.len() != 2
        || value["schema_version"].as_u64() != Some(1)
        || !envelope.contains_key("evidence")
    {
        return Err("expected schema_version 1 and evidence fields only".into());
    }
    let input: QualityReviewInput = serde_json::from_value(value["evidence"].clone())?;
    let dossier = evaluate_quality_review(&input)?;
    let json = serde_json::to_string_pretty(&dossier)?;
    if let Some(out) = args.out {
        let destination = check_output(&out)?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(destination)?;
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
    }
    println!("{json}");
    Ok(())
}

fn check_output(path: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let absolute = std::path::absolute(path)?;
    let name = absolute
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("missing JSON report filename")?;
    if name.is_empty()
        || name.len() > 128
        || name.trim() != name
        || name
            .chars()
            .any(|c| c.is_control() || "\\:<>?*|\"".contains(c))
        || !Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("report must use a new .json filename".into());
    }
    let parent = absolute.parent().ok_or("missing output parent")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("report parent must be an existing ordinary directory".into());
    }
    Ok(parent.canonicalize()?.join(name))
}
