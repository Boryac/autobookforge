//! 启发式结构重建：把纯文本 / Markdown 还原为 Book IR（章 / 标题 / 段落）。

use std::sync::OnceLock;

use abf_ir::{Block, Book, BookMeta, Chapter, Span};
use regex::Regex;

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // 第X章 / 第X回 / 第X节 / 第X卷 / 第X篇 / 第X部 / 第X集，或常见特殊章名。
        Regex::new(
            r"^(第[零一二三四五六七八九十百千万0-9０-９两]+[章回节卷篇部集]|序章|楔子|前言|序言|引子|后记|尾声|附录|番外)",
        )
        .expect("章节正则编译失败")
    })
}

/// 判定一行是否为标题，返回（层级, 标题文本）。
pub fn heading_of(line: &str) -> Option<(u8, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Markdown ATX 标题：# ~ ######
    if trimmed.starts_with('#') {
        let level = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&level) {
            let rest = trimmed[level..].trim();
            if !rest.is_empty() {
                return Some((level as u8, rest.to_string()));
            }
        }
        return None;
    }

    // 中文习惯章节名。
    let char_count = trimmed.chars().count();
    if char_count > 50 {
        return None;
    }
    if let Some(m) = heading_re().find(trimmed) {
        if m.start() == 0 {
            let token = m.as_str();
            let level = if token.contains('卷')
                || token.contains('部')
                || token.contains('集')
            {
                1
            } else if token.contains('节') {
                3
            } else {
                2
            };
            return Some((level, trimmed.to_string()));
        }
    }
    None
}

/// 结构重建结果上下文：可选携带派生元信息。
#[derive(Debug, Clone, Default)]
pub struct StructureStats {
    pub chapters: usize,
    pub paragraphs: usize,
    pub headings: usize,
}

/// 以标题重建 Book（行级启发式：非空行 = 段落，标题行 = 章边界）。
pub fn reconstruct(text: &str, title: &str) -> (Book, StructureStats) {
    reconstruct_with_meta(
        text,
        BookMeta {
            title: title.to_string(),
            ..Default::default()
        },
    )
}

/// 以完整元信息重建 Book。
pub fn reconstruct_with_meta(text: &str, meta: BookMeta) -> (Book, StructureStats) {
    let mut book = Book::new(meta);
    let mut stats = StructureStats::default();

    // 当前章：标题、起始偏移、块列表。
    struct Cur {
        title: String,
        start: usize,
        blocks: Vec<Block>,
    }
    let mut cur: Option<Cur> = None;
    let mut counter = 0usize;

    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let line_span = Span::new(start, start + content.len());
        offset += raw.len();

        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((level, heading_title)) = heading_of(content) {
            // 关闭上一章。
            if let Some(c) = cur.take() {
                book.push(build_chapter(counter, c.title, c.start, start, c.blocks));
                counter += 1;
            }
            stats.headings += 1;
            let blocks = vec![Block::heading(level, heading_title.clone()).with_span(line_span)];
            cur = Some(Cur {
                title: heading_title,
                start,
                blocks,
            });
        } else {
            if cur.is_none() {
                cur = Some(Cur {
                    title: "正文".to_string(),
                    start,
                    blocks: Vec::new(),
                });
            }
            let c = cur.as_mut().unwrap();
            c.blocks
                .push(Block::paragraph(trimmed.to_string()).with_span(line_span));
            stats.paragraphs += 1;
        }
    }

    if let Some(c) = cur.take() {
        book.push(build_chapter(
            counter,
            c.title,
            c.start,
            text.len(),
            c.blocks,
        ));
    }

    if book.chapters.is_empty() {
        book.push(Chapter::new("ch000", "正文"));
    }
    stats.chapters = book.chapters.len();
    (book, stats)
}

fn build_chapter(
    index: usize,
    title: String,
    start: usize,
    end: usize,
    blocks: Vec<Block>,
) -> Chapter {
    let mut ch = Chapter::new(format!("ch{index:03}"), title);
    ch.span = Some(Span::new(start, end.max(start)));
    ch.blocks = blocks;
    ch
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::BlockKind;

    #[test]
    fn splits_chinese_chapters() {
        let text = "第一章 出发\n这是第一章正文。\n\n第二章 抵达\n这是第二章正文。\n";
        let (book, stats) = reconstruct(text, "测试书");
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(stats.headings, 2);
        assert_eq!(book.chapters[0].title, "第一章 出发");
        assert_eq!(book.chapters[1].title, "第二章 抵达");
        // 每章：1 标题块 + 1 段落
        assert_eq!(book.chapters[0].blocks.len(), 2);
        assert!(matches!(book.chapters[0].blocks[0].kind, BlockKind::Heading { level: 2 }));
        assert_eq!(book.chapters[0].blocks[1].text, "这是第一章正文。");
    }

    #[test]
    fn markdown_headings() {
        let text = "# 第一卷\n\n## 第一章\n正文甲。\n";
        let (book, _) = reconstruct(text, "md书");
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.chapters[0].title, "第一卷");
        assert_eq!(book.chapters[1].title, "第一章");
        assert!(matches!(
            book.chapters[0].blocks[0].kind,
            BlockKind::Heading { level: 1 }
        ));
    }

    #[test]
    fn no_heading_single_chapter() {
        let text = "第一段。\n第二段。\n";
        let (book, _) = reconstruct(text, "无章书");
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title, "正文");
        assert_eq!(book.chapters[0].blocks.len(), 2);
    }

    #[test]
    fn preamble_before_first_heading() {
        let text = "引言文字。\n第一章 开始\n正文。\n";
        let (book, _) = reconstruct(text, "书");
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.chapters[0].title, "正文");
        assert_eq!(book.chapters[1].title, "第一章 开始");
    }

    #[test]
    fn spans_track_offsets() {
        let text = "第一章\n正文。\n";
        let (book, _) = reconstruct(text, "书");
        let ch = &book.chapters[0];
        assert_eq!(ch.span, Some(Span::new(0, text.len())));
        assert_eq!(ch.blocks[1].span, Some(Span::new("第一章\n".len(), "第一章\n正文。".len())));
    }
}
