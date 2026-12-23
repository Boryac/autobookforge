//! Explicit opt-in ATX chapter interpretation. Default import is unchanged.
use crate::{atx_note_relink::{AtxNoteRelinkHost, MAX_PINNED}, book_to_ast, BookAst};
use std::collections::BTreeMap;
use abf_ingest::structure::{
    reconstruct_with_heading_policy, reconstruct_with_heading_policy_and_ordinal_review,
    ChapterOrdinalKind, ChapterOrdinalReview, HeadingPolicy,
};
use serde::{Deserialize, Serialize};
use std::{fs::{self, OpenOptions}, io::Read, path::{Component, Path}};

const MAX_ATX_SOURCE: u64 = 8 * 1024 * 1024;
const MAX_ATX_CHAPTERS: usize = 512;
const MAX_ATX_BLOCKS: usize = 16_384;
const MAX_NOTE_REVIEW_CHAPTERS: usize = 32;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkdownImportPolicy {
    MarkdownAtxHierarchy,
}

fn ordinary_file(path: &Path) -> Result<std::fs::File, String> {
    let denied = || "Choose an ordinary local Markdown file for ATX import.".to_string();
    if !path.is_absolute()
        || !path.extension().and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
        || path.components().any(|c| match c {
            Component::ParentDir => true,
            Component::Normal(part) => part.to_str().is_none_or(|part| part.contains(':')),
            _ => false,
        })
    { return Err(denied()); }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))) {
        return Err(denied());
    }
    for entry in path.ancestors() {
        let metadata = fs::symlink_metadata(entry).map_err(|_| denied())?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 { return Err(denied()); }
        }
        if metadata.file_type().is_symlink() { return Err(denied()); }
    }
    let resolved = path.canonicalize().map_err(|_| denied())?;
    #[cfg(windows)]
    if !matches!(resolved.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))) {
        return Err(denied());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x0020_0000);
    }
    let file = options.open(&resolved).map_err(|_| denied())?;
    let meta = file.metadata().map_err(|_| denied())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 { return Err(denied()); }
    }
    if !meta.is_file() || !(1..=MAX_ATX_SOURCE).contains(&meta.len()) { return Err(denied()); }
    Ok(file)
}

fn read_atx_markdown(path: &str) -> Result<abf_ir::Book, String> {
    read_atx_markdown_with_review(path, false).map(|(book, _)| book)
}

fn read_atx_markdown_with_review(
    path: &str, review_ordinals: bool,
) -> Result<(abf_ir::Book, Option<ChapterOrdinalReview>), String> {
    let path = Path::new(path);
    let file = ordinary_file(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_ATX_SOURCE + 1).read_to_end(&mut bytes).map_err(|_| "Could not read the selected Markdown.")?;
    if bytes.len() as u64 > MAX_ATX_SOURCE { return Err("Markdown exceeds the ATX import size limit.".into()); }
    let source = std::str::from_utf8(&bytes).map_err(|_| "ATX import requires BOM-free UTF-8 Markdown.")?;
    if source.starts_with('\u{feff}') || source.contains('\0')
        || bytes.iter().enumerate().any(|(i, &b)| b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
    {
        return Err("ATX import requires BOM-free UTF-8 Markdown with LF or CRLF endings.".into());
    }
    let meta = abf_ir::BookMeta {
        title: path.file_stem().and_then(|s| s.to_str()).unwrap_or("Markdown").into(),
        ..Default::default()
    };
    let policy = HeadingPolicy::MarkdownAtxHierarchy;
    let (book, review) = if review_ordinals {
        reconstruct_with_heading_policy_and_ordinal_review(source, meta, policy)
            .map(|(book, _, review)| (book, Some(review)))
    } else {
        reconstruct_with_heading_policy(source, meta, policy).map(|(book, _)| (book, None))
    }.map_err(|e| format!("ATX heading import: {e}"))?;
    if book.chapters.len() > MAX_ATX_CHAPTERS
        || book.chapters.iter().map(|ch| ch.blocks.len()).sum::<usize>() > MAX_ATX_BLOCKS {
        return Err("Markdown exceeds the ATX import chapter or block limit.".into());
    }
    Ok((book, review))
}

fn markdown_ast(book: &abf_ir::Book) -> BookAst {
    book_to_ast(book, "markdown", Some("UTF-8".into()), Some(1.0))
}

pub fn ingest_atx_markdown(path: &str) -> Result<BookAst, String> {
    read_atx_markdown(path).map(|book| markdown_ast(&book))
}

#[derive(Serialize)]
pub struct AtxNoteIntake {
    pub manuscript: BookAst,
    pub note_review: AtxNoteReview,
}

#[derive(Serialize)]
pub struct AtxNoteReview {
    pub chapter_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relink_generation: Option<u32>,
    pub chapters: Vec<AtxNoteChapter>,
}

#[derive(Serialize)]
pub struct AtxNoteChapter {
    pub source_chapter_index: usize,
    pub diagnostics: abf_export::CanonicalNoteDiagnostics,
    /// Literal canonical markers only, aligned to the diagnostic rows.
    pub markers: Vec<Option<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relink_target_ids: Vec<u32>,
}

/// One opened source and one ATX parse; exact diagnostic ordinals refer to the
/// same immutable Book whose text and order are projected into the returned AST.
pub fn inspect_atx_markdown_notes(path: &str) -> Result<AtxNoteIntake, String> {
    read_atx_note_intake(path, None)
}

pub fn inspect_atx_markdown_notes_for_relink(
    path: &str, host: &AtxNoteRelinkHost, generation: u32,
) -> Result<AtxNoteIntake, String> {
    read_atx_note_intake(path, Some((host, generation)))
}

/// Wire-compatible extension of the existing note/relink intake. Each source
/// location addresses the same strict UTF-8 capture used for this manuscript.
#[derive(Serialize)]
pub struct AtxReviewIntake {
    #[serde(flatten)]
    pub notes: AtxNoteIntake,
    pub ordinal_review: AtxOrdinalReview,
}

#[derive(Serialize)]
pub struct AtxOrdinalReview {
    pub total: usize,
    pub findings: Vec<AtxOrdinalFinding>,
}

#[derive(Serialize)]
pub struct AtxOrdinalFinding {
    pub source_chapter_index: usize,
    pub kind: AtxOrdinalKind,
    pub previous: u32,
    pub current: u32,
    pub source_utf8: abf_ir::Span,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AtxOrdinalKind {
    Gap,
    Duplicate,
    Backstep,
}

pub fn inspect_atx_markdown_notes_and_ordinals_for_relink(
    path: &str, host: &AtxNoteRelinkHost, generation: u32,
) -> Result<AtxReviewIntake, String> {
    let (book, review) = read_atx_markdown_with_review(path, true)?;
    let review = review.ok_or("Cannot verify ATX chapter ordinal review.")?;
    let mut headings = book.chapters.iter().enumerate().filter_map(|(index, chapter)| {
        chapter.blocks.first().and_then(|heading| heading.span).map(|span| (index, span))
    });
    let findings = review.findings.into_iter().map(|finding| {
        let (source_chapter_index, source_utf8) = headings.find(|&(_, span)| span == finding.span)
            .ok_or("Could not locate the ATX chapter ordinal in this manuscript.")?;
        let kind = match finding.kind {
            ChapterOrdinalKind::Gap => AtxOrdinalKind::Gap,
            ChapterOrdinalKind::Duplicate => AtxOrdinalKind::Duplicate,
            ChapterOrdinalKind::Backstep => AtxOrdinalKind::Backstep,
        };
        Ok(AtxOrdinalFinding {
            source_chapter_index, kind, previous: finding.previous, current: finding.current, source_utf8,
        })
    }).collect::<Result<Vec<_>, &str>>()?;
    let ordinal_review = AtxOrdinalReview { total: review.total, findings };
    let notes = atx_note_intake(&book, Some((host, generation)))?;
    Ok(AtxReviewIntake { notes, ordinal_review })
}

fn read_atx_note_intake(
    path: &str, session: Option<(&AtxNoteRelinkHost, u32)>,
) -> Result<AtxNoteIntake, String> {
    let book = read_atx_markdown(path)?;
    atx_note_intake(&book, session)
}

fn atx_note_intake(
    book: &abf_ir::Book, session: Option<(&AtxNoteRelinkHost, u32)>,
) -> Result<AtxNoteIntake, String> {
    let settings = abf_layout::LayoutSettings::default();
    let mut chapters_to_pin = BTreeMap::new();
    let mut note_review = AtxNoteReview {
        chapter_count: book.chapters.len(),
        relink_generation: None,
        chapters: book.chapters.iter().take(MAX_NOTE_REVIEW_CHAPTERS).enumerate()
            .map(|(source_chapter_index, chapter)| {
                let diagnostics = abf_export::inspect_chapter_note_links(chapter, &settings);
                let markers = diagnostics.unresolved_locations.iter().map(|location| {
                    let span = location.normalized_block_utf8?;
                    span.slice(&chapter.blocks.get(location.block_index)?.text).map(str::to_owned)
                }).collect();
                let mut relink_target_ids = Vec::new();
                if session.is_some() && chapters_to_pin.len() < MAX_PINNED
                    && !diagnostics.coverage_limited && !diagnostics.locations_truncated
                    && diagnostics.unresolved_locations.iter().any(|loc| {
                        loc.normalized_block_utf8.is_some() && chapter.blocks.get(loc.block_index).is_some_and(|block| {
                            block.kind == abf_ir::BlockKind::Paragraph && block.translation.is_none()
                                && matches!(abf_layout::classify(block, &settings), abf_layout::BlockClass::Paragraph)
                        })
                    })
                {
                    if let Ok(eligible) = abf_export::eligible_note_relink_targets(chapter, &settings) {
                        if !eligible.target_note_ids.is_empty() {
                            relink_target_ids = eligible.target_note_ids;
                            chapters_to_pin.insert(source_chapter_index, chapter.clone());
                        }
                    }
                }
                AtxNoteChapter { source_chapter_index, diagnostics, markers, relink_target_ids }
            }).collect(),
    };
    if let Some((host, generation)) = session {
        if !chapters_to_pin.is_empty() {
            host.pin(generation, chapters_to_pin)?;
            note_review.relink_generation = Some(generation);
        }
    }
    Ok(AtxNoteIntake { manuscript: markdown_ast(book), note_review })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }

    #[test]
    fn exact_crlf_markdown_preserves_secondary_headings_without_using_legacy_split() {
        let path = Fixture(std::env::temp_dir().join(format!("abf-studio-atx-{}.md", std::process::id())));
        let source = "# \u{7b2c}\u{4e00}\u{7ae0}\r\n\r\n\u{5f00}\u{59cb}\u{3002}\r\n\r\n## \u{5c0f}\u{8282}\r\n\r\n\u{7ec6}\u{8282}\u{3002}\r\n\r\n# \u{7b2c}\u{4e8c}\u{7ae0}\r\n\r\n\u{6536}\u{5c3e}\u{3002}\r\n";
        std::fs::write(&path.0, source).unwrap();
        let exact = ingest_atx_markdown(path.0.to_str().unwrap()).unwrap();
        assert_eq!(exact.source_kind, "markdown");
        assert_eq!(exact.source_encoding.as_deref(), Some("UTF-8"));
        assert_eq!(exact.chapters.len(), 2);
        assert_eq!(exact.chapters[0].title, "\u{7b2c}\u{4e00}\u{7ae0}");
        assert!(exact.chapters[0].blocks.iter().any(|b| b.level == Some(2) && b.text == "\u{5c0f}\u{8282}"));
        assert!(exact.chapters[0].blocks.iter().any(|b| b.text == "\u{7ec6}\u{8282}\u{3002}"));
        let legacy = crate::ingest_book(path.0.to_str().unwrap()).unwrap();
        assert_eq!(legacy.chapters.len(), 3);
        assert_eq!(std::fs::read(&path.0).unwrap(), source.as_bytes());
    }

    #[test]
    fn note_review_uses_same_real_atx_snapshot_and_returns_exact_normalized_markers() {
        let path = Fixture(std::env::temp_dir().join(format!("abf-studio-atx-notes-{}.md", std::process::id())));
        let source = "# Opening\r\n\r\nPlain text.\r\n\r\n# Notes\r\n\r\n\u{4e2d}\u{6587}\u{1f642} [^9] and [^2].\r\n\r\n[^2]: A known definition.\r\n";
        std::fs::write(&path.0, source).unwrap();
        let result = inspect_atx_markdown_notes(path.0.to_str().unwrap()).unwrap();
        assert_eq!(result.note_review.chapter_count, 2);
        assert_eq!(result.note_review.chapters[0].diagnostics.unresolved_reference_count, 0);
        let chapter = &result.note_review.chapters[1];
        assert_eq!(chapter.source_chapter_index, 1);
        assert_eq!(chapter.diagnostics.unresolved_reference_count, 1);
        assert_eq!(chapter.markers.as_slice(), &[Some("[^9]".into())]);
        let loc = &chapter.diagnostics.unresolved_locations[0];
        let text = &result.manuscript.chapters[1].blocks[loc.block_index].text;
        assert_eq!(loc.note_id, 9);
        assert_eq!(loc.normalized_block_utf8.unwrap().slice(text), Some("[^9]"));
        assert_eq!(loc.normalized_block_utf8.unwrap().start, 11);
        assert_eq!(std::fs::read(&path.0).unwrap(), source.as_bytes());
    }

    #[test]
    fn opted_in_note_relink_uses_one_owned_chapter_and_confirmation_cannot_replay() {
        use crate::atx_note_relink::NoteRelinkChoice;
        let path = Fixture(std::env::temp_dir().join(format!("abf-studio-atx-relink-{}.md", std::process::id())));
        let source = "# Chapter\r\n\r\n\u{4e2d}\u{1f642} First[^9], then second[^9].\r\n\r\nOriginal margin text.\r\n\r\n[^4]: Existing same-chapter note.\r\n";
        std::fs::write(&path.0, source).unwrap();
        let host = AtxNoteRelinkHost::default();
        let generation = host.begin_import().unwrap();
        let intake = inspect_atx_markdown_notes_for_relink(path.0.to_str().unwrap(), &host, generation).unwrap();
        assert_eq!(intake.note_review.relink_generation, Some(generation));
        let row = &intake.note_review.chapters[0];
        assert_eq!(row.relink_target_ids, [4]);
        let loc = &row.diagnostics.unresolved_locations[1];
        let current = &intake.manuscript.chapters[0];
        let choice = NoteRelinkChoice {
            source_chapter_index: 0, block_index: loc.block_index,
            normalized_block_utf8: loc.normalized_block_utf8.unwrap(),
            expected_marker: "[^9]".into(), unresolved_note_id: 9, target_note_id: 4,
        };
        let wrong = NoteRelinkChoice { expected_marker: "[^8]".into(), ..choice.clone() };
        assert!(host.preview(generation, wrong, current).is_err());
        let foreign = NoteRelinkChoice { source_chapter_index: 1, ..choice.clone() };
        assert!(host.preview(generation, foreign, current).is_err());
        let stale = host.preview(generation, choice.clone(), current).unwrap();
        assert!(host.confirm(generation, stale.preview_id + 1, current).is_err());
        let mut altered = current.clone();
        altered.blocks[2].text.push_str(" Unexpected change.");
        assert!(host.confirm(generation, stale.preview_id, &altered).is_err());
        assert!(host.confirm(generation, stale.preview_id, current).is_err());
        let valid = host.preview(generation, choice.clone(), current).unwrap();
        let accepted = host.confirm(generation, valid.preview_id, current).unwrap();
        assert_eq!(accepted.preview, valid);
        assert_eq!(accepted.after_text, "\u{4e2d}\u{1f642} First[^9], then second[^4].");
        assert!(host.confirm(generation, valid.preview_id, current).is_err());
        assert!(host.preview(generation, choice.clone(), current).is_err());
        assert_ne!(generation, host.begin_import().unwrap());
        assert!(host.preview(generation, choice, current).is_err());
        assert_eq!(std::fs::read(&path.0).unwrap(), source.as_bytes());
    }

    #[test]
    fn ordinal_review_shares_exact_strict_atx_snapshot_with_note_relink_intake() {
        let path = Fixture(std::env::temp_dir().join(format!("abf-studio-atx-ordinals-{}.md", std::process::id())));
        let source = concat!(
            "# 第３章 Opening\r\n\r\n正文📚 First[^9].\r\n\r\n",
            "[^4]: Existing same-chapter note.\r\n\r\n",
            "## 第99章 Subhead only\r\n\r\nDetails.\r\n\r\n",
            "# 第五章 Next\r\n\r\nSecond body.\r\n"
        );
        std::fs::write(&path.0, source).unwrap();
        let host = AtxNoteRelinkHost::default();
        let generation = host.begin_import().unwrap();
        let file = path.0.to_str().unwrap();
        let reviewed = inspect_atx_markdown_notes_and_ordinals_for_relink(file, &host, generation).unwrap();
        let wire = serde_json::to_value(reviewed).unwrap();
        assert_eq!(wire["manuscript"]["source_encoding"], "UTF-8");
        assert_eq!(wire["manuscript"]["chapters"].as_array().unwrap().len(), 2);
        assert_eq!(wire["manuscript"]["chapters"][1]["title"], "第五章 Next");
        assert_eq!(wire["note_review"]["relink_generation"], generation);
        assert_eq!(wire["note_review"]["chapters"][0]["relink_target_ids"], serde_json::json!([4]));
        assert_eq!(wire["ordinal_review"]["total"], 1);
        let heading = "# 第五章 Next";
        let start = source.find(heading).unwrap();
        assert_eq!(wire["ordinal_review"]["findings"], serde_json::json!([{
            "source_chapter_index": 1, "kind": "gap", "previous": 3, "current": 5,
            "source_utf8": {"start": start, "end": start + heading.len()}
        }]));
        assert_eq!(std::fs::read(&path.0).unwrap(), source.as_bytes());

        let invalid = [0xff, 0xfe, 0x48, 0];
        std::fs::write(&path.0, invalid).unwrap();
        assert!(inspect_atx_markdown_notes_and_ordinals_for_relink(file, &host, host.begin_import().unwrap()).is_err());
        assert_eq!(std::fs::read(&path.0).unwrap().as_slice(), &invalid);
    }

    #[test]
    fn rejects_wrong_format_and_unsupported_or_non_utf8_source_without_edits() {
        let path = Fixture(std::env::temp_dir().join(format!("abf-studio-atx-refuse-{}.md", std::process::id())));
        for source in [
            b"## Orphan\r\n# Chapter\r\n".to_vec(),
            b"# Chapter\r\n~~~\r\n## Code\r\n~~~\r\n".to_vec(),
            b"# Chapter\r\n    ## Code\r\n".to_vec(),
            b"No ATX chapter here.\r\n".to_vec(),
            vec![0xff, 0xfe, 0x48, 0],
        ] {
            std::fs::write(&path.0, &source).unwrap();
            assert!(ingest_atx_markdown(path.0.to_str().unwrap()).is_err());
            assert_eq!(std::fs::read(&path.0).unwrap(), source);
        }
        let txt = Fixture(path.0.with_extension("txt"));
        std::fs::write(&txt.0, "# Looks Markdown\r\n").unwrap();
        assert!(ingest_atx_markdown(txt.0.to_str().unwrap()).is_err());
    }
}
