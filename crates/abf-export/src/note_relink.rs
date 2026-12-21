//! Pure, opt-in candidate for one existing numeric note marker. No edits applied.
use super::{chapter_note_plan, note_diagnostics::inspect_chapter_note_links, noteref_re, parse_note};
use abf_ir::{content_fingerprint, BlockKind, Chapter, Span};
use abf_layout::{classify, BlockClass, LayoutSettings};
use std::collections::BTreeSet;

const MAX_BLOCKS: usize = 128;
const MAX_CHAPTER_BYTES: usize = 64 * 1024;
const MAX_BLOCK_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteRelinkHold {
    CoverageLimit,
    AmbiguousDefinitions,
    StaleChapter,
    SourceNotEligible,
    TargetNotEligible,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EligibleNoteRelink {
    pub chapter_blake3: String,
    pub target_note_ids: Vec<u32>,
}

#[derive(Debug)]
pub struct ExactNoteRelinkRequest<'a> {
    pub expected_chapter_blake3: &'a str,
    pub block_index: usize,
    /// Half-open UTF-8 span in the unchanged extracted chapter block.
    pub normalized_block_utf8: Span,
    pub expected_marker: &'a str,
    pub unresolved_note_id: u32,
    pub selected_target_note_id: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ExactNoteRelinkCandidate {
    pub chapter_blake3: String,
    pub block_index: usize,
    pub normalized_block_utf8: Span,
    pub old_marker: String,
    pub replacement_marker: String,
    pub block_after_blake3: String,
}

fn bytes_field(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn span_field(out: &mut Vec<u8>, value: Option<Span>) {
    out.push(u8::from(value.is_some()));
    if let Some(span) = value {
        out.extend_from_slice(&(span.start as u64).to_le_bytes());
        out.extend_from_slice(&(span.end as u64).to_le_bytes());
    }
}

fn fingerprint(chapter: &Chapter) -> Result<String, NoteRelinkHold> {
    if chapter.id.trim().is_empty() || chapter.blocks.len() > MAX_BLOCKS {
        return Err(NoteRelinkHold::CoverageLimit);
    }
    let mut size = chapter.id.len().saturating_add(chapter.title.len());
    if size > MAX_CHAPTER_BYTES { return Err(NoteRelinkHold::CoverageLimit); }
    for block in &chapter.blocks {
        let bytes = block.text.len().saturating_add(block.translation.as_ref().map_or(0, String::len));
        size = size.saturating_add(bytes);
        if bytes > MAX_BLOCK_BYTES || size > MAX_CHAPTER_BYTES { return Err(NoteRelinkHold::CoverageLimit); }
    }
    let mut packed = Vec::with_capacity(size + 4096);
    packed.extend_from_slice(b"abf-note-relink-chapter-v1\0");
    bytes_field(&mut packed, &chapter.id);
    bytes_field(&mut packed, &chapter.title);
    span_field(&mut packed, chapter.span);
    packed.extend_from_slice(&(chapter.blocks.len() as u64).to_le_bytes());
    for block in &chapter.blocks {
        let (kind, level) = match block.kind {
            BlockKind::Heading { level } => (0, level),
            BlockKind::Paragraph => (1, 0),
            BlockKind::Quote => (2, 0),
            BlockKind::Separator => (3, 0),
            BlockKind::Verse => (4, 0),
            BlockKind::Dialogue => (5, 0),
            BlockKind::StageDirection => (6, 0),
            BlockKind::Exercise => (7, 0),
            BlockKind::KnowledgeBox => (8, 0),
            BlockKind::Sidebar => (9, 0),
        };
        packed.extend_from_slice(&[kind, level]);
        span_field(&mut packed, block.span);
        bytes_field(&mut packed, &block.text);
        packed.push(u8::from(block.translation.is_some()));
        if let Some(text) = &block.translation { bytes_field(&mut packed, text); }
    }
    Ok(content_fingerprint(&packed))
}

/// This scope admits only nonempty, unique, explicit colon definitions. The
/// canonical renderer can also number implicit or duplicate notes; that more
/// permissive behavior is intentionally not an author-edit target.
pub fn eligible_note_relink_targets(
    chapter: &Chapter,
    settings: &LayoutSettings,
) -> Result<EligibleNoteRelink, NoteRelinkHold> {
    let chapter_blake3 = fingerprint(chapter)?;
    let mut explicit = BTreeSet::new();
    for block in &chapter.blocks {
        let (id, body) = parse_note(&block.text);
        let first = noteref_re().find(&block.text).filter(|m| m.start() == 0);
        if let (Some(id), Some(marker)) = (id, first.as_ref()) {
            if id == 0 || body.trim().is_empty() || block.kind != BlockKind::Paragraph
                || !block.text[marker.end()..].starts_with([':', '\u{ff1a}'])
                || !explicit.insert(id) {
                return Err(NoteRelinkHold::AmbiguousDefinitions);
            }
        } else if first.is_some() || matches!(classify(block, settings), BlockClass::Special)
            || noteref_re().find(block.text.trim_start()).is_some_and(|m| m.start() == 0)
        {
            return Err(NoteRelinkHold::AmbiguousDefinitions);
        }
    }
    if chapter_note_plan(chapter, settings).assigned != explicit {
        return Err(NoteRelinkHold::AmbiguousDefinitions);
    }
    Ok(EligibleNoteRelink { chapter_blake3, target_note_ids: explicit.into_iter().collect() })
}

/// Re-run the exact canonical note analysis against the unchanged snapshot;
/// return only one replacement marker and the expected result fingerprint.
pub fn prepare_exact_note_relink(
    chapter: &Chapter,
    settings: &LayoutSettings,
    request: &ExactNoteRelinkRequest<'_>,
) -> Result<ExactNoteRelinkCandidate, NoteRelinkHold> {
    let current = eligible_note_relink_targets(chapter, settings)?;
    if current.chapter_blake3 != request.expected_chapter_blake3 { return Err(NoteRelinkHold::StaleChapter); }
    if !current.target_note_ids.contains(&request.selected_target_note_id) {
        return Err(NoteRelinkHold::TargetNotEligible);
    }
    let block = chapter.blocks.get(request.block_index).ok_or(NoteRelinkHold::SourceNotEligible)?;
    if block.kind != BlockKind::Paragraph || block.translation.is_some()
        || !matches!(classify(block, settings), BlockClass::Paragraph)
        || request.expected_marker.len() > 32
        || request.normalized_block_utf8.slice(&block.text) != Some(request.expected_marker) {
        return Err(NoteRelinkHold::SourceNotEligible);
    }
    let observations = inspect_chapter_note_links(chapter, settings);
    if observations.coverage_limited || observations.locations_truncated {
        return Err(NoteRelinkHold::CoverageLimit);
    }
    if !observations.unresolved_locations.iter().any(|item| {
        item.block_index == request.block_index && item.note_id == request.unresolved_note_id
            && item.normalized_block_utf8 == Some(request.normalized_block_utf8)
    }) {
        return Err(NoteRelinkHold::SourceNotEligible);
    }
    let replacement_marker = format!("[^{}]", request.selected_target_note_id);
    let mut after = block.text.clone();
    let span = request.normalized_block_utf8;
    after.replace_range(span.start..span.end, &replacement_marker);
    Ok(ExactNoteRelinkCandidate {
        chapter_blake3: current.chapter_blake3, block_index: request.block_index,
        normalized_block_utf8: span, old_marker: request.expected_marker.into(),
        replacement_marker, block_after_blake3: content_fingerprint(after.as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, Book, BookMeta};

    fn chapter() -> Chapter {
        let mut chapter = Chapter::new("source-stable-id", "Synthetic chapter");
        chapter.push(Block::paragraph("\u{4e2d}\u{6587}\u{1f642} first[^9], and second[^9]."));
        chapter.push(Block::paragraph("Keep this body block byte-for-byte."));
        chapter.push(Block::paragraph("[^4]: Manually selected local definition."));
        chapter
    }

    #[test]
    fn one_exact_occurrence_yields_real_rendered_link_without_touching_other_text() {
        let settings = LayoutSettings::default();
        let original = chapter();
        let body = &original.blocks[0].text;
        let offset = body.match_indices("[^9]").nth(1).unwrap().0;
        let span = Span::new(offset, offset + 4);
        let eligible = eligible_note_relink_targets(&original, &settings).unwrap();
        assert_eq!(eligible.target_note_ids, [4]);
        let request = ExactNoteRelinkRequest {
            expected_chapter_blake3: &eligible.chapter_blake3, block_index: 0,
            normalized_block_utf8: span, expected_marker: "[^9]",
            unresolved_note_id: 9, selected_target_note_id: 4,
        };
        let candidate = prepare_exact_note_relink(&original, &settings, &request).unwrap();
        assert_eq!(candidate.old_marker, "[^9]");
        assert_eq!(candidate.normalized_block_utf8.slice(body), Some("[^9]"));
        assert_eq!(candidate.replacement_marker, "[^4]");
        assert_eq!(original, chapter());

        // Simulate a later explicit accepted copy. The candidate API never applies it.
        let mut reviewed = original.clone();
        reviewed.blocks[0].text.replace_range(span.start..span.end, &candidate.replacement_marker);
        assert_eq!(&reviewed.blocks[0].text[..span.start], &body[..span.start]);
        assert_eq!(&reviewed.blocks[0].text[span.start + candidate.replacement_marker.len()..], &body[span.end..]);
        assert_eq!(&reviewed.blocks[1..], &original.blocks[1..]);
        assert_eq!(reviewed.id, original.id);
        assert_eq!(candidate.block_after_blake3, content_fingerprint(reviewed.blocks[0].text.as_bytes()));

        let render = |chapter| {
            let mut book = Book::new(BookMeta::default());
            book.push(chapter);
            crate::html::render_chapters(&book, &settings, "fixture", "en").remove(0).content
        };
        let before = render(original.clone());
        let after = render(reviewed);
        assert_eq!(before.matches("[^9]").count(), 2);
        assert!(!before.contains("href=\"#fn-ch0-4\""));
        assert_eq!(after.matches("[^9]").count(), 1);
        assert_eq!(after.matches("href=\"#fn-ch0-4\"").count(), 1);
        assert!(after.contains("href=\"#ref-ch0-4\""));
        assert!(after.contains("Manually selected local definition."));
        assert_eq!(original, chapter());
    }

    #[test]
    fn rejects_stale_ambiguous_cross_chapter_and_nonliteral_candidates() {
        let settings = LayoutSettings::default();
        let original = chapter();
        let eligible = eligible_note_relink_targets(&original, &settings).unwrap();
        let offset = original.blocks[0].text.find("[^9]").unwrap();
        let req = |fingerprint, span, expected_marker, target| ExactNoteRelinkRequest {
            expected_chapter_blake3: fingerprint, block_index: 0, normalized_block_utf8: span,
            expected_marker, unresolved_note_id: 9, selected_target_note_id: target,
        };
        let valid = Span::new(offset, offset + 4);
        let mut stale = original.clone();
        stale.blocks[1].text.push_str(" Changed.");
        assert_eq!(prepare_exact_note_relink(&stale, &settings, &req(&eligible.chapter_blake3, valid, "[^9]", 4)),
            Err(NoteRelinkHold::StaleChapter));
        assert_eq!(prepare_exact_note_relink(&original, &settings, &req(&eligible.chapter_blake3, Span::new(1, 5), "[^9]", 4)),
            Err(NoteRelinkHold::SourceNotEligible));
        assert_eq!(prepare_exact_note_relink(&original, &settings, &req(&eligible.chapter_blake3, valid, "[^8]", 4)),
            Err(NoteRelinkHold::SourceNotEligible));
        let mut other = Chapter::new("other", "Another chapter");
        other.push(Block::paragraph("[^7]: Exists only elsewhere."));
        assert_eq!(eligible_note_relink_targets(&other, &settings).unwrap().target_note_ids, [7]);
        assert_eq!(prepare_exact_note_relink(&original, &settings, &req(&eligible.chapter_blake3, valid, "[^9]", 7)),
            Err(NoteRelinkHold::TargetNotEligible));

        for ambiguous in ["[^4]: Duplicate.", "[^5] Legacy.", "[^6]:", "\u{6ce8}\u{ff1a}Implicit.", " [^2]: Not canonical leading syntax."] {
            let mut chapter = original.clone();
            chapter.push(Block::paragraph(ambiguous));
            assert_eq!(eligible_note_relink_targets(&chapter, &settings), Err(NoteRelinkHold::AmbiguousDefinitions));
        }
        let mut too_big = original.clone();
        too_big.push(Block::paragraph("x".repeat(MAX_BLOCK_BYTES + 1)));
        assert_eq!(eligible_note_relink_targets(&too_big, &settings), Err(NoteRelinkHold::CoverageLimit));
    }
}
