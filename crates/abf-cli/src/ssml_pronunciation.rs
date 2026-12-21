use std::path::{Path, PathBuf};
use abf_export::{PronunciationValue, SsmlChapter, SsmlPronunciationPlan};
use crate::authoring_io::{self as io, Result};

const INPUT_CAP: u64 = 1024 * 1024;
const PLAN_CAP: usize = 128 * 1024;
const MAX_HINTS: usize = 512;

fn local(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(abf_pipeline::batch_release::check_local_selection(path)?);
    #[cfg(not(windows))]
    return Ok(std::path::absolute(path)?);
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let selected = local(path)?;
    #[cfg(windows)]
    return Ok(abf_pipeline::batch_release::VerifiedSealedEpub::read_handoff_metadata(&selected)?);
    #[cfg(not(windows))]
    return io::bounded(&io::input(&selected)?, INPUT_CAP);
}

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

fn plain_adjacent(c: char) -> bool {
    han(c) || c.is_ascii_graphic() || matches!(c, ' ' | '\n' | '\r' | '\t'
        | '\u{3000}' | '\u{3001}' | '\u{3002}' | '\u{ff0c}' | '\u{ff1b}' | '\u{ff1a}'
        | '\u{ff1f}' | '\u{ff01}' | '\u{ff08}' | '\u{ff09}' | '\u{300a}' | '\u{300b}'
        | '\u{2018}'..='\u{201d}')
}

fn non_public_control(c: char) -> bool {
    c.is_control() || (c as u32 & 0xffff) >= 0xfffe
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn prepare(
    source: &Path, plan: &Path, out: &Path, language: Option<&str>,
) -> Result<(PathBuf, Vec<SsmlChapter>)> {
    let source = local(source)?;
    if !source.extension().and_then(|e| e.to_str()).is_some_and(|e|
        ["txt", "text", "md", "markdown"].iter().any(|kind| e.eq_ignore_ascii_case(kind)))
    {
        return Err("--pronunciation-plan accepts explicitly selected local UTF-8 Markdown or TXT only".into());
    }
    let out = local(out)?;
    let name = out.file_name().and_then(|n| n.to_str()).filter(|n| io::safe_part(n))
        .ok_or("pronunciation output needs a safe fresh folder name")?;
    let parent = out.parent().ok_or("pronunciation output needs an existing local parent")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("pronunciation output needs an existing ordinary local parent".into());
    }
    let out = parent.canonicalize()?.join(name);
    match std::fs::symlink_metadata(&out) {
        Ok(_) => return Err("pronunciation output already exists; refusing overwrite".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }

    let bytes = read(&source)?;
    if bytes.is_empty() || bytes.len() as u64 > INPUT_CAP { return Err("pronunciation source exceeds the local size limit".into()); }
    let text = std::str::from_utf8(&bytes).map_err(|_| "pronunciation offsets require an original UTF-8 manuscript")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let plan_bytes = read(plan)?;
    if plan_bytes.len() > PLAN_CAP { return Err("pronunciation plan exceeds 128 KiB".into()); }
    let plan: SsmlPronunciationPlan = serde_json::from_slice(&plan_bytes)
        .map_err(|_| "invalid pronunciation JSON: use schema_version, manuscript_blake3, hints and exact IPA or alias values")?;
    if plan.schema_version != 1 || plan.hints.is_empty() || plan.hints.len() > MAX_HINTS
        || plan.manuscript_blake3 != abf_ir::content_fingerprint(&bytes)
    {
        return Err("invalid or stale pronunciation plan; check the exact manuscript digest and selected hints".into());
    }
    let stem = source.file_stem().and_then(|n| n.to_str()).ok_or("invalid pronunciation source filename")?;
    let (book, _) = abf_ingest::structure::reconstruct(text, stem);
    if book.chapters.is_empty() || book.chapters.len() > 1024 || book.chapters.iter().map(|c| c.blocks.len()).sum::<usize>() > 20_000 {
        return Err("pronunciation manuscript exceeds supported structure or size".into());
    }
    for (index, hint) in plan.hints.iter().enumerate() {
        let invalid = || format!("pronunciation hint {index} must select the exact original UTF-8 range in plain Chinese prose");
        let block = book.chapter(&hint.chapter_id).and_then(|ch| ch.blocks.get(hint.block))
            .filter(|block| block.kind == abf_ir::BlockKind::Paragraph).ok_or_else(invalid)?;
        let literal = block.text.get(hint.start_byte..hint.end_byte).ok_or_else(invalid)?;
        if literal != hint.expected || literal.is_empty() || literal.chars().count() > 32 || !literal.chars().all(han)
            || block.text[..hint.start_byte].chars().next_back().is_some_and(|c| !plain_adjacent(c))
            || block.text[hint.end_byte..].chars().next().is_some_and(|c| !plain_adjacent(c))
        {
            return Err(invalid().into());
        }
        let value = match &hint.pronunciation { PronunciationValue::Ipa(s) | PronunciationValue::Alias(s) => s };
        if value.chars().any(non_public_control) {
            return Err(format!("pronunciation hint {index} contains an unsupported character").into());
        }
    }
    let scripts = abf_export::render_ssml_chapters_with_hints(&book, language, &plan.hints, &[])
        .map_err(|_| "pronunciation plan contains invalid IPA/alias, ambiguous chapters, or overlapping ranges")?;
    Ok((out, scripts))
}
