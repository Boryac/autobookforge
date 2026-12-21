//! Explicit, no-write-to-source structural review based on exact UTF-8 bytes.
use crate::authoring_io::{self, Result};
use abf_ir::Span;
use serde_json::{json, Value};
use std::{fs::{self, OpenOptions}, io::Write, path::Path, sync::atomic::{AtomicU64, Ordering}};

const MAX_SOURCE: u64 = 2 * 1024 * 1024;
const MAX_CHAPTERS: usize = 512;
const MAX_BLOCKS: usize = 16_384;
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

enum Kind {
    ChapterLong,
    ChapterShort,
    VolumeBreak,
    ReviewTransition,
    AuthorVolumePreview,
    AuthorVolumeHold,
}

impl Kind {
    fn label(&self) -> &'static str {
        match self {
            Self::ChapterLong => "chapter_long",
            Self::ChapterShort => "chapter_short",
            Self::VolumeBreak => "volume_break",
            Self::ReviewTransition => "review_transition",
            Self::AuthorVolumePreview => "author_volume_preview",
            Self::AuthorVolumeHold => "author_volume_hold",
        }
    }

    fn from_bi(kind: &str) -> Result<Self> {
        Ok(match kind {
            "chapter_long" => Self::ChapterLong,
            "chapter_short" => Self::ChapterShort,
            "volume_break" => Self::VolumeBreak,
            "review_transition" => Self::ReviewTransition,
            "author_volume_preview" => Self::AuthorVolumePreview,
            "author_volume_hold" => Self::AuthorVolumeHold,
            _ => return Err("unrecognized structural finding; no review packet written".into()),
        })
    }
}

fn coord(source: &str, line_offsets: &[usize], offset: usize) -> (usize, usize) {
    let line = line_offsets.partition_point(|&start| start <= offset) - 1;
    let start = line_offsets[line];
    (line + 1, source[start..offset].chars().count() + 1)
}

fn location(source: &str, lines: &[usize], span: Span) -> Result<Value> {
    if span.start >= span.end || source.get(span.start..span.end).is_none() {
        return Err("source position is unavailable or outside exact UTF-8 span".into());
    }
    let (line_start, column_start) = coord(source, lines, span.start);
    let (line_end_exclusive, column_end_exclusive) = coord(source, lines, span.end);
    Ok(json!({
        "byte_start": span.start, "byte_end_exclusive": span.end,
        "line_start": line_start, "column_start": column_start,
        "line_end_exclusive": line_end_exclusive, "column_end_exclusive": column_end_exclusive,
    }))
}

fn disk_path(path: &Path) -> Result<()> {
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))) {
        return Err("structure review accepts only local drive syntax".into());
    }
    let _ = path;
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let stage = path.with_file_name(format!(".abf-structure-{}-{}.tmp",
        std::process::id(), NEXT_STAGE.fetch_add(1, Ordering::Relaxed)));
    let mut f = OpenOptions::new().create_new(true).write(true).open(&stage)?;
    let result = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    let result = result.and_then(|()| fs::hard_link(&stage, path));
    let _ = fs::remove_file(stage);
    Ok(result?)
}

fn validate_proofread_text(text: &str) -> Result<()> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") || trimmed.starts_with('<')
            || (!trimmed.is_empty() && (line.starts_with("    ") || line.starts_with('\t'))) {
            return Err("source proofread expects plain text without fenced, indented code, or raw HTML".into());
        }
    }
    Ok(())
}

/// A deliberately closed grammar, not an attempt to infer CommonMark semantics.
/// Unsupported constructs fail before writing any report; never guess an anchor.
fn validate_atx_prose(text: &str) -> Result<()> {
    let mut seen_chapter = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() { continue; }
        let deny = || format!("source proofread only accepts ATX headings and plain Markdown paragraphs (line {})", i + 1);
        if raw.starts_with("    ") || raw.ends_with("  ") || raw.chars().any(char::is_control)
            || line.contains(['`', '~', '<', '>', '[', ']', '{', '}', '\\', '|', '*', '_', '&', '$'])
            || line.starts_with(['-', '+', '=']) || line.starts_with(":::")
        {
            return Err(deny().into());
        }
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && matches!(line.as_bytes().get(digits), Some(b'.' | b')'))
            && matches!(line.as_bytes().get(digits + 1), Some(b' ') | None)
        {
            return Err(deny().into());
        }
        if line.starts_with('#') {
            let level = line.bytes().take_while(|&byte| byte == b'#').count();
            if !(1..=6).contains(&level) || line.as_bytes().get(level) != Some(&b' ')
                || line[level..].trim_matches([' ', '#']).is_empty()
                || !raw.trim_start_matches(' ').starts_with('#')
                || (level > 1 && !seen_chapter) {
                return Err(deny().into());
            }
            seen_chapter |= level == 1;
        } else if !seen_chapter {
            return Err(deny().into());
        }
    }
    if !seen_chapter { return Err("source proofread Markdown requires a # chapter heading".into()); }
    Ok(())
}

pub(crate) fn run(input: &Path, out: &Path, source_proofread: bool) -> Result<()> {
    disk_path(&std::path::absolute(input)?)?;
    disk_path(&std::path::absolute(out)?)?;
    let input = authoring_io::input(input)?;
    disk_path(&input)?;
    if !input.extension().and_then(|s| s.to_str()).is_some_and(|s|
        s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("txt")) {
        return Err("structure review requires one explicit UTF-8 Markdown or text file".into());
    }
    let atx_review = source_proofread
        && input.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("md"));
    let out = authoring_io::out(out, "json")?;
    disk_path(&out)?;
    let bytes = authoring_io::bounded(&input, MAX_SOURCE)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "structure review requires valid UTF-8")?;
    if text.trim().is_empty() || text.starts_with('\u{feff}') || text.contains('\0')
        || bytes.iter().enumerate().any(|(i, &b)| b == b'\r' && bytes.get(i+1) != Some(&b'\n')) {
        return Err("structure review requires nonempty BOM-free text with LF or CRLF line endings".into());
    }
    let (book, _) = if atx_review {
        validate_atx_prose(text)?;
        abf_ingest::structure::reconstruct_with_heading_policy(
            text, abf_ir::BookMeta::default(), abf_ingest::structure::HeadingPolicy::MarkdownAtxHierarchy,
        )?
    } else {
        if source_proofread { validate_proofread_text(text)?; }
        abf_ingest::structure::reconstruct(text, "")
    };
    let chapters = book.chapters.len();
    if chapters == 0 || chapters > MAX_CHAPTERS
        || book.chapters.iter().map(|ch| ch.blocks.len()).sum::<usize>() > MAX_BLOCKS {
        return Err("structure review chapter or block budget exceeded".into());
    }
    let mut lines = vec![0];
    lines.extend(bytes.iter().enumerate().filter_map(|(i, &b)| (b == b'\n').then_some(i + 1)));
    let report = abf_bi::analyze(&book);
    let mut findings = Vec::new();
    for finding in &report.editorial.structure {
        let span = finding.anchor.source_span.ok_or("structural finding has no source span")?;
        findings.push(json!({
            "kind": Kind::from_bi(&finding.kind)?.label(),
            "chapter": finding.anchor.chapter_index + 1,
            "block": finding.anchor.block_index.map(|i| i + 1),
            "location": location(text, &lines, span)?,
        }));
    }
    let source_blake3 = abf_ir::content_fingerprint(&bytes);
    let mut packet = serde_json::json!({
        "schema_version":1,
        "source_blake3":source_blake3,
        "source_bytes":bytes.len(),
        "chapters":chapters,
        "coordinates":"zero-based byte range; one-based lines, Unicode scalar columns, chapters and blocks",
        "scope":"Existing deterministic BI findings for manual review; no content edits or semantic inference",
        "applied":false,
        "publication_approved":false,
        "findings":findings,
    });
    if source_proofread {
        let protected = abf_proofread::detect_protect_regions(text);
        let proof = abf_proofread::source_projection::project_offline_review_to_source(
            text, &source_blake3, &book, &protected,
        )?;
        let mut report = serde_json::to_value(&proof)?;
        let rows = report.get_mut("findings").and_then(Value::as_array_mut)
            .filter(|rows| rows.len() == proof.findings.len())
            .ok_or("invalid source review serialization")?;
        for (row, finding) in rows.iter_mut().zip(&proof.findings) {
            row["source_location"] = location(text, &lines, finding.source_span)?;
        }
        report["coordinate_units"] = json!({
            "bytes":"zero-based UTF-8, end exclusive",
            "lines":"one-based; LF or CRLF each count as one line break",
            "columns":"one-based Unicode scalars, not UTF-16, screen cells, or grapheme clusters; end exclusive",
        });
        if atx_review {
            report["source_syntax"] = json!("markdown_atx_prose_subset");
        }
        packet["source_proofread"] = report;
    }
    write_new(&out, &serde_json::to_vec_pretty(&packet)?)?;
    println!("{}", serde_json::json!({"findings":findings.len(),"applied":false}));
    Ok(())
}