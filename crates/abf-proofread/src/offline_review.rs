//! Bounded offline proofreading suggestions. Nothing here can apply a patch.
use abf_ir::{content_fingerprint, Block, BlockKind, Book, Span};
use serde::Serialize;
use std::collections::BTreeMap;

const MAX_BLOCK_BYTES: usize = 4 * 1024;
const MAX_SCAN_BYTES: usize = 4 * 1024 * 1024;
const MAX_SCAN_BLOCKS: usize = 4096;
const MAX_ITEMS: usize = 64;
const MAX_CHAPTER_ID: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OfflineReviewRule {
    MojibakeCandidate,
    InvisibleControlCandidate,
    IdiomTypo,
    RepeatedCharacter,
    RepeatedWord,
    RepeatedPunctuation,
    MixedEllipsisCandidate,
    CrossedCjkDelimiterCandidate,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OfflineReviewItem {
    pub rule: OfflineReviewRule,
    pub chapter_id: String,
    pub chapter_index: usize,
    pub block_index: usize,
    /// Exact UTF-8 byte range within the reviewed body text, not the source file.
    pub span: Span,
    pub block_blake3: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct OfflineReviewSkips {
    pub non_paragraph: usize,
    pub source_protection: usize,
    pub structured_or_ambiguous: usize,
    pub budget: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct OfflineReviewSummary {
    pub scanned_blocks: usize,
    pub scanned_bytes: usize,
    pub skipped: OfflineReviewSkips,
    pub by_rule: BTreeMap<OfflineReviewRule, usize>,
    pub total: usize,
    pub items: Vec<OfflineReviewItem>,
    pub items_truncated: bool,
    /// Some body blocks exceeded the budget; absence of findings is not proof.
    pub coverage_limited: bool,
}

pub fn scan_offline_review(book: &Book, protected_source_spans: &[Span]) -> OfflineReviewSummary {
    let mut out = OfflineReviewSummary::default();
    for (ci, chapter) in book.chapters.iter().enumerate() {
        for (bi, block) in chapter.blocks.iter().enumerate() {
            if block.kind != BlockKind::Paragraph {
                out.skipped.non_paragraph += 1;
                continue;
            }
            if is_protected(block, protected_source_spans) {
                out.skipped.source_protection += 1;
                continue;
            }
            let text = &block.text;
            if text.len() > MAX_BLOCK_BYTES || chapter.id.len() > MAX_CHAPTER_ID
                || out.scanned_blocks == MAX_SCAN_BLOCKS || text.len() > MAX_SCAN_BYTES - out.scanned_bytes
            {
                out.skipped.budget += 1;
                out.coverage_limited = true;
                continue;
            }
            // Bound total inspection of structured blocks too, even when no rule runs.
            out.scanned_blocks += 1;
            out.scanned_bytes += text.len();
            if !eligible(text) {
                out.skipped.structured_or_ambiguous += 1;
                continue;
            }
            let mut spans = scan_block(text);
            spans.retain(|(_, span)| !span.is_empty() && span.slice(text).is_some());
            spans.sort_unstable_by_key(|(rule, span)| (span.start, span.end, *rule));
            spans.dedup();
            let mut fingerprint = None;
            for (rule, span) in spans {
                *out.by_rule.entry(rule).or_default() += 1;
                out.total += 1;
                if out.items.len() >= MAX_ITEMS { continue; }
                let digest = fingerprint.get_or_insert_with(|| content_fingerprint(text.as_bytes()));
                out.items.push(OfflineReviewItem {
                    rule, chapter_id: chapter.id.clone(), chapter_index: ci, block_index: bi,
                    span, block_blake3: digest.clone(),
                });
            }
        }
    }
    out.items_truncated = out.total > out.items.len();
    out
}

fn is_protected(block: &Block, protected: &[Span]) -> bool {
    !protected.is_empty() && block.span.is_none_or(|span| {
        span.is_empty() || protected.iter().any(|p| span.overlaps(p))
    })
}

fn eligible(text: &str) -> bool {
    if text.trim() != text || text.is_empty() || text.starts_with(['#', '-', '+']) {
        return false;
    }
    // Source fidelity over recall: structured/literal or emoji-sequence paragraphs
    // are not in scope. ZWSP, soft hyphen, etc. can remain review candidates.
    if text.chars().any(|c| c.is_control() || matches!(c,
        '\u{034f}' | '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' |
        '\u{e0000}'..='\u{e0fff}' | '`' | '<' | '>' | '[' | ']' | '{' | '}' |
        '|' | '\\' | '/' | '@' | '$' | '=' | '_' | '*'
    )) {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    !["www.", "mailto:", "data:", "file:", "ftp:", ":::"] .iter().any(|m| lower.contains(m))
}

// Rule identities are provided by the emitters, never parsed from diagnostic text.
fn scan_block(text: &str) -> Vec<(OfflineReviewRule, Span)> {
    let mut next_id = 1;
    let l1 = crate::cleaning::run_review_tagged(text, &[], &mut next_id);
    let claimed: Vec<_> = l1.iter().filter_map(|(rule, patch)| rule.map(|_| patch.span)).collect();
    let l2 = crate::dictionary::run_review_tagged(text, &[], &claimed, &[], &mut next_id);
    let mut findings: Vec<_> = l1.into_iter().chain(l2)
        .filter(|(_, p)| p.replacement.as_deref() != Some(p.original.as_str()))
        .filter_map(|(rule, patch)| rule.map(|rule| (rule, patch.span))).collect();
    findings.extend(mixed_ellipses(text).into_iter().map(|span| (OfflineReviewRule::MixedEllipsisCandidate, span)));
    findings.extend(crossed_delimiter(text).map(|span| (OfflineReviewRule::CrossedCjkDelimiterCandidate, span)));
    findings
}

// Only flag definite crossing within one balanced eligible paragraph.
fn crossed_delimiter(text: &str) -> Option<Span> {
    fn delimiter(c: char) -> Option<(usize, bool)> {
        Some(match c {
            '（' => (0, true), '）' => (0, false),
            '《' => (1, true), '》' => (1, false),
            '〈' => (2, true), '〉' => (2, false),
            _ => return None,
        })
    }

    let mut balance = [0i32; 3];
    for (kind, opens) in text.chars().filter_map(delimiter) {
        balance[kind] += if opens { 1 } else { -1 };
        if balance[kind] < 0 {
            return None;
        }
    }
    if balance != [0; 3] {
        return None;
    }

    let mut stack = Vec::new();
    for (i, c) in text.char_indices() {
        let Some((kind, opens)) = delimiter(c) else { continue };
        if opens {
            stack.push(kind);
        } else if stack.pop() != Some(kind) {
            return Some(Span::new(i, i + c.len_utf8()));
        }
    }
    None
}


// Mixed forms are review candidates, not automatic replacements. Requiring an
// adjacent Han character and an ASCII run of at least three dots avoids ordinary
// versions/decimals and permits the common ellipsis followed by a period.
fn mixed_ellipses(text: &str) -> Vec<Span> {
    fn han(c: char) -> bool {
        matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{20000}'..='\u{2a6df}')
    }
    let mut chars = text.char_indices().peekable();
    let mut previous = None;
    let mut hits = Vec::new();
    while let Some((start, current)) = chars.next() {
        if !matches!(current, '.' | '\u{2026}') {
            previous = Some(current);
            continue;
        }
        let mut last = current;
        let mut end = start + current.len_utf8();
        let mut have_ellipsis = current == '\u{2026}';
        let mut dots = usize::from(current == '.');
        let mut max_dots = dots;
        while let Some(&(offset, c @ ('.' | '\u{2026}'))) = chars.peek() {
            chars.next();
            end = offset + c.len_utf8();
            last = c;
            if c == '.' {
                dots += 1;
                max_dots = max_dots.max(dots);
            } else {
                have_ellipsis = true;
                dots = 0;
            }
        }
        if have_ellipsis && max_dots >= 3
            && (previous.is_some_and(han) || chars.peek().is_some_and(|&(_, c)| han(c))) {
            hits.push(Span::new(start, end));
        }
        previous = Some(last);
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    fn fixture(blocks: Vec<Block>) -> Book {
        let mut book = Book::new(BookMeta { title: "不改标题".into(), ..BookMeta::default() });
        let mut ch = Chapter::new("ch-0", "第一章");
        ch.blocks = blocks;
        book.push(ch);
        book
    }

    #[test]
    fn crossed_fullwidth_delimiters_are_review_only_and_located() {
        let broken = "请参阅（初版《纸桥）手记》附页。";
        let second = "请看《旧本〈校记》增补〉（原稿）。";
        let book = fixture(vec![
            Block::paragraph(broken).with_span(Span::new(5, 5 + broken.len())),
            Block::paragraph("请参阅（初版《纸桥》手记）附页。").with_span(Span::new(100, 150)),
            Block::paragraph("前段《书名（内容）开头。").with_span(Span::new(160, 210)),
            Block::paragraph("后段续说》外，又写《另一句。").with_span(Span::new(220, 280)),
            Block::paragraph("结构化 <b>（《甲）》</b>。").with_span(Span::new(290, 350)),
            Block::paragraph(second).with_span(Span::new(360, 410)),
        ]);
        let out = scan_offline_review(&book, &[Span::new(361, 365)]);
        let matches = out.items.iter().filter(|n| n.rule == OfflineReviewRule::CrossedCjkDelimiterCandidate).collect::<Vec<_>>();
        assert_eq!(matches.len(), 1);
        let hit = matches[0];
        let start = broken.find('）').unwrap();
        assert_eq!(hit.block_index, 0);
        assert_eq!(hit.span, Span::new(start, start + '）'.len_utf8()));
        assert_eq!(hit.block_blake3, content_fingerprint(broken.as_bytes()));
        let json = serde_json::to_string(&out).unwrap();
        assert!(json.contains("crossed_cjk_delimiter_candidate"));
        assert!(!json.contains("纸桥") && !json.contains("replacement"));
        assert_eq!(book.chapters[0].blocks[0].text, broken);
        assert_eq!(crossed_delimiter(second).unwrap().slice(second), Some("》"));
    }


    #[test]
    fn reports_real_rules_in_source_order_without_snippets_or_edits() {
        let text = "他迫不急待的的开门！！ 川流不息。";
        let book = fixture(vec![Block::paragraph(text)]);
        let out = scan_offline_review(&book, &[]);
        let hit = |rule| out.items.iter().find(|item| item.rule == rule).unwrap();
        let first = hit(OfflineReviewRule::IdiomTypo);
        assert_eq!(first.span.slice(text), Some("迫不急待"));
        assert_eq!(first.block_blake3, content_fingerprint(text.as_bytes()));
        assert_eq!(out.by_rule[&OfflineReviewRule::IdiomTypo], 1);
        assert!(out.items.windows(2).all(|w| w[0].span.start <= w[1].span.start));
        assert!(out.by_rule.contains_key(&OfflineReviewRule::RepeatedCharacter));
        assert!(out.by_rule.contains_key(&OfflineReviewRule::RepeatedPunctuation));
        assert_eq!(out, scan_offline_review(&book, &[]));
        let json = serde_json::to_string(&out).unwrap();
        assert!(!json.contains("迫不急待") && !json.contains("迫不及待"));
        assert_eq!(book.chapters[0].blocks[0].text, text);
    }

    #[test]
    fn offers_invisible_control_for_review_without_deletion() {
        let text = "保留\u{200b}正文";
        let input = fixture(vec![Block::paragraph(text)]);
        let out = scan_offline_review(&input, &[]);
        let item = out.items.iter().find(|item| item.rule == OfflineReviewRule::InvisibleControlCandidate).unwrap();
        assert_eq!(item.span.slice(text), Some("\u{200b}"));
        assert_eq!(input.chapters[0].blocks[0].text, text);
        assert!(!out.items_truncated);
    }

    #[test]
    fn skips_code_links_emoji_poetry_and_source_protection() {
        let mut protected = Block::paragraph("不可改：他迫不急待。");
        protected.span = Some(Span::new(0, 40));
        let mut others = ["http://example.invalid 迫不急待", "`test` 迫不急待",
            "👩\u{200d}💻迫不急待", "[^1] 迫不急待"].into_iter().map(|line| {
            let mut block = Block::paragraph(line);
            block.span = Some(Span::new(50, 500));
            block
        }).collect::<Vec<_>>();
        others.push(protected);
        others.push(Block { kind: BlockKind::Verse, ..Block::paragraph("迫不急待") });
        let b = fixture(others);
        let out = scan_offline_review(&b, &[Span::new(1, 5)]);
        assert!(out.items.is_empty());
        assert_eq!(out.skipped.source_protection, 1);
        assert_eq!(out.skipped.non_paragraph, 1);
        assert_eq!(out.skipped.structured_or_ambiguous, 4);
    }

    #[test]
    fn flags_only_conflicting_ellipsis_runs_in_eligible_body_with_exact_ranges() {
        let eligible = "\u{505c}\u{987f}\u{2026}\u{2026}...\u{7136}\u{540e}...\u{2026}\u{8bf4}\u{660e}";
        let negatives = [
            "\u{6b63}\u{5e38}\u{2026}\u{2026}\u{6bb5}\u{843d}",
            "\u{6b63}\u{5e38}...\u{6bb5}\u{843d}",
            "\u{53e5}\u{672b}\u{2026}\u{2026}.",
            "English\u{2026}...terminal",
            "\u{7248}\u{672c} 1.2.3 and ... \u{2026}",
            "https://example.invalid/\u{4e2d}\u{2026}...",
            "`technical code` \u{4e2d}\u{2026}...",
        ];
        let mut blocks = vec![Block::paragraph(eligible)];
        blocks[0].span = Some(Span::new(100, 150));
        for line in negatives {
            let mut b = Block::paragraph(line);
            b.span = Some(Span::new(200, 250));
            blocks.push(b);
        }
        let mut protected = Block::paragraph(eligible);
        protected.span = Some(Span::new(0, 50));
        blocks.push(protected);
        blocks.push(Block::verse([eligible]));
        blocks.push(Block::dialogue(eligible));
        let input = fixture(blocks);
        let rpt = scan_offline_review(&input, &[Span::new(1, 5)]);
        let hits = rpt.items.iter().filter(|item| item.rule == OfflineReviewRule::MixedEllipsisCandidate).collect::<Vec<_>>();
        assert_eq!(rpt.by_rule[&OfflineReviewRule::MixedEllipsisCandidate], 2);
        assert_eq!(hits.iter().map(|i| i.block_index).collect::<Vec<_>>(), [0, 0]);
        assert_eq!(hits[0].span.slice(eligible), Some("\u{2026}\u{2026}..."));
        assert_eq!(hits[1].span.slice(eligible), Some("...\u{2026}"));
        assert_eq!(hits[0].block_blake3, content_fingerprint(eligible.as_bytes()));
        let json = serde_json::to_string(&rpt).unwrap();
        assert!(json.contains("mixed_ellipsis_candidate"));
        assert!(!json.contains(eligible) && !json.contains("\u{2026}\u{2026}..."));
        assert_eq!(input.chapters[0].blocks[0].text, eligible);
        assert_eq!(rpt, scan_offline_review(&input, &[Span::new(1, 5)]));
    }

    #[test]
    fn counts_truncated_entries_and_discloses_scan_budget() {
        let mut blocks = vec![Block::paragraph("迫不急待"); MAX_ITEMS + 10];
        blocks.push(Block::paragraph("中".repeat(MAX_BLOCK_BYTES)));
        let out = scan_offline_review(&fixture(blocks), &[]);
        assert_eq!(out.items.len(), MAX_ITEMS);
        assert!(out.items_truncated);
        assert_eq!(out.total, MAX_ITEMS + 10);
        assert!(out.coverage_limited);
        assert_eq!(out.skipped.budget, 1);
    }
}
