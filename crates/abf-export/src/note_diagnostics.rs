//! Observations from the existing chapter note renderer, not a note rewrite.
use super::{block_with_notes, chapter_note_plan, noteref_re, parse_note};
use abf_ir::{Chapter, Span};
use abf_layout::{classify, BlockClass, LayoutSettings};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_CHAPTER_BYTES: usize = 2 * 1024 * 1024;
const MAX_BLOCK_BYTES: usize = 32 * 1024;
const MAX_CHAPTER_BLOCKS: usize = 4096;
const MAX_IDS: usize = 128;
const MAX_LOCATIONS: usize = 64;

#[derive(Debug, Default, Serialize)]
pub struct CanonicalNoteDiagnostics {
    pub scope: &'static str,
    pub definition_ids: Vec<u32>,
    pub definition_count: usize,
    pub reference_count: usize,
    pub unresolved_reference_ids: BTreeSet<u32>,
    pub unresolved_reference_count: usize,
    pub unresolved_locations: Vec<UnresolvedNoteLocation>,
    pub coverage_limited: bool,
    pub ids_truncated: bool,
    pub locations_truncated: bool,
    /// Nonempty explicitly numbered definitions after the first use of the same ID.
    pub duplicate_explicit_definition_count: usize,
    pub duplicate_explicit_definition_locations: Vec<DuplicateNoteDefinitionLocation>,
    pub duplicate_definition_locations_truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct UnresolvedNoteLocation {
    /// Zero-based index in the normalized chapter before renderer selection.
    pub block_index: usize,
    pub note_id: u32,
    /// Literal UTF-8 token in the normalized block, never original EPUB XML coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized_block_utf8: Option<Span>,
}

#[derive(Debug, Serialize)]
pub struct DuplicateNoteDefinitionLocation {
    pub first_block_index: usize,
    pub block_index: usize,
    pub note_id: u32,
    /// Literal author token in the normalized duplicate definition block.
    pub normalized_block_utf8: Span,
}

fn tokens(s: &str) -> impl Iterator<Item = (u32, Span)> + '_ {
    noteref_re().captures_iter(s).filter_map(|capture| {
        let id = capture[1].parse::<u32>().ok()?;
        let token = capture.get(0)?;
        Some((id, Span::new(token.start(), token.end())))
    })
}

/// Count numeric body tokens exactly where the canonical chapter renderer
/// attempts note resolution. Flattened external XHTML link text and note-body
/// annotations are outside this normalized-body diagnostic.
pub fn inspect_chapter_note_links(chapter: &Chapter, settings: &LayoutSettings) -> CanonicalNoteDiagnostics {
    let mut report = CanonicalNoteDiagnostics {
        scope: "Canonical EPUB body numeric note markers, not original XHTML links, plain labels, or note-body links; no corrections applied.",
        ..Default::default()
    };
    if chapter.blocks.len() > MAX_CHAPTER_BLOCKS
        || chapter.blocks.iter().fold(0usize, |size, block| size.saturating_add(block.text.len())) > MAX_CHAPTER_BYTES
    {
        report.coverage_limited = true;
        return report;
    }

    let mut first_explicit = BTreeMap::new();
    for (block_index, block) in chapter.blocks.iter().enumerate() {
        if !block.text.starts_with("[^") {
            continue;
        }
        let (Some(note_id), body) = parse_note(&block.text) else {
            continue;
        };
        if body.trim().is_empty() {
            continue;
        }
        if let Some(&first_block_index) = first_explicit.get(&note_id) {
            report.duplicate_explicit_definition_count += 1;
            if report.duplicate_explicit_definition_locations.len() < MAX_LOCATIONS {
                let Some(marker) = noteref_re().find(&block.text) else {
                    continue;
                };
                report.duplicate_explicit_definition_locations.push(DuplicateNoteDefinitionLocation {
                    first_block_index,
                    block_index,
                    note_id,
                    normalized_block_utf8: Span::new(marker.start(), marker.end()),
                });
            } else {
                report.duplicate_definition_locations_truncated = true;
            }
        } else {
            first_explicit.insert(note_id, block_index);
        }
    }

    let plan = chapter_note_plan(chapter, settings);
    report.definition_count = plan.assigned.len();
    report.definition_ids = plan.assigned.iter().take(MAX_IDS).copied().collect();
    report.ids_truncated = report.definition_count > report.definition_ids.len();
    for (block_index, block) in plan.body_blocks {
        if !block.text.contains("[^") { continue; }
        if block.text.len() > MAX_BLOCK_BYTES {
            report.coverage_limited = true;
            continue;
        }
        let mut rendered = Vec::new();
        let _ = block_with_notes(block, settings, &mut |text| {
            rendered.extend(tokens(text).map(|(id, _)| id));
            String::new()
        });
        if rendered.is_empty() { continue; }

        let mut source = match classify(block, settings) {
            BlockClass::Paragraph | BlockClass::Quote | BlockClass::Heading { .. } =>
                Some(tokens(&block.text).collect::<Vec<_>>()),
            _ => None,
        };
        if source.as_ref().is_some_and(|raw| !raw.iter().map(|(id, _)| *id).eq(rendered.iter().copied())) {
            source = None;
        }
        report.reference_count += rendered.len();
        for (index, id) in rendered.into_iter().enumerate() {
            if plan.assigned.contains(&id) { continue; }
            report.unresolved_reference_count += 1;
            if report.unresolved_reference_ids.len() < MAX_IDS {
                report.unresolved_reference_ids.insert(id);
            } else if !report.unresolved_reference_ids.contains(&id) {
                report.ids_truncated = true;
            }
            if report.unresolved_locations.len() < MAX_LOCATIONS {
                report.unresolved_locations.push(UnresolvedNoteLocation {
                    block_index, note_id: id,
                    normalized_block_utf8: source.as_ref().and_then(|raw| raw.get(index)).map(|(_, span)| *span),
                });
            } else {
                report.locations_truncated = true;
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BlockKind, Book, BookMeta};

    #[test]
    fn reports_literal_unresolved_refs_and_matches_emitted_body_links() {
        let settings = LayoutSettings::default();
        let mut chapter = Chapter::new("demo", "Chapter");
        let body = "\u{4e2d} <raw & context> unresolved[^9] and again[^9], resolved[^2] and auto[^3].";
        chapter.push(Block::paragraph(body));
        chapter.push(Block::paragraph("[^2] A legacy explicit definition."));
        chapter.push(Block::paragraph("[^2]: A duplicate assigned to the first available ID."));
        chapter.push(Block::paragraph("\u{6ce8}\u{ff1a}Implicit assigned note."));
        chapter.push(Block { kind: BlockKind::Separator, ..Block::paragraph("Unvisited [^77]") });
        chapter.push(Block::paragraph("Flattened external source label 9."));
        let report = inspect_chapter_note_links(&chapter, &settings);
        assert_eq!(report.definition_ids, [1, 2, 3]);
        assert_eq!(report.reference_count, 4);
        assert_eq!(report.unresolved_reference_ids, BTreeSet::from([9]));
        assert_eq!(report.unresolved_reference_count, 2);
        for (i, location) in report.unresolved_locations.iter().enumerate() {
            assert_eq!(location.block_index, 0);
            assert_eq!(location.note_id, 9);
            let span = location.normalized_block_utf8.unwrap();
            assert_eq!(span.slice(body), Some("[^9]"));
            assert_eq!(span.start, body.match_indices("[^9]").nth(i).unwrap().0);
        }
        let mut book = Book::new(BookMeta::default());
        book.push(chapter);
        let rendered = crate::html::render_chapters(&book, &settings, "fixture", "en");
        let html = &rendered[0].content;
        assert_eq!(html.matches("role=\"doc-noteref\"").count(), 2);
        assert!(html.contains("href=\"#fn-ch0-2\"") && html.contains("href=\"#fn-ch0-3\""));
        assert!(!html.contains("href=\"#fn-ch0-9\""));
        assert_eq!(html.matches("[^9]").count(), 2);
        assert!(!report.coverage_limited && !report.locations_truncated);
    }

    #[test]
    fn bounds_output_without_conflating_incomplete_coverage_with_no_findings() {
        let mut chapter = Chapter::new("demo", "Chapter");
        chapter.push(Block::paragraph("Body [^7]. ".repeat(MAX_LOCATIONS + 4)));
        chapter.push(Block::paragraph(format!("{} body [^99].", "x".repeat(MAX_BLOCK_BYTES))));
        let report = inspect_chapter_note_links(&chapter, &LayoutSettings::default());
        assert_eq!(report.unresolved_locations.len(), MAX_LOCATIONS);
        assert_eq!(report.unresolved_reference_count, MAX_LOCATIONS + 4);
        assert!(report.locations_truncated && report.coverage_limited);
        assert!(!report.unresolved_reference_ids.contains(&99));
    }

    #[test]
    fn notes_reassigned_by_renderer_retain_the_duplicate_author_location() {
        let settings = LayoutSettings::default();
        let mut chapter = Chapter::new("demo", "Chapter");
        chapter.push(Block::paragraph("Body reference [^4]."));
        chapter.push(Block::paragraph("[^4]:"));
        chapter.push(Block::paragraph("[^4]: First author definition."));
        chapter.push(Block::paragraph("注：Implicit definition."));
        chapter.push(Block::paragraph("[^04] Second author definition."));
        chapter.push(Block::paragraph("[^4]：Third author definition."));
        let original = chapter.clone();

        let report = inspect_chapter_note_links(&chapter, &settings);
        assert_eq!(report.duplicate_explicit_definition_count, 2);
        let locations = &report.duplicate_explicit_definition_locations;
        assert_eq!(locations.len(), 2);
        assert_eq!((locations[0].first_block_index, locations[0].block_index, locations[0].note_id), (2, 4, 4));
        assert_eq!((locations[1].first_block_index, locations[1].block_index, locations[1].note_id), (2, 5, 4));
        for (location, token) in locations.iter().zip(["[^04]", "[^4]"]) {
            assert_eq!(location.normalized_block_utf8.slice(&chapter.blocks[location.block_index].text), Some(token));
        }
        assert_eq!(report.unresolved_reference_count, 0);
        assert!(!report.duplicate_definition_locations_truncated);
        assert_eq!(chapter, original);
        let mut book = Book::new(BookMeta::default());
        book.push(chapter);
        let html = &crate::html::render_chapters(&book, &settings, "fixture", "en")[0].content;
        assert!(html.contains("href=\"#fn-ch0-4\""));
        assert!(html.contains("id=\"fn-ch0-4\"><span class=\"abf-footnote-num\">[4]</span> First author definition."));
        assert!(html.contains("id=\"fn-ch0-2\"><span class=\"abf-footnote-num\">[2]</span> Second author definition."));
        assert_eq!(html.matches("id=\"fn-ch0-4\"").count(), 1);
    }

    #[test]
    fn duplicate_definition_locations_cap_does_not_hide_the_full_count() {
        let mut chapter = Chapter::new("bounded", "Chapter");
        for _ in 0..MAX_LOCATIONS + 4 {
            chapter.push(Block::paragraph("[^4]: Author definition."));
        }
        let report = inspect_chapter_note_links(&chapter, &LayoutSettings::default());
        assert_eq!(report.duplicate_explicit_definition_count, MAX_LOCATIONS + 3);
        assert_eq!(report.duplicate_explicit_definition_locations.len(), MAX_LOCATIONS);
        assert!(report.duplicate_definition_locations_truncated);
        assert!(!report.coverage_limited);
        assert!(!report.locations_truncated);
    }
}
