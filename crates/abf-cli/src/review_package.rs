//! Bounded local review packages with exact-byte receipts and create-only output.
use std::{
    collections::BTreeSet,
    fs::{File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
};

use crate::authoring_io::{self as local, Result};
use abf_export::review::{
    MAX_REVIEW_HTML_BYTES, PreparedReviewPackage, ReviewNote, ReviewRange,
    prepare_bound_review_package,
};
use abf_ir::{AuthorSource, Book, fingerprint::content_fingerprint};
use abf_proofread::{ProofreadConfig, ProofreadEngine};

const MAX_TEXT_FILE: u64 = 16 * 1024 * 1024;
const MAX_EPUB_FILE: u64 = 128 * 1024 * 1024;
const MAX_REVIEW_TEXT: usize = 8 * 1024 * 1024;
const MAX_CHAPTERS: usize = 1_024;
const MAX_BLOCKS: usize = 20_000;
const MAX_NOTES: usize = 4_096;
const MAX_NOTE_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_FEEDBACK_BYTES: u64 = 256 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    input: PathBuf,
    #[arg(short, long, default_value = "L1,L2")]
    levels: String,
    /// Include only these exact independent TXT/Markdown chapter IDs (repeat up to 16).
    #[arg(long = "chapter")]
    selected_chapters: Vec<String>,
    /// New HTML filename in an existing local directory. Never overwrites.
    #[arg(
        short,
        long,
        required_unless_present = "feedback",
        conflicts_with = "feedback"
    )]
    out: Option<PathBuf>,
    /// Check a returned local feedback file against a freshly reproducible review package.
    #[arg(long, requires_all = ["package", "package_blake3"])]
    feedback: Option<PathBuf>,
    /// Exact local review HTML returned separately from the feedback file.
    #[arg(long, requires = "feedback")]
    package: Option<PathBuf>,
    /// Retained BLAKE3 from the original review --json receipt.
    #[arg(long, requires = "feedback")]
    package_blake3: Option<String>,
    /// Report exact file BLAKE3, size and source revision without opening a share dialog.
    #[arg(long)]
    json: bool,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let output = args
        .out
        .as_deref()
        .map(|path| local::out(&local_selection(path)?, "html"))
        .transpose()?;
    let source = local::input(&local_selection(&args.input)?)?;
    if !args.selected_chapters.is_empty() && source.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("epub")) {
        return Err("scoped review requires local TXT or Markdown; flattened EPUB links cannot prove independent chapter scope".into());
    }
    let (book, raw_source_digest) = read_book(&source)?;
    let (book, selected) = if args.selected_chapters.is_empty() {
        (book, None)
    } else {
        let (book, ids) = select_independent_chapters(book, &args.selected_chapters)?;
        (book, Some(ids))
    };
    let (notes, ranges) = reviews(&book, &args.levels)?;
    let lang = book.meta.language.as_deref().unwrap_or("zh-CN");
    // Exact raw input and requested proof flags stay independently bound. The
    // optional chapter selection binds canonical manuscript order, not CLI order.
    let binding = match selected.as_ref() {
        None => content_fingerprint(format!("abf-review-input-v1\0{raw_source_digest}{}",args.levels).as_bytes()),
        Some(ids) => content_fingerprint(&serde_json::to_vec(&("abf-review-chapter-scope-v1",&raw_source_digest,&args.levels,ids))?),
    };
    let prepared = prepare_bound_review_package(&book, &notes, &ranges, lang, &binding)?;
    if let Some(output) = output {
        let receipt = prepared.write_to(&output)?;
        if args.json {
            if let Some(ids) = selected.as_ref() {
                let mut result = serde_json::to_value(&receipt)?;
                result["chapter_scope"] = serde_json::json!({
                    "schema_version":1,"chapter_ids":ids,"includes_all_selected_text":true,"redacted":false,
                    "retained_metadata":"source title, author and language only"
                });
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!("{}", serde_json::to_string_pretty(&receipt)?);
            }
        } else {
            println!(
                "审阅交付包：{}。{} 章 / {} 条批注",
                output.display(),
                receipt.chapters,
                receipt.notes
            );
        }
    } else {
        let feedback = args.feedback.as_deref().ok_or("feedback file required")?;
        let package = args
            .package
            .as_deref()
            .ok_or("retained review HTML required")?;
        let digest = args
            .package_blake3
            .as_deref()
            .ok_or("original review receipt digest required")?;
        verify_feedback(feedback, package, digest, &prepared, selected.as_deref())?;
    }
    Ok(())
}

fn verify_feedback(
    feedback: &Path,
    package: &Path,
    expected: &str,
    prepared: &PreparedReviewPackage,
    selected: Option<&[String]>,
) -> Result<()> {
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(
            "expected a 64-character lowercase BLAKE3 from the original review receipt".into(),
        );
    }
    if prepared.receipt().blake3 != expected {
        return Err("current source, exact proof flags or tool version cannot reproduce the retained review receipt; export a new review if the original inputs are unavailable".into());
    }
    let package = local::input(&local_selection(package)?)?;
    let (mut file, len) = open_input(&package, MAX_REVIEW_HTML_BYTES as u64)?;
    let tampered = "selected review HTML does not match the retained exact package";
    if len != prepared.receipt().bytes as u64 {
        return Err(tampered.into());
    }
    let mut buffer = [0u8; 32 * 1024];
    for chunk in prepared.as_bytes().chunks(buffer.len()) {
        file.read_exact(&mut buffer[..chunk.len()])
            .map_err(|_| tampered)?;
        if buffer[..chunk.len()] != *chunk {
            return Err(tampered.into());
        }
    }
    if file.read(&mut buffer[..1]).map_err(|_| tampered)? != 0 {
        return Err(tampered.into());
    }

    let feedback = local::input(&local_selection(feedback)?)?;
    let raw = read_captured(&feedback, MAX_FEEDBACK_BYTES)?;
    let mut result=feedback_decisions(&raw, expected, prepared.receipt().notes)?;
    result["schema_version"] = serde_json::json!(1);
    result["package_blake3"] = serde_json::json!(expected);
    result["source_revision"] = serde_json::json!(prepared.receipt().source_revision);
    result["read_only"] = serde_json::json!(true);
    result["reviewer_identity_verified"] = serde_json::json!(false);
    result["changes_applied"] = serde_json::json!(false);
    result["publication_approved"] = serde_json::json!(false);
    if let Some(ids) = selected {
        result["chapter_scope"] = serde_json::json!({"schema_version":1,"chapter_ids":ids});
    }
    println!("{}",serde_json::to_string_pretty(&result)?);
    Ok(())
}

pub(crate) fn feedback_decisions(raw: &[u8], expected: &str, note_count: usize) -> Result<serde_json::Value> {
    // A short positional JSON format lets the typed deserializer reject extra
    // or repeated fields; no paths, HTML, scripts, or comments are interpreted.
    let (version, response_digest, rows): (u8, String, Vec<(usize, String)>) =
        serde_json::from_slice(raw).map_err(
            |_| "expected feedback JSON [1, package_blake3, [[note_number, disposition], ...]]",
        )?;
    if version != 1 || response_digest != expected {
        return Err(
            "returned feedback is for a different review package or has an unsupported version"
                .into(),
        );
    }
    if rows.is_empty() || rows.len() > MAX_NOTES {
        return Err("returned feedback must contain 1–4096 note decisions".into());
    }
    let mut seen = BTreeSet::new();
    let mut counts = [0usize; 3];
    for (ordinal, disposition) in &rows {
        if !(1..=note_count).contains(ordinal) || !seen.insert(*ordinal) {
            return Err("returned feedback repeats a note number or refers to an unknown note; use the visible number in the retained HTML".into());
        }
        let index = match disposition.as_str() {
            "no_objection" => 0,
            "request_change" => 1,
            "needs_discussion" => 2,
            _ => return Err("unsupported feedback disposition: use no_objection, request_change, or needs_discussion".into()),
        };
        counts[index] += 1;
    }
    Ok(serde_json::json!({
        "decisions": rows.iter().map(|(note, disposition)| serde_json::json!({"note":note,"disposition":disposition})).collect::<Vec<_>>(),
        "counts": {"no_objection":counts[0],"request_change":counts[1],"needs_discussion":counts[2],"unanswered":note_count-rows.len()},
    }))
}

fn local_selection(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(abf_pipeline::batch_release::check_local_selection(path)?);
    #[cfg(not(windows))]
    return Ok(std::path::absolute(path)?);
}

fn open_input(source: &Path, cap: u64) -> Result<(File, u64)> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1).custom_flags(0x0020_0000);
    }
    let file: File = opts.open(source)?;
    let meta = file.metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("review input cannot be a link or reparse point".into());
        }
    }
    if !meta.is_file() || !(1..=cap).contains(&meta.len()) {
        return Err(
            "review input is not an ordinary supported file or exceeds its byte limit".into(),
        );
    }
    Ok((file, meta.len()))
}

fn read_captured(source: &Path, cap: u64) -> Result<Vec<u8>> {
    let (mut file, len) = open_input(source, cap)?;
    let mut owned = Vec::new();
    (&mut file).take(cap + 1).read_to_end(&mut owned)?;
    if owned.len() as u64 != len || owned.len() as u64 > cap {
        return Err("review input size changed or exceeded its byte limit".into());
    }
    Ok(owned)
}

fn read_book(source: &Path) -> Result<(Book, String)> {
    let kind = source
        .extension()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let cap = match kind.as_str() {
        "txt" | "text" | "md" | "markdown" => MAX_TEXT_FILE,
        "epub" => MAX_EPUB_FILE,
        _ => return Err("review input must be local TXT, Markdown or EPUB".into()),
    };
    let owned = read_captured(source, cap)?;
    let digest = content_fingerprint(&owned);
    if kind == "epub" {
        return Ok((
            abf_ingest::epub::normalize_epub_bytes(&owned, source)?,
            digest,
        ));
    }
    let (text, _) = abf_ingest::decode(&owned);
    let mut contiguous = 0;
    for (index, line) in text.lines().enumerate() {
        contiguous = if line.trim().is_empty() {
            0
        } else {
            contiguous + 1
        };
        if index >= 40_000 || line.len() > 64 * 1024 || contiguous > 512 {
            return Err("review input exceeds text structure limits".into());
        }
    }
    let name = source
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Review");
    Ok((abf_ingest::structure::reconstruct(&text, name).0, digest))
}

fn select_independent_chapters(book: Book, ids: &[String]) -> Result<(Book, Vec<String>)> {
    if ids.is_empty() || ids.len() > 16 || book.chapters.len() > MAX_CHAPTERS || book.total_blocks() > MAX_BLOCKS {
        return Err("choose 1–16 exact chapter IDs from a supported manuscript".into());
    }
    let wanted: BTreeSet<_> = ids.iter().map(String::as_str).collect();
    if wanted.len() != ids.len() || wanted.iter().any(|id| id.trim().is_empty() || id.len()>256 || id.chars().any(char::is_control)) {
        return Err("chapter scope requires distinct nonempty exact IDs".into());
    }
    let mut seen = BTreeSet::new();
    let mut projected = Book::new(abf_ir::BookMeta {
        title:book.meta.title, author:book.meta.author, language:book.meta.language,
        ..Default::default()
    });
    for mut chapter in book.chapters {
        if !wanted.contains(chapter.id.as_str()) { continue; }
        if !seen.insert(chapter.id.clone()) { return Err("a selected chapter ID is ambiguous in the manuscript".into()); }
        require_local_dependencies(&chapter)?;
        // The existing HTML renderer does not show alternate text layers.
        // Never retain hidden material or original offsets in the projection.
        chapter.span = None;
        for block in &mut chapter.blocks { block.span=None; block.translation=None; }
        projected.push(chapter);
    }
    if seen.len() != wanted.len() { return Err("chapter scope contains an unknown exact manuscript ID".into()); }
    let selected = projected.chapters.iter().map(|ch| ch.id.clone()).collect();
    Ok((projected, selected))
}

fn require_local_dependencies(chapter: &abf_ir::Chapter) -> Result<()> {
    const UNRESOLVED: &str = "scoped review supports only standalone chapter text and explicit same-chapter numeric footnotes";
    let mut definitions = BTreeSet::new();
    let mut references = BTreeSet::new();
    for text in std::iter::once(chapter.title.as_str()).chain(chapter.blocks.iter().map(|block| block.text.as_str())) {
        // The HTML view deliberately does not fetch or expand linked material.
        // Do not silently imply these source constructs are self contained.
        if text.contains("](") || text.match_indices('[').any(|(start, _)| !text[start..].starts_with("[^")) {
            return Err(UNRESOLVED.into());
        }
        for line in text.lines() {
            let line = line.trim_start();
            for (offset, _) in line.match_indices("[^") {
                let (digits, rest) = line[offset + 2..].split_once(']').ok_or(UNRESOLVED)?;
                let id = digits.parse::<u32>().ok().filter(|n| *n > 0).ok_or(UNRESOLVED)?;
                if !digits.bytes().all(|b| b.is_ascii_digit()) { return Err(UNRESOLVED.into()); }
                if offset == 0 {
                    if let Some(definition) = rest.strip_prefix([':', '\u{ff1a}']) {
                        if definition.trim().is_empty() || !definitions.insert(id) { return Err(UNRESOLVED.into()); }
                        continue;
                    }
                }
                references.insert(id);
            }
        }
    }
    if !references.is_subset(&definitions) { return Err(UNRESOLVED.into()); }
    Ok(())
}

fn reviews(book: &Book, levels: &str) -> Result<(Vec<ReviewNote>, Vec<Option<ReviewRange>>)> {
    if book.chapters.len() > MAX_CHAPTERS || book.total_blocks() > MAX_BLOCKS {
        return Err("review input exceeds chapter or block limits".into());
    }
    struct Anchor {
        chapter: usize,
        block: usize,
        start: usize,
        end: usize,
    }
    let mut text = String::new();
    let mut anchors = Vec::new();
    for (chapter, contents) in book.chapters.iter().enumerate() {
        for (block, body) in contents.blocks.iter().enumerate() {
            let start = text.len();
            let end = start + body.text.len();
            if end >= MAX_REVIEW_TEXT {
                return Err("review exceeds manuscript text limit".into());
            }
            anchors.push(Anchor {
                chapter,
                block,
                start,
                end,
            });
            text.push_str(&body.text);
            text.push('\n');
        }
    }
    let config = ProofreadConfig {
        levels: ProofreadConfig::parse_levels(levels),
        ..Default::default()
    };
    let result = ProofreadEngine::run_offline_with_proposal_capacity(
        &AuthorSource::new(text), &config, MAX_NOTES, MAX_NOTE_BYTES,
    ).map_err(|_| "review annotation output exceeds capacity")?;
    let mut notes = Vec::new();
    let mut ranges = Vec::new();
    let mut note_bytes = 0;
    for patch in result.patches {
        let matching = anchors
            .partition_point(|anchor| anchor.start <= patch.span.start)
            .checked_sub(1)
            .and_then(|index| anchors.get(index))
            .filter(|anchor| patch.span.end <= anchor.end);
        if let Some(anchor) = matching {
            note_bytes += patch.original.len()
                + patch.replacement.as_ref().map_or(0, String::len)
                + patch.reason.len();
            if notes.len() >= MAX_NOTES || note_bytes > MAX_NOTE_BYTES {
                return Err("review annotation output exceeds capacity".into());
            }
            ranges.push(Some(ReviewRange {
                start: patch.span.start - anchor.start,
                end: patch.span.end - anchor.start,
            }));
            notes.push(ReviewNote {
                chapter_index: anchor.chapter,
                block_index: anchor.block,
                original: patch.original,
                replacement: patch.replacement,
                reason: patch.reason,
                level: patch.level.as_str().to_string(),
            });
        }
    }
    Ok((notes, ranges))
}

#[cfg(test)]
#[test]
fn scoped_book_keeps_visible_identity_but_not_other_metadata_or_layers() {
    let mut original=Book::new(abf_ir::BookMeta {
        title:"Visible title".into(), author:Some("Visible author".into()), language:Some("en".into()),
        description:Some("PRIVATE-SYNOPSIS-552".into()), subtitle:Some("PRIVATE-SUBTITLE-531".into()),
        publisher:Some("PRIVATE-PUBLISHER-521".into()), rights:Some("PRIVATE-RIGHTS-505".into()),
        subject:Some("PRIVATE-SUBJECT-519".into()), series_name:Some("PRIVATE-SERIES-487".into()),
        ..Default::default()
    });
    let mut chapter=abf_ir::Chapter::new("chosen","Visible chapter");
    let mut paragraph=abf_ir::Block::paragraph("Visible text includes a local note[^1].");
    paragraph.translation=Some("PRIVATE-TRANSLATION-529".into());
    chapter.push(paragraph);
    chapter.push(abf_ir::Block::paragraph("[^1]: visible local annotation."));
    original.push(chapter);
    let (scope,ids)=select_independent_chapters(original,&["chosen".into()]).unwrap();
    assert_eq!(ids,["chosen"]);
    assert_eq!(scope.meta.title,"Visible title");
    assert_eq!(scope.meta.author.as_deref(),Some("Visible author"));
    assert_eq!(scope.meta.language.as_deref(),Some("en"));
    assert!(!serde_json::to_string(&scope).unwrap().contains("PRIVATE-"));
    let html=abf_export::render_review_package(&scope,&[],"en");
    assert!(!html.contains("PRIVATE-"));
    assert!(html.contains("visible local annotation."));
}
