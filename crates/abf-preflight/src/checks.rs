//! 出版前检查器集合。每项检查产出统一 [`Diagnostic`]。

use abf_ir::{Block, BlockKind, Book};
use serde_json::json;

use crate::diagnostic::{Diagnostic, Location, Severity, SuggestedFix};

/// 体检选项。
#[derive(Debug, Clone)]
pub struct PreflightOptions {
    /// 是否面向商用发布。
    pub commercial: bool,
    /// 段落长度上限（字符数）。
    pub max_paragraph_chars: usize,
    /// 是否运行精校引擎探测残余问题。
    pub run_proofread: bool,
    /// 精校层级（默认 L1/L2）。
    pub proofread_levels: Vec<String>,
    /// 专有名词表。
    pub terms: Vec<String>,
    /// 保护区类型。
    pub protect_regions: Vec<String>,
}

impl Default for PreflightOptions {
    fn default() -> Self {
        Self {
            commercial: false,
            max_paragraph_chars: 1200,
            run_proofread: true,
            proofread_levels: vec!["L1".into(), "L2".into()],
            terms: Vec::new(),
            protect_regions: Vec::new(),
        }
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

const HALFWIDTH_PUNCT: &[char] = &[',', ';', ':', '!', '?', '(', ')'];

/// 运行全部检查。
pub fn run(book: &Book, opts: &PreflightOptions) -> Vec<Diagnostic> {
    let mut out = Vec::new();

    // 1. 空书。
    if book.chapters.is_empty() || book.total_blocks() == 0 {
        out.push(Diagnostic::new(
            Severity::Error,
            "EmptyBook",
            "书稿没有任何章节或内容块",
            Location::doc("book"),
        ));
    }

    // 2. 缺书名。
    if book.meta.title.trim().is_empty() {
        out.push(Diagnostic::new(
            Severity::Error,
            "MissingTitle",
            "缺少书名（meta.title 为空）",
            Location::doc("meta").with_node("title"),
        ));
    }

    // 3. 逐章检查。
    for (ci, chapter) in book.chapters.iter().enumerate() {
        let chapter_node = format!("chapter[{ci}]");
        if chapter.blocks.is_empty() {
            out.push(Diagnostic::new(
                Severity::Warning,
                "EmptyChapter",
                format!("章节「{}」没有任何内容块", chapter.title),
                Location::doc("book").with_node(chapter_node.clone()),
            ));
        }

        let mut prev_level = 0u8;
        for (bi, block) in chapter.blocks.iter().enumerate() {
            if let BlockKind::Heading { level } = block.kind {
                if !(1..=6).contains(&level) {
                    out.push(Diagnostic::new(
                        Severity::Error,
                        "InvalidHeadingLevel",
                        format!("无效标题层级 {level}，请使用 1–6"),
                        loc_of(block, &chapter_node, bi),
                    ));
                } else {
                    if prev_level != 0 && level > prev_level + 1 {
                        out.push(Diagnostic::new(
                            Severity::Warning,
                            "HeadingSkip",
                            format!("标题层级跳跃：{prev_level} → {level}"),
                            loc_of(block, &chapter_node, bi),
                        ));
                    }
                    prev_level = level;
                }
            }
            check_block(block, &chapter_node, bi, opts, &mut out);
        }
    }

    // 4. 商用许可提示。
    if opts.commercial {
        out.push(Diagnostic::new(
            Severity::Info,
            "LicenseTier",
            "商用发布：请确认所有图片 / 字体 / 素材许可均允许商用",
            Location::doc("assets").with_node("license"),
        ));
    }

    // 5. 精校残余问题探测。
    if opts.run_proofread {
        if let Some(diag) = proofread_residual(book, opts) {
            out.push(diag);
        }
    }

    out
}

fn loc_of(block: &Block, chapter_node: &str, bi: usize) -> Location {
    let mut loc = Location::doc("book").with_node(format!("{chapter_node}.block[{bi}]"));
    if let Some(span) = block.span {
        loc = loc.with_span(span);
    }
    loc
}

fn check_block(
    block: &Block,
    chapter_node: &str,
    bi: usize,
    opts: &PreflightOptions,
    out: &mut Vec<Diagnostic>,
) {
    let loc = || loc_of(block, chapter_node, bi);

    // 编码替换字符（U+FFFD）——不可恢复的乱码。
    if block.text.contains('\u{FFFD}') {
        out.push(Diagnostic::new(
            Severity::Error,
            "EncodingReplacement",
            "正文含替换字符 U+FFFD，疑似编码损坏",
            loc(),
        ));
    }

    // 半角标点（CJK 语境）。
    let has_cjk = block.text.chars().any(is_cjk);
    if has_cjk {
        let bad: Vec<char> = block
            .text
            .chars()
            .filter(|c| HALFWIDTH_PUNCT.contains(c))
            .collect();
        if !bad.is_empty() {
            out.push(
                Diagnostic::new(
                    Severity::Info,
                    "HalfwidthPunct",
                    format!("CJK 段落含半角标点 {}（建议全角）", bad.len()),
                    loc(),
                )
                .with_fix(SuggestedFix::new(
                    "normalize_punct",
                    json!({"chars": bad.iter().map(|c| c.to_string()).collect::<Vec<_>>()}),
                    "low",
                )),
            );
        }
    }

    // 超长段落。
    if !matches!(block.kind, BlockKind::Heading { .. }) {
        let n = block.text.chars().count();
        if n > opts.max_paragraph_chars {
            out.push(Diagnostic::new(
                Severity::Info,
                "LongParagraph",
                format!(
                    "段落过长（{n} 字符 > {}），建议拆分",
                    opts.max_paragraph_chars
                ),
                loc(),
            ));
        }
    }
}

fn proofread_residual(book: &Book, opts: &PreflightOptions) -> Option<Diagnostic> {
    let mut text = String::new();
    for ch in &book.chapters {
        for b in &ch.blocks {
            text.push_str(&b.text);
            text.push('\n');
        }
    }
    if text.is_empty() {
        return None;
    }
    let cfg = abf_proofread::ProofreadConfig {
        levels: abf_proofread::ProofreadConfig::parse_levels(&opts.proofread_levels.join(",")),
        terms: opts.terms.clone(),
        protect_categories: opts.protect_regions.clone(),
        ..Default::default()
    };
    let report = abf_proofread::proofread_text(&text, &cfg);
    let n = report.patches.len();
    if n == 0 {
        return None;
    }
    Some(Diagnostic::new(
        Severity::Info,
        "ProofreadResidual",
        format!("精校引擎发现 {n} 处可改进点（L1/L2）"),
        Location::doc("book").with_node("proofread"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BlockKind, BookMeta, Chapter};

    fn book_with(blocks: Vec<Block>) -> Book {
        let mut ch = Chapter::new("c1", "第一章");
        for b in blocks {
            ch.push(b);
        }
        let mut book = Book::new(BookMeta {
            title: "测试书名".into(),
            ..Default::default()
        });
        book.push(ch);
        book
    }

    #[test]
    fn flags_empty_book() {
        let book = Book::new(BookMeta {
            title: "x".into(),
            ..Default::default()
        });
        let diags = run(&book, &PreflightOptions::default());
        assert!(diags.iter().any(|d| d.code == "EmptyBook"));
    }

    #[test]
    fn flags_replacement_and_halfwidth() {
        let book = book_with(vec![
            Block::paragraph("这里有乱码\u{FFFD}字符"),
            Block::paragraph("中文,半角标点"),
        ]);
        let diags = run(&book, &PreflightOptions::default());
        assert!(diags.iter().any(|d| d.code == "EncodingReplacement"));
        let hw = diags.iter().find(|d| d.code == "HalfwidthPunct").unwrap();
        assert!(hw.auto_fixable);
    }

    #[test]
    fn flags_heading_skip() {
        let book = book_with(vec![
            Block::heading(1, "一级"),
            Block::heading(3, "三级跳跃"),
        ]);
        let diags = run(&book, &PreflightOptions::default());
        assert!(diags.iter().any(|d| d.code == "HeadingSkip"));
    }


    #[test]
    fn invalid_imported_heading_levels_are_located_without_resetting_hierarchy() {
        use abf_ir::Span;

        let book = book_with(vec![
            Block::heading(1, "Title"),
            Block::heading(0, "Invalid zero").with_span(Span::new(10, 22)),
            Block::heading(255, "Invalid maximum").with_span(Span::new(23, 44)),
            Block::heading(3, "Skipped level").with_span(Span::new(45, 58)),
        ]);
        let before = serde_json::to_value(&book).unwrap();
        let options = PreflightOptions { run_proofread: false, ..Default::default() };
        let diags = run(&book, &options);
        assert_eq!(diags.len(), 3);
        for (diag, node, span) in [
            (&diags[0], "chapter[0].block[1]", Span::new(10, 22)),
            (&diags[1], "chapter[0].block[2]", Span::new(23, 44)),
        ] {
            assert_eq!(diag.code, "InvalidHeadingLevel");
            assert_eq!(diag.severity, Severity::Error);
            assert_eq!(diag.location, Location::doc("book").with_node(node).with_span(span));
            assert!(!diag.auto_fixable);
            assert!(diag.suggested_fixes.is_empty());
        }
        assert_eq!(diags[2].code, "HeadingSkip");
        assert_eq!(diags[2].location.span, Some(Span::new(45, 58)));
        assert_eq!(serde_json::to_value(&book).unwrap(), before);
        let valid = book_with((1..=6).map(|level| Block::heading(level, "Valid")).collect());
        assert!(run(&valid, &options).is_empty());
    }


    #[test]
    fn clean_book_has_no_errors() {
        let book = book_with(vec![Block::paragraph("一切正常的正文段落。")]);
        let diags = run(&book, &PreflightOptions::default());
        assert!(!diags.iter().any(|d| d.severity == Severity::Error));
        let _ = BlockKind::Paragraph;
    }
}
