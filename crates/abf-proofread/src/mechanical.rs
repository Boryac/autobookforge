//! A conservative, no-model mechanical pass for a derived edition only.
use abf_ir::{content_fingerprint, Block, BlockKind, Book, Span};
use serde::Serialize;
use unicode_normalization::{char::canonical_combining_class, is_nfc, UnicodeNormalization};

const MAX_BLOCK_BYTES: usize = 16 * 1024;
const MAX_SCANNED_BYTES: usize = 32 * 1024 * 1024;
const MAX_CHANGES: usize = 2048;
const MAX_CHAPTER_ID_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicalRule {
    CanonicalNfc,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MechanicalChange {
    pub rule: MechanicalRule,
    pub chapter_id: String,
    pub chapter_index: usize,
    pub block_index: usize,
    /// Block-relative UTF-8 ranges; all offsets describe the body text only.
    pub before: Span,
    pub after: Span,
    /// BLAKE3 of the entire before/after body block, not authoring paths.
    pub before_blake3: String,
    pub after_blake3: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct MechanicalAudit {
    pub changes: Vec<MechanicalChange>,
    /// Paragraphs not examined because the block, scan or audit budget was reached.
    pub skipped_at_limit: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MechanicalEdition {
    pub book: Book,
    pub audit: MechanicalAudit,
}

/// Apply only canonical Unicode composition in ordinary body paragraphs.
/// Caller-provided protected ranges use the input Book's original source spans.
/// If these are supplied but a block has no source span, skip it conservatively.
pub fn derive_mechanical_edition(book: &Book, protected_source_spans: &[Span]) -> MechanicalEdition {
    let mut derived = book.clone();
    let mut audit = MechanicalAudit::default();
    let mut budget = MAX_SCANNED_BYTES;
    for (ci, chapter) in derived.chapters.iter_mut().enumerate() {
        for (bi, block) in chapter.blocks.iter_mut().enumerate() {
            if block.kind != BlockKind::Paragraph || is_protected(block, protected_source_spans) {
                continue;
            }
            let text = &block.text;
            if text.len() > MAX_BLOCK_BYTES || text.len() > budget
                || chapter.id.len() > MAX_CHAPTER_ID_BYTES || audit.changes.len() == MAX_CHANGES
            {
                audit.skipped_at_limit += 1;
                continue;
            }
            budget -= text.len();
            if !eligible(text) || is_nfc(text) { continue; }
            let normalized: String = text.nfc().collect();
            // Sanity bound against disproportionate normalization expansion.
            if normalized.len() > MAX_BLOCK_BYTES {
                audit.skipped_at_limit += 1;
                continue;
            }
            let (before, after) = ranges(text, &normalized);
            audit.changes.push(MechanicalChange {
                rule: MechanicalRule::CanonicalNfc,
                chapter_id: chapter.id.clone(), chapter_index: ci, block_index: bi,
                before, after,
                before_blake3: content_fingerprint(text.as_bytes()),
                after_blake3: content_fingerprint(normalized.as_bytes()),
            });
            block.text = normalized;
        }
    }
    MechanicalEdition { book: derived, audit }
}

fn is_protected(block: &Block, protected: &[Span]) -> bool {
    if protected.is_empty() { return false; }
    block.span.is_none_or(|span| {
        span.is_empty() || protected.iter().any(|p| span.overlaps(p))
    })
}

fn eligible(text: &str) -> bool {
    if text.trim() != text || text.is_ascii() {
        return false;
    }
    // Deliberately broad escape hatches for technical and authored syntax, not
    // a markdown parser. Leave ambiguous blocks for review instead.
    if text.chars().any(|c| {
        c.is_control() || matches!(c,
            '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' |
            '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' |
            '\u{f900}'..='\u{faff}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' |
            '\u{fffd}' | '\u{2f800}'..='\u{2fa1f}' | '\u{e0000}'..='\u{e0fff}' |
            '`' | '<' | '>' | '[' | ']' | '{' | '}' | '|' | '\\' | '/' | '@' | '$' | '=' | '_' | '*'
        )
    }) || text.starts_with(['#', '-', '+']) {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if ["www.", "mailto:", "data:", "file:", "ftp:", ":::"].iter().any(|m| lower.contains(m)) {
        return false;
    }
    let mut combining = 0;
    for ch in text.chars() {
        if canonical_combining_class(ch) == 0 {
            combining = 0;
        } else {
            combining += 1;
            if combining > 32 { return false; }
        }
    }
    true
}

fn ranges(before: &str, after: &str) -> (Span, Span) {
    let start = before.chars().zip(after.chars()).take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8()).sum();
    let suffix: usize = before[start..].chars().rev().zip(after[start..].chars().rev())
        .take_while(|(a, b)| a == b).map(|(ch, _)| ch.len_utf8()).sum();
    (Span::new(start, before.len() - suffix), Span::new(start, after.len() - suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    fn fixture(blocks: Vec<Block>) -> Book {
        let mut book = Book::new(BookMeta { title: "E\u{301}dition".into(), ..BookMeta::default() });
        let mut ch = Chapter::new("ch-1", "序章");
        ch.blocks = blocks;
        book.push(ch);
        book
    }

    #[test]
    fn canonical_only_on_the_derived_edition_and_repeatable_with_exact_audit() {
        let original = "欢迎 Cafe\u{0301}，重复重复！";
        let mut block = Block::paragraph(original);
        block.span = Some(Span::new(20, 20 + original.len()));
        block.translation = Some("Cafe\u{0301}".into());
        let source = fixture(vec![block]);
        let out = derive_mechanical_edition(&source, &[]);
        assert_eq!(source.chapters[0].blocks[0].text, original);
        assert_eq!(out.book.chapters[0].blocks[0].text, "欢迎 Café，重复重复！");
        assert_eq!(out.book.meta.title, source.meta.title);
        assert_eq!(out.book.chapters[0].blocks[0].translation, source.chapters[0].blocks[0].translation);
        assert_eq!(out.book.chapters[0].blocks[0].span, source.chapters[0].blocks[0].span);
        let [change] = out.audit.changes.as_slice() else { panic!("expected one audited paragraph") };
        assert_eq!(change.before.slice(original), Some("e\u{0301}"));
        assert_eq!(change.after.slice(&out.book.chapters[0].blocks[0].text), Some("é"));
        assert_eq!(change.before_blake3, content_fingerprint(original.as_bytes()));
        assert_eq!(change.chapter_id, "ch-1");
        assert_eq!(out, derive_mechanical_edition(&source, &[]));
        let looped = derive_mechanical_edition(&out.book, &[]);
        assert_eq!(looped.book, out.book);
        assert!(looped.audit.changes.is_empty());
    }

    #[test]
    fn protects_source_spans_styles_and_ambiguous_syntax() {
        const ACCENT: &str = "Cafe\u{0301}";
        let mut blocks = ["中文 http://example.invalid/?a=1;2", "中文 (1,234.5)!?;：",
            "中文 [^3] [@key]", "中文 `print(x)`",
            "中文 👩\u{200d}💻", "中文 甲\u{202e}乙", "中文 www.example.invalid",
            "中文 [删节]", "中文 \u{f900}", "中文\ncode line"]
            .into_iter().map(|s| Block::paragraph(format!("{s} {ACCENT}"))).collect::<Vec<_>>();
        // Mixed locale punctuation without linked/technical markup should remain exact.
        blocks[1].span = Some(Span::new(100, 150));
        blocks.push(Block { kind: BlockKind::Verse, ..Block::paragraph(ACCENT) });
        blocks.push(Block { kind: BlockKind::Dialogue, ..Block::paragraph(ACCENT) });
        let unsafe_source = fixture(blocks);
        let run = derive_mechanical_edition(&unsafe_source, &[]);
        assert_eq!(run.audit.changes.len(), 1);
        assert_eq!(run.book.chapters[0].blocks[1].text, "中文 (1,234.5)!?;： Café");
        for (index, block) in unsafe_source.chapters[0].blocks.iter().enumerate() {
            if index != 1 { assert_eq!(run.book.chapters[0].blocks[index], *block); }
        }
        let protected = derive_mechanical_edition(&unsafe_source, &[Span::new(101, 103)]);
        assert_eq!(protected.book, unsafe_source);
        assert!(protected.audit.changes.is_empty());
    }

    #[test]
    fn bounded_block_is_not_modified_or_counted_as_fixed() {
        let oversized = format!("{} Cafe\u{0301}", "中".repeat(MAX_BLOCK_BYTES));
        let source = fixture(vec![Block::paragraph(oversized)]);
        let out = derive_mechanical_edition(&source, &[]);
        assert_eq!(out.book, source);
        assert_eq!(out.audit.skipped_at_limit, 1);
        assert!(out.audit.changes.is_empty());
    }
}
