//! Bounded authoring input for the existing local SSML command.
use std::path::{Path, PathBuf};
use abf_export::{NarrationPacing, SsmlChapter, SsmlPacingPlan};
use crate::authoring_io::{self as io, Result};

fn absolute_local(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_)))
    {
        return Err("SSML pacing requires an ordinary local drive path".into());
    }
    Ok(path)
}

pub(crate) fn prepare(
    input: &Path, plan: &Path, out: &Path, language: Option<&str>,
) -> Result<(PathBuf, Vec<SsmlChapter>)> {
    let input = io::input(&absolute_local(input)?)?;
    let plan = io::input(&absolute_local(plan)?)?;
    let out = absolute_local(out)?;
    let out_name = out.file_name().and_then(|s| s.to_str()).filter(|s| io::safe_part(s))
        .ok_or("SSML pacing expects a fresh output directory name")?;
    let parent = out.parent().ok_or("SSML pacing requires an existing parent directory")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("SSML pacing requires an existing ordinary parent directory".into());
    }
    let out = parent.canonicalize()?.join(out_name);
    match std::fs::symlink_metadata(&out) {
        Ok(_) => return Err("SSML output already exists; refusing overwrite".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    if !input.extension().and_then(|e| e.to_str()).is_some_and(|e|
        ["txt", "text", "md", "markdown"].iter().any(|t| e.eq_ignore_ascii_case(t))
    ) {
        return Err("--pacing-plan accepts a local Markdown or TXT source only".into());
    }
    // Both validation and decoding use the same exact bytes; no second path open.
    let bytes = io::bounded(&input, 4 * 1024 * 1024)?;
    let plan: SsmlPacingPlan = serde_json::from_slice(&io::bounded(&plan, 128 * 1024)?)
        .map_err(|_| "invalid SSML pacing JSON: use schema_version, manuscript_blake3 and hints only")?;
    if plan.schema_version != 1 || plan.hints.is_empty() || plan.hints.len() > 1024
        || plan.manuscript_blake3.len() != 64
        || plan.manuscript_blake3 != abf_ir::content_fingerprint(&bytes)
    {
        return Err("invalid or stale SSML pacing plan; check schema, source fingerprint and hints".into());
    }
    let (text, _) = abf_ingest::decode(&bytes);
    let stem = input.file_stem().and_then(|s| s.to_str()).ok_or("invalid source file name")?;
    let (book, _) = abf_ingest::structure::reconstruct(&text, stem);
    let mut selected = Vec::with_capacity(plan.hints.len());
    for (i, hint) in plan.hints.into_iter().enumerate() {
        let block = book.chapters.iter().find(|ch| ch.id == hint.chapter_id)
            .and_then(|ch| ch.blocks.get(hint.block));
        if hint.expected.is_empty() || hint.expected.len() > 4096
            || block.is_none_or(|block| block.text != hint.expected)
        {
            return Err(format!("SSML pacing hint {i} does not match its original text block").into());
        }
        selected.push(NarrationPacing {
            chapter_id: hint.chapter_id, block: hint.block,
            block_blake3: abf_ir::content_fingerprint(hint.expected.as_bytes()),
            rate_percent: hint.rate_percent, pause_after_ms: hint.pause_after_ms,
        });
    }
    let scripts = abf_export::render_ssml_chapters_with_pacing(&book, language, &selected)?;
    Ok((out, scripts))
}
