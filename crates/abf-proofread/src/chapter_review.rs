//! Deterministic advisory for exact repeated prose chapter bodies.
//!
//! Locators refer to the supplied decoded AuthorSource, not original bytes of a
//! non-UTF-8 file. A repeated chapter can be intentional; this is never an edit.

use std::collections::{HashMap, HashSet};

use abf_ir::{text_fingerprint, AuthorSource, BlockKind, Book, Chapter, Span};
use serde::Serialize;

const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CHAPTERS: usize = 1024;
const MAX_BLOCKS_PER_CHAPTER: usize = 4096;
const MAX_FINDINGS: usize = 64;
const MIN_BODY_CHARACTERS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChapterReviewError {
    #[error("Source or chapter count exceeds the duplicate review budget.")]
    OutsideBudget,
    #[error("Chapter IDs or source spans are ambiguous.")]
    AmbiguousChapterMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChapterLocator {
    pub chapter_id: String,
    pub chapter_span: Span,
    pub body_span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExactChapterDuplicate {
    pub first: ChapterLocator,
    pub repeated: ChapterLocator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChapterDuplicateReview {
    pub author_source_blake3: String,
    pub checked_chapters: usize,
    pub unverified_or_outside_scope: usize,
    pub findings_total: usize,
    pub findings_truncated: bool,
    pub findings: Vec<ExactChapterDuplicate>,
}

pub(crate) fn heading_matches(chapter: &Chapter, heading: &str, authored: &str) -> bool {
    heading == chapter.title
        && !authored.contains(['\r', '\n'])
        && (authored.trim() == heading
            || authored
                .trim_start_matches(' ')
                .strip_prefix("# ")
                .is_some_and(|title| title.trim() == heading))
}

fn literal_body(source: &AuthorSource, chapter: &Chapter, span: Span) -> Option<(Span, usize)> {
    if chapter.blocks.len() > MAX_BLOCKS_PER_CHAPTER {
        return None;
    }

    let mut previous_end = span.start;
    let mut first_body = None;
    let mut paragraphs = 0;
    for (index, block) in chapter.blocks.iter().enumerate() {
        let at = block.span?;
        if at.is_empty() || at.start < previous_end || at.end > span.end {
            return None;
        }
        let gap = source.slice(Span::new(previous_end, at.start))?;
        if !gap.trim().is_empty() || (index > 0 && !gap.contains('\n')) {
            return None;
        }
        let literal = source.slice(at)?;
        previous_end = at.end;
        if index == 0 && matches!(block.kind, BlockKind::Heading { .. }) {
            if !heading_matches(chapter, &block.text, literal) {
                return None;
            }
            continue;
        }
        if block.kind != BlockKind::Paragraph || literal != block.text || literal.trim().is_empty()
        {
            return None;
        }
        paragraphs += 1;
        first_body.get_or_insert(at.start);
    }
    if paragraphs < 2
        || !source
            .slice(Span::new(previous_end, span.end))?
            .trim()
            .is_empty()
    {
        return None;
    }
    Some((Span::new(first_body?, previous_end), paragraphs))
}

/// Compare complete, directly verified prose bodies in chapter order. A single
/// leading heading may be omitted, but all body spans and whitespace must be
/// attributable to the same source snapshot. Unverified or small bodies are
/// withheld rather than treated as missing, similar, or equivalent.
pub fn review_duplicate_chapters(
    book: &Book,
    source: &AuthorSource,
) -> Result<ChapterDuplicateReview, ChapterReviewError> {
    if source.len() > MAX_SOURCE_BYTES || book.chapters.len() > MAX_CHAPTERS {
        return Err(ChapterReviewError::OutsideBudget);
    }

    let mut previous_end = 0;
    let mut seen_ids = HashSet::new();
    let mut bodies = HashMap::new();
    let mut report = ChapterDuplicateReview {
        author_source_blake3: text_fingerprint(source.as_str()),
        checked_chapters: 0,
        unverified_or_outside_scope: 0,
        findings_total: 0,
        findings_truncated: false,
        findings: Vec::new(),
    };

    for chapter in &book.chapters {
        if chapter.id.trim().is_empty()
            || chapter.id.len() > 128
            || chapter.id.chars().any(char::is_control)
            || !seen_ids.insert(chapter.id.as_str())
        {
            return Err(ChapterReviewError::AmbiguousChapterMap);
        }
        let Some(chapter_span) = chapter.span else {
            report.unverified_or_outside_scope += 1;
            continue;
        };
        if chapter_span.is_empty()
            || chapter_span.start < previous_end
            || source.slice(chapter_span).is_none()
        {
            return Err(ChapterReviewError::AmbiguousChapterMap);
        }
        previous_end = chapter_span.end;

        let Some((body_span, paragraphs)) = literal_body(source, chapter, chapter_span) else {
            report.unverified_or_outside_scope += 1;
            continue;
        };
        let body = source.slice(body_span).expect("verified body span");
        if body
            .chars()
            .filter(|character| !character.is_whitespace())
            .take(MIN_BODY_CHARACTERS)
            .count()
            < MIN_BODY_CHARACTERS
        {
            report.unverified_or_outside_scope += 1;
            continue;
        }
        report.checked_chapters += 1;
        let locator = ChapterLocator {
            chapter_id: chapter.id.clone(),
            chapter_span,
            body_span,
        };
        match bodies.entry((body, paragraphs)) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(locator);
            }
            std::collections::hash_map::Entry::Occupied(entry) => {
                report.findings_total += 1;
                if report.findings.len() < MAX_FINDINGS {
                    report.findings.push(ExactChapterDuplicate {
                        first: entry.get().clone(),
                        repeated: locator,
                    });
                }
            }
        }
    }
    report.findings_truncated = report.findings.len() < report.findings_total;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use abf_ir::{Block, BookMeta};

    use super::*;

    fn fixture(bodies: &[(&str, &str, &str)]) -> (Book, AuthorSource) {
        let mut text = String::new();
        let mut book = Book::new(BookMeta::default());
        for (index, (first, gap, second)) in bodies.iter().enumerate() {
            let start = text.len();
            let title = format!("Private heading {index}");
            text.push_str("# ");
            text.push_str(&title);
            let title_end = text.len();
            let mut chapter = Chapter::new(format!("ch{index:03}"), title.clone());
            chapter.push(Block::heading(1, title).with_span(Span::new(start, title_end)));
            text.push_str("\r\n\r\n");
            let first_start = text.len();
            text.push_str(first);
            chapter.push(Block::paragraph(*first).with_span(Span::new(first_start, text.len())));
            text.push_str(gap);
            let second_start = text.len();
            text.push_str(second);
            chapter.push(Block::paragraph(*second).with_span(Span::new(second_start, text.len())));
            text.push_str("\r\n\r\n");
            book.push(chapter.with_span(Span::new(start, text.len())));
        }
        (book, AuthorSource::new(text))
    }

    #[test]
    fn exact_original_body_duplicates_keep_order_and_neither_copy_nor_edit_the_text() {
        let first = format!("PRIVATE_BODY_{}。", "雨𠮷".repeat(40));
        let second = "夜".repeat(75);
        let same = (&*first, "\r\n\r\n", &*second);
        let (book, source) = fixture(&[same, (&first, "\r\n \r\n", &second), same, same]);
        let original = source.as_str().to_owned();
        let report = review_duplicate_chapters(&book, &source).unwrap();
        assert_eq!(report.checked_chapters, 4);
        assert_eq!(report.findings_total, 2);
        for (finding, id) in report.findings.iter().zip(["ch002", "ch003"]) {
            assert_eq!(finding.first.chapter_id, "ch000");
            assert_eq!(finding.repeated.chapter_id, id);
            assert_eq!(
                source.slice(finding.first.body_span),
                source.slice(finding.repeated.body_span)
            );
            assert_eq!(
                source.slice(finding.first.body_span),
                Some(format!("{first}\r\n\r\n{second}").as_str())
            );
        }
        assert_eq!(report.author_source_blake3, text_fingerprint(&original));
        let wire = serde_json::to_string(&report).unwrap();
        assert!(
            !wire.contains("PRIVATE_BODY")
                && !wire.contains("Private heading")
                && !wire.contains("replacement")
        );
        assert_eq!(source.as_str(), original);
    }

    #[test]
    fn holds_stale_missing_or_ambiguous_sources_and_short_refrains() {
        let first = "甲".repeat(70);
        let second = "乙".repeat(70);
        let same = (&*first, "\n\n", &*second);
        let (mut book, source) = fixture(&[same, same, ("短句", "\n\n", "短句"), same]);
        book.chapters[1].blocks[1].text = "Different IR text".into();
        book.chapters[3].blocks[2].span = None;
        let report = review_duplicate_chapters(&book, &source).unwrap();
        assert_eq!(report.checked_chapters, 1);
        assert_eq!(report.unverified_or_outside_scope, 3);
        assert!(report.findings.is_empty());

        let id = book.chapters[1].id.clone();
        book.chapters[1].id = book.chapters[0].id.clone();
        assert_eq!(
            review_duplicate_chapters(&book, &source),
            Err(ChapterReviewError::AmbiguousChapterMap)
        );
        book.chapters[1].id = id;
        book.chapters[1].span = book.chapters[0].span;
        assert_eq!(
            review_duplicate_chapters(&book, &source),
            Err(ChapterReviewError::AmbiguousChapterMap)
        );
    }

    #[test]
    fn bounds_locations_without_hiding_total_number_of_duplicate_occurrences() {
        let first = "晨".repeat(70);
        let second = "风".repeat(70);
        let (book, source) = fixture(&vec![(&*first, "\n\n", &*second); MAX_FINDINGS + 2]);
        let report = review_duplicate_chapters(&book, &source).unwrap();
        assert_eq!(report.findings_total, MAX_FINDINGS + 1);
        assert_eq!(report.findings.len(), MAX_FINDINGS);
        assert!(report.findings_truncated);
        assert_eq!(report.findings.last().unwrap().repeated.chapter_id, "ch064");
    }
}
