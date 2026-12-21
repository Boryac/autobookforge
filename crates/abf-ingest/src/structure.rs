//! 启发式结构重建：把纯文本 / Markdown 还原为 Book IR（章 / 标题 / 段落 / 诗行组）。
//!
//! 段落策略（面向中文 TXT 常见的“硬折行”）：连续的、不以句末标点结尾的行视为
//! 同一段落的折行并合并；以句末标点结尾的行（或空行 / 标题 / 段首全角缩进）结束
//! 当前段落。从而在缺少空行分隔的存量文本上也能重建自然段。
//!
//! 诗行策略：合并之前先做「短行成组」判定（见 [`verse_run`]），齐言或自由体的
//! 连续短行保留为诗行组块，按行渲染，不被折行合并吞掉。

use std::sync::OnceLock;

use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter, Span};
use regex::Regex;

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // 第X章 / 第X回 / 第X节 / 第X卷 / 第X篇 / 第X部 / 第X集 / 第X辑，或常见特殊章名。
        Regex::new(
            r"^(第[零一二三四五六七八九十百千万0-9０-９两]+[章回节卷篇部集辑]|序章|楔子|前言|序言|引子|后记|尾声|附录|番外)",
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
    /// 识别出的诗行组数量。
    pub verses: usize,
    /// 识别出的语义块数量（对话 / 舞台指示 / 习题 / 知识点 / 旁注）。
    pub semantic: usize,
}

/// 语义标签前缀 → 块类型（教材教辅与剧本组件）。
fn tagged_kind(trimmed: &str) -> Option<BlockKind> {
    const TABLE: &[(&str, BlockKind)] = &[
        ("【舞台】", BlockKind::StageDirection),
        ("【舞台指示】", BlockKind::StageDirection),
        ("【习题】", BlockKind::Exercise),
        ("【练习】", BlockKind::Exercise),
        ("【例题】", BlockKind::Exercise),
        ("【答案】", BlockKind::Exercise),
        ("【思考题】", BlockKind::Exercise),
        ("【知识点】", BlockKind::KnowledgeBox),
        ("【要点】", BlockKind::KnowledgeBox),
        ("【提要】", BlockKind::KnowledgeBox),
        ("【小结】", BlockKind::KnowledgeBox),
        ("【旁注】", BlockKind::Sidebar),
        ("【边注】", BlockKind::Sidebar),
        ("【侧栏】", BlockKind::Sidebar),
    ];
    TABLE
        .iter()
        .find(|(tag, _)| trimmed.starts_with(tag))
        .map(|(_, kind)| *kind)
}

fn block_of_kind(kind: BlockKind, text: impl Into<String>) -> Block {
    match kind {
        BlockKind::StageDirection => Block::stage_direction(text),
        BlockKind::Exercise => Block::exercise(text),
        BlockKind::KnowledgeBox => Block::knowledge(text),
        BlockKind::Sidebar => Block::sidebar(text),
        BlockKind::Dialogue => Block::dialogue(text),
        _ => Block::paragraph(text),
    }
}

/// 剧本台词行：`角色名：台词`（角色名 1–6 字，不含标点；行首非标签 / 引号）。
fn dialogue_speaker(line: &str) -> Option<usize> {
    let t = line.trim();
    if t.starts_with('【') || t.starts_with('（') || t.starts_with('「') || t.chars().count() > 120 {
        return None;
    }
    let colon = t.find(['：', ':'])?;
    let speaker = &t[..colon];
    let n = speaker.chars().count();
    if n == 0 || n > 6 {
        return None;
    }
    if !speaker.chars().all(|c| c.is_alphanumeric() || c == '·' || c == ' ') {
        return None;
    }
    let colon_ch = t[colon..].chars().next()?;
    let rest = t[colon + colon_ch.len_utf8()..].trim();
    if rest.is_empty() {
        return None;
    }
    Some(colon)
}

/// 连续 ≥3 行 `角色：台词` 判为剧本对白组，返回行数（0 = 不是对白）。
fn dialogue_run(lines: &[Line], idx: usize, heading: impl Fn(&str) -> Option<(u8, String)>) -> usize {
    let mut n = 0usize;
    for line in &lines[idx..] {
        let t = line.content.trim();
        if t.is_empty() || heading(line.content).is_some() {
            break;
        }
        if dialogue_speaker(t).is_some() {
            n += 1;
        } else {
            break;
        }
    }
    if n >= 3 { n } else { 0 }
}

/// 源文本中的一行：内容与在原文中的字节区间。
struct Line<'a> {
    content: &'a str,
    start: usize,
    end: usize,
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

/// Opt-in source hierarchy. Legacy and ordinary imports retain their current behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeadingPolicy {
    #[default]
    Legacy,
    MarkdownAtxHierarchy,
}

impl HeadingPolicy {
    pub fn key(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::MarkdownAtxHierarchy => "markdown_atx_hierarchy",
        }
    }

    fn heading(self, line: &str) -> Option<(u8, String)> {
        match self {
            Self::Legacy => heading_of(line),
            Self::MarkdownAtxHierarchy => atx_heading(line),
        }
    }
}

// Only conventional standalone ATX syntax is structural here. Incidental
// hashes, quoted headings, and unmarked CJK labels remain authored content.
fn atx_heading(line: &str) -> Option<(u8, String)> {
    let line = line.trim_start_matches(' ');
    let level = line.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) || !matches!(line.as_bytes().get(level), Some(b' ' | b'\t')) {
        return None;
    }
    let rest = line[level..].trim();
    let unclosed = rest.trim_end_matches('#');
    let title = if unclosed.ends_with([' ', '\t']) {
        unclosed.trim_end()
    } else {
        rest
    };
    (!title.is_empty()).then(|| (level as u8, title.to_owned()))
}

#[derive(Debug, thiserror::Error)]
pub enum HeadingHierarchyError {
    #[error("Markdown ATX hierarchy does not support fenced source blocks (line {0})")]
    FencedBlock(usize),
    #[error("Markdown ATX hierarchy cannot interpret an indented heading safely (line {0})")]
    IndentedHeading(usize),
    #[error("Markdown ATX hierarchy found a subsection before the first # chapter (line {0})")]
    SubsectionBeforeChapter(usize),
    #[error("Markdown ATX hierarchy requires at least one '# Chapter' heading")]
    MissingChapter,
}

pub fn reconstruct_with_heading_policy(
    text: &str,
    meta: BookMeta,
    policy: HeadingPolicy,
) -> Result<(Book, StructureStats), HeadingHierarchyError> {
    if policy == HeadingPolicy::MarkdownAtxHierarchy {
        let mut has_chapter = false;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start_matches([' ', '\t']);
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                return Err(HeadingHierarchyError::FencedBlock(index + 1));
            }
            if let Some((level, _)) = atx_heading(trimmed) {
                let indent = &line[..line.len() - trimmed.len()];
                if indent.len() > 3 || indent.contains('\t') {
                    return Err(HeadingHierarchyError::IndentedHeading(index + 1));
                }
                if level == 1 {
                    has_chapter = true;
                } else if !has_chapter {
                    return Err(HeadingHierarchyError::SubsectionBeforeChapter(index + 1));
                }
            }
        }
        if !has_chapter {
            return Err(HeadingHierarchyError::MissingChapter);
        }
    }
    Ok(reconstruct_inner(text, meta, policy))
}

fn reconstruct_inner(text: &str, meta: BookMeta, policy: HeadingPolicy) -> (Book, StructureStats) {
    let heading = |line: &str| policy.heading(line);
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

    // 先切行并保留偏移，以便向前看待判定「短行成组」的诗行。
    let mut lines: Vec<Line> = Vec::new();
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        lines.push(Line {
            content,
            start: offset,
            end: offset + content.len(),
        });
        offset += raw.len();
    }

    let mut i = 0usize;
    while i < lines.len() {
        let Line {
            content,
            start,
            end,
        } = lines[i];
        i += 1;
        let trimmed = content.trim();
        if trimmed.is_empty() {
            flush_para!();
            continue;
        }

        if let Some((level, heading_title)) = heading(content) {
            flush_para!();
            stats.headings += 1;
            if policy == HeadingPolicy::MarkdownAtxHierarchy && level > 1 {
                // The opt-in validation above requires a preceding # chapter.
                if let Some(chapter) = cur.as_mut() {
                    chapter.blocks.push(Block::heading(level, heading_title).with_span(Span::new(start, end)));
                }
                continue;
            }
            if let Some(c) = cur.take() {
                book.push(build_chapter(counter, c.title, c.start, start, c.blocks));
                counter += 1;
            }
            let blocks = vec![Block::heading(level, heading_title.clone()).with_span(Span::new(start, end))];
            cur = Some(Cur {
                title: heading_title,
                start,
                blocks,
            });
            continue;
        }

        let verse_len = verse_run(&lines, i - 1, heading);

        // 语义标签块：教材组件（习题 / 知识点 / 旁注）与剧本舞台指示。
        if let Some(kind) = tagged_kind(trimmed) {
            flush_para!();
            if cur.is_none() {
                cur = Some(Cur {
                    title: "正文".to_string(),
                    start,
                    blocks: Vec::new(),
                });
            }
            let block = block_of_kind(kind, trimmed).with_span(Span::new(start, end));
            cur.as_mut().unwrap().blocks.push(block);
            stats.semantic += 1;
            continue;
        }

        // 剧本对白组：连续 ≥3 行 `角色：台词`。
        let dialogue_len = dialogue_run(&lines, i - 1, heading);
        if dialogue_len > 0 {
            flush_para!();
            if cur.is_none() {
                cur = Some(Cur {
                    title: "正文".to_string(),
                    start,
                    blocks: Vec::new(),
                });
            }
            let run_end = i - 1 + dialogue_len;
            for line in &lines[i - 1..run_end] {
                let block = Block::dialogue(line.content.trim()).with_span(Span::new(line.start, line.end));
                cur.as_mut().unwrap().blocks.push(block);
                stats.semantic += 1;
            }
            i = run_end;
            continue;
        }

        if verse_len > 0 {
            flush_para!();
            if cur.is_none() {
                cur = Some(Cur {
                    title: "正文".to_string(),
                    start,
                    blocks: Vec::new(),
                });
            }
            let last = &lines[i - 1 + verse_len - 1];
            let block = Block::verse(lines[i - 1..i - 1 + verse_len].iter().map(|l| l.content.trim()))
                .with_span(Span::new(start, last.end));
            cur.as_mut().unwrap().blocks.push(block);
            stats.verses += 1;
            i += verse_len - 1;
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

/// 诗行单行上限（字符数）：超过即按折行正文处理。
const VERSE_MAX_CHARS: usize = 16;

fn char_count(s: &str) -> usize {
    s.chars().count()
}

fn ends_clause(s: &str) -> bool {
    matches!(
        s.chars().next_back(),
        Some(
            '，' | '。' | '、' | '；' | '：' | '！' | '？' | '…' | '—' | '」' | '』' | '”' | '）'
                | ',' | ';' | '!' | '?'
        )
    )
}

/// 去掉首尾标点后的长度，用于判断「齐言」。
fn bare_len(s: &str) -> usize {
    s.trim_matches(|c: char| !c.is_alphanumeric()).chars().count().max(1)
}

/// 首尾与主体标点风格相反的行视为紧邻的正文（如诗后紧跟的短句），返回诗行的区间。
fn trim_outliers(flags: &[bool]) -> (usize, usize) {
    let n = flags.len();
    let (mut lo, mut hi) = (0, n);
    if n > 3 && flags[..n - 1].iter().all(|f| *f != flags[n - 1]) {
        hi = n - 1;
    }
    if hi - lo > 3 && flags[lo + 1..hi].iter().all(|f| *f != flags[lo]) {
        lo += 1;
    }
    (lo, hi)
}

/// 行首是否为承接标点（折行正文的续行、对话的收尾引号等）——诗行不会这样起头。
fn starts_with_continuation(s: &str) -> bool {
    matches!(
        s.chars().next(),
        Some(
            '，' | '。' | '、' | '；' | '：' | '！' | '？' | '…' | '—' | '」' | '』' | '”' | '）'
                | '》' | ',' | '.' | ';' | ':' | ')' | '"'
        )
    )
}

/// 从 `lines[idx]` 起识别诗行组，返回行数（0 = 不是诗行）。
///
/// 短行成组的两种形态，任一成立即判为诗行：
/// - 齐言：连续 ≥ 3 行去首尾标点后等长（五言 / 七言 / 三字经等，可不带标点）；
/// - 自由体：连续 ≥ 4 行，至少三分之二以标点收尾。
///
/// 全角缩进行视为小说段首（对话常见），以承接标点起头的行视为折行正文，含冒号的
/// 行（剧本对白 / 标签）不计入诗行；无法与折行正文区分的无标点不等长短行，仍按
/// 原有段落策略合并。
fn verse_run(lines: &[Line], idx: usize, heading: impl Fn(&str) -> Option<(u8, String)>) -> usize {
    let mut shapes: Vec<(usize, bool)> = Vec::new();
    for line in &lines[idx..] {
        let content = line.content;
        let t = content.trim();
        if content.starts_with('\u{3000}')
            || t.starts_with('【')
            || starts_with_continuation(t)
            || t.contains(['：', ':'])
            || !(2..=VERSE_MAX_CHARS).contains(&char_count(t))
            || heading(content).is_some()
        {
            break;
        }
        shapes.push((bare_len(t), ends_clause(t)));
    }
    let (lo, hi) = trim_outliers(&shapes.iter().map(|s| s.1).collect::<Vec<_>>());
    if lo > 0 {
        return 0;
    }
    let run = &shapes[lo..hi];
    let n = run.len();
    let bare = run.first().map(|s| s.0).unwrap_or(0);
    let equal_len = run.iter().all(|s| s.0 == bare && bare >= 3);
    let punctuated = run.iter().filter(|s| s.1).count();
    if (equal_len && n >= 3) || (n >= 4 && punctuated * 3 >= n * 2) {
        n
    } else {
        0
    }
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

    #[test]
    fn regular_verse_keeps_lines_without_punctuation() {
        // 齐言五言：无标点也不被折行合并；诗题行保持独立段落。
        let text = "第一章\n《登鹳雀楼》\n白日依山尽\n黄河入海流\n欲穷千里目\n更上一层楼\n他望了很久。\n";
        let (book, stats) = reconstruct(text, "诗集");
        let blocks = &book.chapters[0].blocks;
        assert_eq!(stats.verses, 1);
        assert_eq!(stats.paragraphs, 2);
        assert_eq!(blocks[1].text, "《登鹳雀楼》");
        assert!(matches!(blocks[2].kind, BlockKind::Verse));
        assert_eq!(blocks[2].text, "白日依山尽\n黄河入海流\n欲穷千里目\n更上一层楼");
        assert_eq!(
            blocks[2].span,
            Some(Span::new("第一章\n《登鹳雀楼》\n".len(), text.len() - "他望了很久。\n".len() - 1))
        );
        assert_eq!(blocks[3].text, "他望了很久。");
    }

    #[test]
    fn free_verse_needs_punctuated_lines() {
        let text = "轻轻的我走了，\n正如我轻轻的来；\n我轻轻的招手，\n作别西天的云彩。\n";
        let (book, stats) = reconstruct(text, "诗");
        assert_eq!(stats.verses, 1);
        assert_eq!(stats.paragraphs, 0);
        assert_eq!(book.chapters[0].blocks[0].text, "轻轻的我走了，\n正如我轻轻的来；\n我轻轻的招手，\n作别西天的云彩。");

        // 无标点的自由体短行不能与折行正文区分，按原有段落策略合并。
        let (book, stats) = reconstruct("明月几时有\n把酒问青天\n不知天上宫阙\n今夕是何年\n", "词");
        assert_eq!(stats.verses, 0);
        assert_eq!(book.chapters[0].blocks[0].text, "明月几时有把酒问青天不知天上宫阙今夕是何年");
    }

    #[test]
    fn indented_dialogue_stays_paragraphs() {
        let text = "　　「你叫什么名字？」\n　　「沈遇。」\n　　「多大了？」\n";
        let (book, stats) = reconstruct(text, "对话");
        assert_eq!(stats.verses, 0);
        assert_eq!(stats.paragraphs, 3);
        assert!(book.chapters[0].blocks.iter().all(|b| b.kind == BlockKind::Paragraph));
    }

    #[test]
    fn tagged_textbook_blocks_are_classified() {
        let text = "第一课\n【知识点】比喻：把甲物比作乙物。\n【例题】「月光如流水一般」用了什么修辞？\n【习题】仿写一个比喻句。\n【旁注】参见第三课。\n正文继续。\n";
        let (book, stats) = reconstruct(text, "教材");
        let blocks = &book.chapters[0].blocks;
        assert_eq!(stats.semantic, 4);
        assert_eq!(blocks[1].kind, BlockKind::KnowledgeBox);
        assert_eq!(blocks[2].kind, BlockKind::Exercise);
        assert_eq!(blocks[3].kind, BlockKind::Exercise);
        assert_eq!(blocks[4].kind, BlockKind::Sidebar);
        assert_eq!(blocks[5].kind, BlockKind::Paragraph);
        assert!(blocks[1].text.starts_with("【知识点】"));
    }

    #[test]
    fn script_dialogue_runs_become_dialogue_blocks() {
        let text = "【舞台】灯光渐亮，书童上场。\n先生：今日讲哪一首？\n书童：讲《山行》。\n先生：好，先读一遍。\n台下掌声。\n";
        let (book, stats) = reconstruct(text, "剧本");
        let blocks = &book.chapters[0].blocks;
        assert_eq!(stats.semantic, 4);
        assert_eq!(blocks[0].kind, BlockKind::StageDirection);
        assert_eq!(blocks[1].kind, BlockKind::Dialogue);
        assert_eq!(blocks[1].text, "先生：今日讲哪一首？");
        assert_eq!(blocks[2].kind, BlockKind::Dialogue);
        assert_eq!(blocks[3].kind, BlockKind::Dialogue);
        assert_eq!(blocks[4].kind, BlockKind::Paragraph);

        // 单行 / 两行 `他说：……` 不足以判为剧本，保持普通段落。
        let (book, stats) = reconstruct("他说：今天天气不错。\n她说：确实不错。\n然后两人出门了。\n", "小说");
        assert_eq!(stats.semantic, 0);
        assert!(book.chapters[0].blocks.iter().all(|b| b.kind == BlockKind::Paragraph));
    }
}

#[cfg(test)]
mod atx_hierarchy_tests {
    use super::*;

    #[test]
    fn explicit_hierarchy_preserves_subsection_levels_spans_and_chapter_ids() {
        let source = "# Title ###\r\n\r\nFirst body.\r\n\r\n## Nested ##\r\n\r\n### Details\r\n\r\n# Second\r\n";
        let policy = HeadingPolicy::MarkdownAtxHierarchy;
        let (book, stats) = reconstruct_with_heading_policy(source, BookMeta::default(), policy).unwrap();
        assert_eq!(stats.headings, 4);
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.chapters[0].title, "Title");
        assert_eq!(book.chapters[1].id, "ch001");
        let nested = book.chapters[0].blocks.iter().find(|block| block.text == "Nested").unwrap();
        assert_eq!(nested.kind, BlockKind::Heading { level: 2 });
        let span = nested.span.unwrap();
        assert_eq!(&source[span.start..span.end], "## Nested ##");
    }

    #[test]
    fn explicit_hierarchy_rejects_fence_orphan_and_indented_headings() {
        let parse = |text| reconstruct_with_heading_policy(text, BookMeta::default(), HeadingPolicy::MarkdownAtxHierarchy);
        assert!(matches!(parse("## Unknown\n# Chapter\n"), Err(HeadingHierarchyError::SubsectionBeforeChapter(1))));
        assert!(matches!(parse("# Chapter\n    ## Code\n"), Err(HeadingHierarchyError::IndentedHeading(2))));
        assert!(matches!(parse("# Chapter\n~~~md\n## Example\n~~~\n"), Err(HeadingHierarchyError::FencedBlock(2))));
        assert!(matches!(parse("Not a chapter\n"), Err(HeadingHierarchyError::MissingChapter)));
    }
}
