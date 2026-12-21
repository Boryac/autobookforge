//! Read-only feedback verification for an exact historical local review package.
use std::path::{Path, PathBuf};

use abf_export::review::MAX_REVIEW_HTML_BYTES;
use abf_ir::content_fingerprint;
use abf_pipeline::batch_release::read_review_round_file;
use serde_json::{json, Value};

use crate::{authoring_io::{self as io, Result}, review_package::{feedback_decisions, MAX_FEEDBACK_BYTES}};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Exact unscoped HTML review package originally provided to the reviewer.
    #[arg(long)]
    package: PathBuf,
    /// Original JSON stdout saved from 'abf review --json', with unchanged bytes.
    #[arg(long)]
    receipt: PathBuf,
    /// Independently retained BLAKE3 of the original receipt file.
    #[arg(long)]
    receipt_blake3: String,
    /// Exact local returned positional feedback JSON.
    #[arg(long)]
    feedback: PathBuf,
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn read_owned(path: &Path, extension: &str, cap: u64) -> Result<Vec<u8>> {
    if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
        return Err(format!("select an ordinary local .{extension} file").into());
    }
    read_review_round_file(path, cap)
        .map_err(|_| format!("could not read the selected bounded .{extension} on local Windows NTFS").into())
}

pub(crate) fn run(args: Args) -> Result<()> {
    if !digest(&args.receipt_blake3) {
        return Err("provide the independently retained original receipt digest".into());
    }
    let receipt_raw = read_owned(&args.receipt, "json", 32 * 1024)?;
    if content_fingerprint(&receipt_raw) != args.receipt_blake3 {
        return Err("selected receipt differs from the independently retained bytes".into());
    }
    let receipt: Value = serde_json::from_slice(&receipt_raw).map_err(|_| "invalid original review receipt JSON")?;
    if receipt.get("chapter_scope").is_some() {
        return Err("detached feedback check supports only original unscoped review receipts".into());
    }
    io::object(&receipt, &["schema_version","bytes","blake3","source_revision","chapters","notes","publication_approved"])?;
    if receipt["schema_version"] != 1 || receipt["publication_approved"] != false
        || !receipt["chapters"].as_u64().is_some_and(|n| (1..=1024).contains(&n))
    {
        return Err("invalid original review receipt".into());
    }
    let expected = receipt["blake3"].as_str().filter(|s| digest(s)).ok_or("invalid original package digest")?;
    let size = receipt["bytes"].as_u64().filter(|size| (1..=MAX_REVIEW_HTML_BYTES as u64).contains(size))
        .ok_or("invalid original review byte count")?;
    let note_count = receipt["notes"].as_u64().filter(|notes| (1..=4096).contains(notes))
        .ok_or("original review has no bounded notes to check")? as usize;
    if !receipt["source_revision"].as_str().and_then(|s| s.strip_prefix("abf-review-v1:")).is_some_and(digest) {
        return Err("invalid original review source revision label".into());
    }

    let bytes = read_owned(&args.package, "html", size)?;
    if bytes.len() as u64 != size || content_fingerprint(&bytes) != expected {
        return Err("selected review HTML differs from the exact original package".into());
    }
    drop(bytes); // Neither parse nor execute the selected HTML.
    let feedback = read_owned(&args.feedback, "json", MAX_FEEDBACK_BYTES)?;
    let mut result = feedback_decisions(&feedback, expected, note_count)?;
    result["schema_version"] = json!(1);
    result["kind"] = json!("detached_review_feedback");
    result["package_blake3"] = json!(expected);
    result["receipt_blake3"] = json!(args.receipt_blake3);
    result["read_only"] = json!(true);
    result["exact_historical_package_verified"] = json!(true);
    result["current_manuscript_verified"] = json!(false);
    result["reviewer_identity_verified"] = json!(false);
    result["changes_applied"] = json!(false);
    result["publication_approved"] = json!(false);
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
