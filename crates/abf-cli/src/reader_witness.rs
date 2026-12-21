//! Exact local EPUB identity for an offline, self-reported reader observation.
use std::{collections::BTreeSet, path::Path};

use abf_pipeline::batch_release::read_review_round_file;
use abf_preflight::{compat_evidence::FEATURE_IDS, CompatStatus, FixtureMethod, ReaderTarget, ReaderWorkflow, READER_CATALOG};
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

const EPUB_CAP: u64 = 32 * 1024 * 1024;
const WITNESS_CAP: u64 = 32 * 1024;

fn extension(path: &Path, expected: &str) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn label(value: Option<&str>, max: usize) -> bool {
    value.is_some_and(|s| {
        !s.is_empty() && s.len() <= max && s == s.trim()
            && !s.chars().any(|c| c.is_control() || (c as u32 & 0xffff) >= 0xfffe
                || matches!(c, '/' | '\\' | ':' | '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
    })
}

fn artifact(input: &Path) -> Result<Value> {
    if !extension(input, "epub") {
        return Err("choose an explicit local .epub for an exact reader receipt".into());
    }
    let bytes = read_review_round_file(input, EPUB_CAP)
        .map_err(|_| "could not read one ordinary local EPUB within 32 MiB using the Windows NTFS reader")?;
    if !crate::channel_pack::epub_header(&bytes) {
        return Err("the selected archive does not have a valid EPUB identifying entry".into());
    }
    let parsed = abf_ingest::epub::normalize_epub_bytes(&bytes, Path::new("selected.epub"))
        .map_err(|_| "the selected EPUB could not be read for this receipt")?;
    if !parsed.chapters.iter().any(|chapter| !chapter.blocks.is_empty()) {
        return Err("the selected EPUB has no readable extracted body".into());
    }
    Ok(json!({"epub_blake3":abf_ir::content_fingerprint(&bytes), "epub_bytes":bytes.len()}))
}

fn inspect(input: &Path, expected: &Value) -> Result<Value> {
    if !extension(input, "json") {
        return Err("choose an explicit local .json witness".into());
    }
    let bytes = read_review_round_file(input, WITNESS_CAP)
        .map_err(|_| "could not read an ordinary local witness within 32 KiB")?;
    let card: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid reader witness JSON")?;
    io::object(&card, &["schema_version", "artifact", "target", "method", "observations"])?;
    if card["schema_version"] != 1 || &card["artifact"] != expected {
        return Err("reader witness does not match the exact selected EPUB receipt".into());
    }
    let target: ReaderTarget = serde_json::from_value(card["target"].clone())
        .map_err(|_| "invalid explicit reader target")?;
    if target.workflow != ReaderWorkflow::NativeEpub || !READER_CATALOG.iter().any(|(id, _, _)| *id == target.reader_id)
        || !label(target.version.as_deref(), 96) || !label(target.platform.as_deref(), 160)
    {
        return Err("witness requires a known reader with exact version and platform and the native EPUB workflow".into());
    }
    let method: FixtureMethod = serde_json::from_value(card["method"].clone())
        .map_err(|_| "invalid reported reader method")?;
    let rows = card["observations"].as_array().filter(|rows| (1..=FEATURE_IDS.len()).contains(&rows.len()))
        .ok_or("invalid reader witness observations")?;
    let mut seen = BTreeSet::new();
    let mut observations = Vec::with_capacity(rows.len());
    for row in rows {
        io::object(row, &["feature", "status"])?;
        let feature = row["feature"].as_str().filter(|s| FEATURE_IDS.contains(s))
            .ok_or("unknown reader witness feature")?;
        if !seen.insert(feature) {
            return Err("duplicate reader witness feature".into());
        }
        let status: CompatStatus = serde_json::from_value(row["status"].clone())
            .map_err(|_| "invalid reported reader status")?;
        if status == CompatStatus::Unknown {
            return Err("omit unobserved features instead of recording unknown".into());
        }
        observations.push(json!({"feature":feature, "status":status}));
    }
    Ok(json!({
        "schema_version":1, "kind":"reader_epub_witness", "artifact":expected,
        "artifact_identity_verified":true, "evidence_kind":"reported_only",
        "reader_outcomes_verified":false, "publication_approved":false,
        "target":target, "method":method, "observations":observations,
    }))
}

pub(crate) fn run(epub: &Path, witness: Option<&Path>) -> Result<()> {
    let artifact = artifact(epub)?;
    let result = match witness {
        Some(path) => inspect(path, &artifact)?,
        None => json!({
            "schema_version":1, "kind":"reader_epub_receipt", "artifact":artifact,
            "reader_outcomes_verified":false, "publication_approved":false,
        }),
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
