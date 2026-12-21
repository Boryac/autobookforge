//! 启发式结构重建：把纯文本 / Markdown 还原为 Book IR（章 / 标题 / 段落）。
//!
//! 段落策略（面向中文 TXT 常见的“硬折行”）：连续的、不以句末标点结尾的行视为
//! 同一段落的折行并合并；以句末标点结尾的行（或空行 / 标题 / 段首全角缩进）结束
//! 当前段落。从而在缺少空行分隔的存量文本上也能重建自然段。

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

    let char_count = trimmed.chars().count();
    if char_count > 50 {
        return None;
    }
    if let Some(m) = heading_re().find(trimmed) {
        if m.start() == 0 {
            let token = m.as_str();
            let level = if token.contains('卷') || token.contains('部') || token.contains('集') {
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

/// 结构重建统计。
#[derive(Debug, Clone, Default)]
pub struct StructureStats {
    pub chapters: usize,
    pub paragraphs: usize,
    pub headings: usize,
}

/// 行末是否为句末标点（结束一个段落）。
fn ends_sentence(s: &str) -> bool {
    match s.chars().last() {
        Some(c) => matches!(
            c,
            '。' | '！'
                | '？'
                | '…'
                | '；'
                | '”'
                | '』'
                | '」'
                | '）'
                | '】'
                | '》'
                | '.'
                | '!'
                | '?'
                | ';'
                | ':'
                | '：'
        ),
        None => true,
    }
}

/// 行首是否标志“新段落”（全角缩进、常见元信息前缀）。
fn starts_new_para(raw: &str) -> bool {
    let t = raw.trim_start();
    if raw.starts_with('\u{3000}') {
        return true;
    }
    t.starts_with('【')
        || t.starts_with("作者")
        || t.starts_with("内容简介")
        || t.starts_with("简介")
        || t.starts_with("书名")
}

fn join_wrapped(buf: &mut String, next: &str) {
    // ASCII 词之间保留一个空格，CJK 直接拼接。
    if let (Some(a), Some(b)) = (buf.chars().last(), next.chars().next()) {
        if a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric() {
            buf.push(' ');
        }
    }
    buf.push_str(next);
}

/// 以标题重建 Book。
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
    reconstruct_inner(text, meta, HeadingPolicy::Legacy)
}

/// Explicit Markdown hierarchy, separate from the legacy heuristic.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeadingPolicy {
    #[default]
    Legacy,
    MarkdownAtxHierarchy,
}

#[derive(Debug, thiserror::Error)]
pub enum MarkdownHierarchyError {
    #[error("Markdown ATX hierarchy requires a # chapter before content (line {0})")]
    ContentBeforeChapter(usize),
    #[error("Markdown ATX hierarchy requires at least one # chapter")]
    MissingChapter,
    #[error("Markdown ATX hierarchy does not support fenced blocks (line {0})")]
    Fence(usize),
    #[error("Markdown ATX hierarchy cannot interpret a heading indented with a tab or more than three spaces (line {0})")]
    IndentedHeading(usize),
    #[error("Markdown ATX hierarchy accepts only nonempty #, ##, and ### headings (line {0})")]
    UnsupportedHeading(usize),
    #[error("Markdown ATX hierarchy requires a ## section before a ### subsection in each chapter (line {0})")]
    OrphanSubsection(usize),
}

fn atx_heading(line: &str) -> Option<(usize, &str)> {
    let line = line.trim_start_matches([' ', '\t']);
    let level = line.bytes().take_while(|b| *b == b'#').count();
    if level == 0 { return None; }
    match line.as_bytes().get(level) {
        Some(b' ' | b'\t') | None => {},
        _ => return None,
    }
    let title = line[level..].trim();
    let without_marks = title.trim_end_matches('#');
    let title = if without_marks.is_empty() || without_marks.ends_with([' ', '\t']) {
        without_marks.trim_end()
    } else { title };
    Some((level, title))
}

fn validate_atx_hierarchy(text: &str) -> Result<(), MarkdownHierarchyError> {
    let mut chapter = false;
    let mut section = false;
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            return Err(MarkdownHierarchyError::Fence(n));
        }
        if let Some((level, title)) = atx_heading(line) {
            let indent = &line[..line.len() - trimmed.len()];
            if indent.len() > 3 || indent.contains('\t') {
                return Err(MarkdownHierarchyError::IndentedHeading(n));
            }
            if title.is_empty() || level > 3 {
                return Err(MarkdownHierarchyError::UnsupportedHeading(n));
            }
            match level {
                1 => { chapter = true; section = false; },
                _ if !chapter => return Err(MarkdownHierarchyError::ContentBeforeChapter(n)),
                2 => section = true,
                3 if !section => return Err(MarkdownHierarchyError::OrphanSubsection(n)),
                _ => {},
            }
        } else if !chapter && !trimmed.is_empty() {
            return Err(MarkdownHierarchyError::ContentBeforeChapter(n));
        }
    }
    if chapter { Ok(()) } else { Err(MarkdownHierarchyError::MissingChapter) }
}

pub fn reconstruct_with_heading_policy(
    text: &str, meta: BookMeta, policy: HeadingPolicy,
) -> Result<(Book, StructureStats), MarkdownHierarchyError> {
    if policy == HeadingPolicy::MarkdownAtxHierarchy { validate_atx_hierarchy(text)?; }
    Ok(reconstruct_inner(text, meta, policy))
}

fn reconstruct_inner(text: &str, meta: BookMeta, policy: HeadingPolicy) -> (Book, StructureStats) {
    let mut book = Book::new(meta);
    let mut stats = StructureStats::default();

    struct Cur {
        title: String,
        start: usize,
        blocks: Vec<Block>,
    }
    let mut cur: Option<Cur> = None;
    let mut counter = 0usize;

    // 当前正在累积的段落。
    let mut para = String::new();
    let mut para_start = 0usize;
    let mut para_end = 0usize;

    macro_rules! flush_para {
        () => {
            if !para.is_empty() {
                if cur.is_none() {
                    cur = Some(Cur {
                        title: "正文".to_string(),
                        start: para_start,
                        blocks: Vec::new(),
                    });
                }
                let block = Block::paragraph(std::mem::take(&mut para))
                    .with_span(Span::new(para_start, para_end));
                cur.as_mut().unwrap().blocks.push(block);
                stats.paragraphs += 1;
            }
        };
    }

    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let end = start + content.len();
        offset += raw.len();

        let trimmed = content.trim();
        if trimmed.is_empty() {
            flush_para!();
            continue;
        }

        let heading = match policy {
            HeadingPolicy::Legacy => heading_of(content),
            HeadingPolicy::MarkdownAtxHierarchy => atx_heading(content).map(|(level, title)| (level as u8, title.to_owned())),
        };
        if let Some((level, heading_title)) = heading {
            flush_para!();
            if policy == HeadingPolicy::MarkdownAtxHierarchy && level != 1 {
                if let Some(c) = cur.as_mut() {
                    c.blocks.push(Block::heading(level, heading_title).with_span(Span::new(start, end)));
                    stats.headings += 1;
                }
                continue;
            }
            if let Some(c) = cur.take() {
                book.push(build_chapter(counter, c.title, c.start, start, c.blocks));
                counter += 1;
            }
            stats.headings += 1;
            let blocks = vec![Block::heading(level, heading_title.clone()).with_span(Span::new(start, end))];
            cur = Some(Cur {
                title: heading_title,
                start,
                blocks,
            });
            continue;
        }

        // 普通文本行：决定合并还是开启新段。
        if para.is_empty() {
            para.push_str(trimmed);
            para_start = start;
            para_end = end;
        } else if ends_sentence(&para) || starts_new_para(content) {
            flush_para!();
            para.push_str(trimmed);
            para_start = start;
            para_end = end;
        } else {
            join_wrapped(&mut para, trimmed);
            para_end = end;
        }
    }
    flush_para!();

    if let Some(c) = cur.take() {
        book.push(build_chapter(counter, c.title, c.start, text.len(), c.blocks));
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
        assert_eq!(book.chapters[0].blocks.len(), 2);
        assert!(matches!(book.chapters[0].blocks[0].kind, BlockKind::Heading { level: 2 }));
        assert_eq!(book.chapters[0].blocks[1].text, "这是第一章正文。");
    }

    #[test]
    fn merges_wrapped_lines() {
        // 折行（行末无句末标点）应合并为一段。
        let text = "第一章\n张三丰站在山巅，俯瞰脚下\n的云海。他心中感叹\n：吾辈学武之人，当以义为先。\n远处传来钟声。\n";
        let (book, stats) = reconstruct(text, "书");
        assert_eq!(stats.paragraphs, 2);
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks[1].text, "张三丰站在山巅，俯瞰脚下的云海。他心中感叹：吾辈学武之人，当以义为先。");
        assert_eq!(blocks[2].text, "远处传来钟声。");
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
