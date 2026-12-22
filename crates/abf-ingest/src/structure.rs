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
            r"^(第[〇零一二三四五六七八九十百千万0-9０-９两壹贰叁肆伍陆柒捌玖拾佰仟]+[章回节卷篇部集]|序章|楔子|前言|序言|引子|后记|尾声|附录|番外)",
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

// Root-level fence delimiters follow CommonMark 0.31.2 §4.5. This legacy
// ingestion route preserves the source slice, not a CommonMark rendering.
#[derive(Clone, Copy)]
struct Fence {
    marker: u8,
    width: usize,
}

impl Fence {
    fn delimiter(line: &str) -> Option<(Self, &str)> {
        let rest = line.trim_start_matches(' ');
        if line.len() - rest.len() > 3 {
            return None;
        }
        let marker = *rest.as_bytes().first()?;
        if !matches!(marker, b'`' | b'~') {
            return None;
        }
        let width = rest.bytes().take_while(|&b| b == marker).count();
        (width >= 3).then(|| (Self { marker, width }, &rest[width..]))
    }

    fn open(line: &str) -> Option<Self> {
        let (fence, tail) = Self::delimiter(line)?;
        (fence.marker != b'`' || !tail.contains('`')).then_some(fence)
    }

    fn closes(self, line: &str) -> bool {
        Self::delimiter(line).is_some_and(|(fence, tail)| {
            self.marker == fence.marker && fence.width >= self.width
                && tail.bytes().all(|b| matches!(b, b' ' | b'\t'))
        })
    }
}

fn episode_digit(c: char) -> Option<u32> {
    Some(match c {
        '0'..='9' => c as u32 - '0' as u32,
        '０'..='９' => c as u32 - '０' as u32,
        '〇' | '零' => 0,
        '一' | '壹' => 1,
        '二' | '两' | '贰' => 2,
        '三' | '叁' => 3,
        '四' | '肆' => 4,
        '五' | '伍' => 5,
        '六' | '陆' => 6,
        '七' | '柒' => 7,
        '八' | '捌' => 8,
        '九' | '玖' => 9,
        _ => return None,
    })
}

fn episode_ordinal(token: &str) -> Option<u32> {
    if !(1..=8).contains(&token.chars().count()) {
        return None;
    }
    if let Some(number) = token.chars().try_fold(0, |total, c| {
        episode_digit(c).map(|digit| total * 10 + digit)
    }) {
        return (number > 0).then_some(number);
    }
    let (mut total, mut section, mut digit) = (0, 0, 0);
    for c in token.chars() {
        match c {
            '万' => {
                total += (section + digit) * 10_000;
                section = 0;
            }
            '十' | '拾' => section += digit.max(1) * 10,
            '百' | '佰' => section += digit.max(1) * 100,
            '千' | '仟' => section += digit.max(1) * 1000,
            c if !matches!(c, '0'..='9' | '０'..='９') => {
                digit = episode_digit(c)?;
                continue;
            }
            _ => return None,
        }
        digit = 0;
    }
    let number = total + section + digit;
    (number > 0).then_some(number)
}

fn episode_heading_number(trimmed: &str) -> Option<u32> {
    if trimmed.chars().take(65).count() > 64 {
        return None;
    }
    let (head, bracketed) = match trimmed.strip_prefix('【') {
        Some(head) => (head, true),
        None => (trimmed, false),
    };
    let head = head.strip_prefix('第')?;
    let split = head.find(['话', '話'])?;
    let ordinal = episode_ordinal(head[..split].trim_matches([' ', '\u{3000}']))?;
    let tail = &head[split..];
    let tail = tail.strip_prefix(['话', '話'])?;
    let title = if bracketed {
        tail.strip_prefix('】')?.trim_start_matches([' ', '\u{3000}'])
    } else {
        let title = tail.trim_start_matches([' ', '\u{3000}'])
            .strip_prefix(['：', ':'])?
            .trim_start_matches([' ', '\u{3000}']);
        if title.is_empty() || title.starts_with(char::is_whitespace) {
            return None;
        }
        title
    };
    if title.chars().take(41).count() > 40 {
        return None;
    }
    let title = title.trim_start_matches(|c| "　 \t:：、.．-—～~·|｜".contains(c))
        .trim_end_matches(|c: char| c.is_whitespace() || ":：、.．-—".contains(c));
    let length = title.chars().count();
    if (length >= 14 && title.ends_with(|c| "。！？…!?；;，、：,:".contains(c)))
        || (length >= 22 && title.contains(['。', '，']))
    {
        return None;
    }
    Some(ordinal)
}

fn episode_offsets(text: &str) -> Vec<usize> {
    if !text.contains(['话', '話']) {
        return Vec::new();
    }
    let mut lines = text.split_inclusive('\n').peekable();
    let (mut offset, mut previous, mut prev_blank) = (0, 0, true);
    let mut fenced: Option<Fence> = None;
    let mut offsets = Vec::new();
    while let Some(raw) = lines.next() {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim();
        let framed = prev_blank || lines.peek().map_or(true, |line| line.trim().is_empty());
        prev_blank = trimmed.is_empty();
        if let Some(fence) = fenced {
            if fence.closes(line) {
                fenced = None;
            }
            continue;
        }
        if let Some(fence) = Fence::open(line) {
            fenced = Some(fence);
            continue;
        }
        if framed {
            if let Some(number) = episode_heading_number(trimmed) {
                // A duplicate or reset is ambiguous, not permission to change prose order.
                if number <= previous || offsets.len() >= 4096 {
                    return Vec::new();
                }
                previous = number;
                offsets.push(start);
            }
        }
    }
    if offsets.len() < 2 {
        offsets.clear();
    }
    offsets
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

    let episode_marks = if policy == HeadingPolicy::Legacy {
        episode_offsets(text)
    } else {
        Vec::new()
    };
    let mut fenced: Option<(Fence, usize)> = None;
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let end = start + content.len();
        offset += raw.len();

        if let Some((fence, fence_start)) = fenced {
            if fence.closes(content) {
                para_start = fence_start;
                para_end = end;
                para.push_str(&text[para_start..para_end]);
                flush_para!();
                fenced = None;
            }
            continue;
        }
        if policy == HeadingPolicy::Legacy {
            if let Some(fence) = Fence::open(content) {
                flush_para!();
                fenced = Some((fence, start));
                continue;
            }
        }

        let trimmed = content.trim();
        if trimmed.is_empty() {
            flush_para!();
            continue;
        }

        let heading = match policy {
            HeadingPolicy::Legacy if episode_marks.binary_search(&start).is_ok() =>
                Some((2, trimmed.to_owned())),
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
    if let Some((_, fence_start)) = fenced {
        para_start = fence_start;
        para_end = text.len();
        para.push_str(&text[para_start..para_end]);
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
    fn legacy_episode_headings_share_exact_python_fixture() {
        let source = include_str!("../../../tests/fixtures/episode-headings.txt");
        let (book, _) = reconstruct(source, "潮汐小册");
        let titles: Vec<_> = book.chapters.iter().map(|chapter| chapter.title.as_str()).collect();
        assert_eq!(titles, ["【第一話】潮声", "第２话：纸桥", "【第四話】　归信"]);
        let blocks = &book.chapters[0].blocks;
        for retained in ["“第３話：你只是把它当作谜面。”", "第３话：候船", "【第三話】源码示例"] {
            assert!(blocks.iter().any(|block| block.text.contains(retained)));
        }
        assert!(blocks.iter().any(|block| block.text == "```txt\n\n【第三話】源码示例\n\n```"));
        assert_eq!(heading_of("第２话：纸桥"), None); // No context in this single-line API.
        let markdown = format!("# 主章\n\n{source}");
        let (explicit, _) = reconstruct_inner(&markdown, BookMeta::default(), HeadingPolicy::MarkdownAtxHierarchy);
        assert_eq!(explicit.chapters.len(), 1);
        assert_eq!(explicit.chapters[0].title, "主章");
    }

    #[test]
    fn legacy_episode_headings_hold_ambiguous_or_unpaired_sequences() {
        for headings in [
            vec!["【第一話】毫无旁证"],
            vec!["【第一話】镜头", "第一话：回顾"],
            vec!["第２话：纸桥", "【第一話】回头"],
            vec!["【第一話】桥口", "【第二話：标点不配对", "第三话没有明确分隔"],
        ] {
            let source = headings.iter().map(|h| format!("{h}\n这句话应该保留。")).collect::<Vec<_>>().join("\n\n");
            let (book, _) = reconstruct(&source, "测试");
            assert_eq!(book.chapters.len(), 1, "{headings:?}");
            assert_eq!(book.chapters[0].title, "正文");
            for heading in headings {
                assert!(book.chapters[0].blocks.iter().any(|block| block.text.contains(heading)));
            }
        }
    }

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
    fn legacy_fence_preserves_literal_rows_and_byte_span_between_regular_paragraphs() {
        let preamble = "第一章 正文\r\n外部折行\r\n继续。\r\n";
        let fence = "  ````lua\r\n# Not a chapter\r\n第二章 仍然是代码\r\n\r\n\tprint('山')  \r\n```\r\n~~~~\r\n```` fake\r\n  `````  ";
        let source = format!("{preamble}{fence}\r\n随后仍是\r\n一段。\r\n第二章 真章节\r\n正文。");
        let (book, stats) = reconstruct(&source, "试读");
        assert_eq!(stats.headings, 2);
        assert_eq!(stats.paragraphs, 4);
        assert_eq!(book.chapters[1].title, "第二章 真章节");
        let first = &book.chapters[0].blocks;
        assert_eq!(first[1].text, "外部折行继续。");
        assert_eq!(first[2].kind, BlockKind::Paragraph);
        assert_eq!(first[2].text, fence);
        assert_eq!(first[2].span, Some(Span::new(preamble.len(), preamble.len() + fence.len())));
        assert_eq!(first[3].text, "随后仍是一段。");
    }

    #[test]
    fn legacy_unclosed_tilde_fence_stays_literal_to_eof_but_strict_policy_still_rejects() {
        let before = "# 开篇\n";
        let fence = "~~~ text\n# 非标题\n逐字保留  \n";
        let source = format!("{before}{fence}");
        let (book, stats) = reconstruct(&source, "试读");
        assert_eq!(stats.headings, 1);
        assert_eq!(stats.paragraphs, 1);
        assert_eq!(book.chapters[0].blocks[1].text, fence);
        assert_eq!(book.chapters[0].blocks[1].span, Some(Span::new(before.len(), source.len())));
        assert!(matches!(
            reconstruct_with_heading_policy(&source, BookMeta::default(), HeadingPolicy::MarkdownAtxHierarchy),
            Err(MarkdownHierarchyError::Fence(2))
        ));
    }

    #[test]
    fn fence_like_inline_code_and_four_space_indentation_do_not_swallow_headings() {
        let text = "```内联```\n    ```not-root\n\t~~~not-root\n# Real chapter\n可见正文。";
        let (book, stats) = reconstruct(text, "试读");
        assert_eq!(stats.headings, 1);
        assert_eq!(book.chapters.last().unwrap().title, "Real chapter");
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

    #[test]
    fn strict_decoded_historical_positional_headings_keep_all_one_hundred_source_boundaries() {
        let digits = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
        let mut text = String::new();
        let mut expected = Vec::new();
        for number in 1..=100 {
            let token = match number {
                11 => "壹壹".into(),
                14 => "十四".into(),
                16 => "十六".into(),
                21 => "二１".into(),
                30 => "三零".into(),
                57 => "５七".into(),
                75 => "柒拾伍".into(),
                87 => "八十七".into(),
                100 => "一〇〇".into(),
                other => other.to_string().bytes().map(|byte| digits[(byte - b'0') as usize]).collect::<String>(),
            };
            let title = format!("第{token}回 原题{number}");
            let body = format!("本段保留第{number}回的原文𠮷；作者提到第一〇〇回。");
            let start = text.len();
            text.push_str(&title);
            text.push_str("\r\n\r\n");
            text.push_str(&body);
            text.push_str("\r\n\r\n");
            expected.push((title, body, Span::new(start, text.len())));
        }

        let signed = format!("\u{FEFF}{text}");
        let (decoded, guess) = crate::encoding::decode_strict(signed.as_bytes(), None).unwrap();
        assert_eq!(decoded, text);
        assert!(guess.had_bom);
        assert_eq!(guess.label, "utf-8");
        let (book, stats) = reconstruct(&decoded, "章回体原稿");
        assert_eq!((book.chapters.len(), stats.headings, stats.paragraphs), (100, 100, 100));
        for (index, (chapter, (title, body, full_span))) in book.chapters.iter().zip(expected).enumerate() {
            assert_eq!(chapter.id, format!("ch{index:03}"));
            assert_eq!(chapter.title, title);
            assert_eq!(chapter.span, Some(full_span));
            let [heading, prose] = chapter.blocks.as_slice() else {
                panic!("one heading and one paragraph expected at chapter {index}");
            };
            assert_eq!(heading.kind, BlockKind::Heading {level: 2});
            assert_eq!(prose.kind, BlockKind::Paragraph);
            assert_eq!(heading.span.unwrap().slice(&decoded), Some(title.as_str()));
            assert_eq!(prose.span.unwrap().slice(&decoded), Some(body.as_str()));
            assert_eq!(prose.text, body);
        }
        assert!(heading_of("作者写到第一〇〇回。").is_none());
        assert!(heading_of("（壹壹）附带说明").is_none());
    }
}
