//! Project a bounded set of offline review findings into exact original source bytes.
use crate::{scan_offline_review, OfflineReviewItem, OfflineReviewRule};
use abf_ir::{content_fingerprint, Book, Span};
use serde::Serialize;
use std::collections::BTreeMap;

const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnmappedReason {
    MissingBlockSpan,
    InvalidSourceBlockSpan,
    SourceTextDiffers,
    InvalidReviewAnchor,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SourceReviewFinding {
    pub rule: OfflineReviewRule,
    pub chapter_index: usize,
    pub block_index: usize,
    /// Zero-based half-open UTF-8 byte coordinates in the exact source snapshot.
    pub source_span: Span,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SourceReviewPacket {
    pub source_blake3: String,
    pub source_bytes: usize,
    pub review_findings_total: usize,
    pub retained_for_projection: usize,
    pub original_review_coverage_limited: bool,
    pub retained_findings_truncated: bool,
    pub findings: Vec<SourceReviewFinding>,
    pub unmappable: BTreeMap<UnmappedReason, usize>,
}

fn trim_edge(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn map_item(source: &str, book: &Book, item: &OfflineReviewItem) -> Result<Span, UnmappedReason> {
    let block = book.chapters.get(item.chapter_index)
        .filter(|ch| ch.id == item.chapter_id)
        .and_then(|ch| ch.blocks.get(item.block_index))
        .ok_or(UnmappedReason::InvalidReviewAnchor)?;
    let text = &block.text;
    if item.span.is_empty() || item.span.slice(text).is_none()
        || item.block_blake3 != content_fingerprint(text.as_bytes()) {
        return Err(UnmappedReason::InvalidReviewAnchor);
    }
    let raw_span = block.span.ok_or(UnmappedReason::MissingBlockSpan)?;
    let raw = raw_span.slice(source).filter(|s| !s.is_empty()).ok_or(UnmappedReason::InvalidSourceBlockSpan)?;
    let left_trimmed = raw.trim_start_matches(trim_edge);
    if left_trimmed.trim_end_matches(trim_edge).as_bytes() != text.as_bytes() {
        return Err(UnmappedReason::SourceTextDiffers);
    }
    let start = raw_span.start + (raw.len() - left_trimmed.len());
    let mapped = Span::new(start + item.span.start, start + item.span.end);
    if mapped.slice(source) != item.span.slice(text) {
        return Err(UnmappedReason::InvalidReviewAnchor);
    }
    Ok(mapped)
}

/// The caller supplies the same source snapshot used to reconstruct `book` and
/// its expected fingerprint, not an arbitrary derived edition. Every promoted
/// anchor independently verifies the entire source block (edge whitespace only)
/// and review coordinates. Unprojectable findings remain counted but unlocated.
pub fn project_offline_review_to_source(
    source: &str,
    expected_source_blake3: &str,
    book: &Book,
    protected_source_spans: &[Span],
) -> Result<SourceReviewPacket, &'static str> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("source snapshot exceeds projection byte budget");
    }
    let source_blake3 = content_fingerprint(source.as_bytes());
    if source_blake3 != expected_source_blake3 {
        return Err("source snapshot fingerprint is stale or incorrect");
    }
    let review = scan_offline_review(book, protected_source_spans);
    let mut findings = Vec::new();
    let mut unmappable = BTreeMap::new();
    for item in &review.items {
        match map_item(source, book, item) {
            Ok(source_span) => findings.push(SourceReviewFinding {
                rule: item.rule,
                chapter_index: item.chapter_index,
                block_index: item.block_index,
                source_span,
            }),
            Err(reason) => { *unmappable.entry(reason).or_default() += 1; }
        }
    }
    Ok(SourceReviewPacket {
        source_blake3,
        source_bytes: source.len(),
        review_findings_total: review.total,
        retained_for_projection: review.items.len(),
        original_review_coverage_limited: review.coverage_limited,
        retained_findings_truncated: review.items_truncated,
        findings, unmappable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    const BODY: &str = "\u{4e2d}\u{6587}\u{2026}\u{2026}...\u{6b63}\u{6587}";
    fn book(blocks: Vec<Block>) -> Book {
        let mut book = Book::new(BookMeta { title: "Not in review packet".into(), ..Default::default() });
        let mut ch = Chapter::new("not-exported-id", "Another secret title");
        ch.blocks = blocks;
        book.push(ch);
        book
    }

    #[test]
    fn projects_cjk_crlf_bytes_after_only_edges_and_redacts_body_and_ids() {
        let source = format!("# Heading\r\n\r\n   {BODY}\t \r\n");
        let start = source.find("   ").unwrap();
        let mut block = Block::paragraph(BODY);
        block.span = Some(Span::new(start, source.len()));
        let book = book(vec![block]);
        let digest = content_fingerprint(source.as_bytes());
        let packet = project_offline_review_to_source(&source, &digest, &book, &[]).unwrap();
        let f = packet.findings.iter().find(|f| f.rule == OfflineReviewRule::MixedEllipsisCandidate).unwrap();
        assert_eq!(f.source_span.slice(&source), Some("\u{2026}\u{2026}..."));
        assert_eq!(f.source_span.start, source.find('\u{2026}').unwrap());
        assert_eq!(f.source_span.end, source.find("\u{6b63}").unwrap());
        assert_eq!(packet.source_blake3, digest);
        assert!(packet.unmappable.is_empty());
        assert_eq!(packet, project_offline_review_to_source(&source, &digest, &book, &[]).unwrap());
        assert_eq!(book.chapters[0].blocks[0].text, BODY);
        let json = serde_json::to_string(&packet).unwrap();
        assert!(!json.contains("Heading") && !json.contains(BODY) && !json.contains("not-exported-id"));
        let protected = project_offline_review_to_source(&source, &digest, &book, &[Span::new(start, source.len())]).unwrap();
        assert!(protected.findings.is_empty());
    }

    #[test]
    fn refuses_stale_source_and_does_not_guess_joined_normalized_or_missing_spans() {
        let joined = format!("{BODY}\r\n continuation");
        let decomposed = format!("{BODY} e\u{301}");
        let source = format!("{joined}\r\n{decomposed}");
        let make = |text: &str, span| {
            let mut b = Block::paragraph(text);
            b.span = span;
            b
        };
        let book = book(vec![
            make(&format!("{BODY} continuation"), Some(Span::new(0, joined.len()))),
            make(&format!("{BODY} \u{e9}"), Some(Span::new(joined.len() + 2, source.len()))),
            make(BODY, Some(Span::new(1, BODY.len()))), // interior of first UTF-8 scalar
            make(BODY, None),
        ]);
        let digest = content_fingerprint(source.as_bytes());
        assert!(project_offline_review_to_source(&format!("{source}."), &digest, &book, &[])
            .unwrap_err().contains("stale"));
        let packet = project_offline_review_to_source(&source, &digest, &book, &[]).unwrap();
        assert!(packet.findings.is_empty());
        let base = scan_offline_review(&book, &[]);
        assert_eq!(base.items.iter().filter(|f| f.rule == OfflineReviewRule::MixedEllipsisCandidate).count(), 4);
        let per_block = |index| base.items.iter().filter(|f| f.block_index == index).count();
        assert_eq!(packet.unmappable[&UnmappedReason::SourceTextDiffers], per_block(0) + per_block(1));
        assert_eq!(packet.unmappable[&UnmappedReason::InvalidSourceBlockSpan], per_block(2));
        assert_eq!(packet.unmappable[&UnmappedReason::MissingBlockSpan], per_block(3));
        assert_eq!(packet.retained_for_projection, base.items.len());
    }
}