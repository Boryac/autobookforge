//! # abf-bi —— 书稿体检 BI 看板（PRD #40 / #42）
//!
//! 纯确定性统计（无模型、零网络）：章节字数分布、对白占比、平均句长、简易可读性、
//! 重复段落检测，以及**非侵入式**结构优化建议（只提议，不修改原文）。
//! 输出可序列化为 [`BookBiReport`]，并渲染为可归档 Markdown。

mod continuity;
mod dialogue_turns;
mod editorial;
mod entities;
mod event_dates;
mod semantic_diff;
mod volume_intent;

pub use volume_intent::{analyze_volume_intent, DeclaredVolume, VolumeIntentReport, VolumeIntentStatus, VolumeIssue, VolumeIssueKind};

pub use continuity::{
    analyze_narrative_continuity, CalendarDay, DateIssue, DateReversal, DeclaredTime,
    NarrativeContinuityReport, NarrativeTimePoint, ThreadContinuity, ThreadObservation,
};

pub use dialogue_turns::{analyze_dialogue_turns, ChapterDialogueTurns, DialogueCoverage, DialogueTurnReport, LiteralSpeakerTurns};

pub use editorial::{
    BiOptions, Cooccurrence, EditorialReport, Evidence, Foreshadowing, MarketingDraft,
    MoodPoint, NamedCount, SourceAnchor, StoryMarker, StructureFinding, TermFinding,
    TermRule, VariantCount,
};

pub use event_dates::{analyze_event_dates, DatedEvent, EventDateConflict, EventDateReview, EventDayClaim};

pub use entities::{
    build_entity_index, EntityDefinition, EntityEntry, EntityIndex, EntityIndexError,
    EntityIndexOptions, EntityKind, EntityMention,
};

pub use semantic_diff::{
    compare_book_versions, BlockAmbiguity, BlockChange, BlockLocation, BookSemanticDiff, ChangeKind,
    ChapterAmbiguity, ChapterChange, ChapterLocation, MetaChange, SemanticDiffError,
};

use std::collections::BTreeMap;

use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};

/// 单章体检指标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterBi {
    pub index: usize,
    pub title: String,
    /// 全章字符数（含标题与正文）。
    pub chars: usize,
    /// 正文段数（含对白 / 语义块）。
    pub paragraphs: usize,
    /// 对白占比 0..1（对话块全文 + 引号内文字）。
    pub dialogue_ratio: f32,
    /// 平均句长（字符）。
    pub avg_sentence_len: f32,
    /// 简易可读性 0–100（句长越短越高）。
    pub readability: f32,
    pub headings: usize,
}

/// Book IR 中字面完全相同的正文段落，仅供编辑复核。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepeatedSegment {
    pub text: String,
    pub count: usize,
    pub chapters: Vec<usize>,
}

/// 结构优化建议（不篡改原文）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    /// 建议类型：chapter_long / chapter_short / long_sentence / repeated / dialogue_low / split_chapters。
    pub kind: String,
    /// 相关章节索引（全书级建议为 None）。
    pub chapter_index: Option<usize>,
    pub message: String,
}

/// 全书体检报告。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookBiReport {
    pub title: String,
    pub chapters: Vec<ChapterBi>,
    pub total_chars: usize,
    pub total_paragraphs: usize,
    pub dialogue_ratio: f32,
    pub readability: f32,
    /// 节奏评语：篇幅失衡 / 节奏平稳 / 节奏均衡。
    pub rhythm: String,
    pub repeated_paragraphs: Vec<RepeatedSegment>,
    pub suggestions: Vec<Suggestion>,
    #[serde(default)]
    pub editorial: EditorialReport,
    #[serde(default)]
    pub marketing: MarketingDraft,
    #[serde(default)]
    pub entity_index: EntityIndex,
}

fn is_sentence_end(c: char) -> bool {
    matches!(c, '。' | '！' | '？' | '!' | '?' | '；' | ';' | '…')
}

/// BI 句长启发式：已有标点终止一段有效文字，末尾未断句的文字也计一句。
/// 标点连写和收尾引号不单独计句（参照 UAX #29 SB8a–SB11，不是完整分句器）。
fn sentence_count(text: &str) -> usize {
    let mut count = 0;
    let mut has_content = false;
    for c in text.chars() {
        if is_sentence_end(c) {
            count += usize::from(has_content);
            has_content = false;
        } else if !c.is_whitespace()
            && !matches!(
                c,
                '「' | '」' | '『' | '』' | '“' | '”' | '‘' | '’' | '"' | '\''
                    | '（' | '）' | '(' | ')' | '【' | '】' | '[' | ']' | '《' | '》'
                    | '〈' | '〉' | '，' | '、' | '：' | ',' | ':' | '.' | '—' | '\u{feff}'
            )
        {
            has_content = true;
        }
    }
    count + usize::from(has_content)
}

/// 引号内文字字符数（「」『』“”""）。
fn quoted_chars(text: &str) -> usize {
    let mut count = 0usize;
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '「' | '『' | '“' => depth += 1,
            '」' | '』' | '”' => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            '"' => {
                if depth > 0 {
                    depth -= 1;
                } else {
                    depth += 1;
                }
            }
            _ if depth > 0 => count += 1,
            _ => {}
        }
    }
    count
}

fn readability_of(avg_sentence_len: f32) -> f32 {
    (100.0 - (avg_sentence_len - 8.0).max(0.0) * 2.5).clamp(0.0, 100.0).round()
}

/// 对整本书做确定性体检。
pub fn analyze(book: &Book) -> BookBiReport {
    analyze_with_options(book, &BiOptions::default())
}

/// 对原文做只读体检；可补充人物、术语规范和人工复核词表。
pub fn analyze_with_options(book: &Book, options: &BiOptions) -> BookBiReport {
    let mut report = analyze_base(book);
    report.editorial = editorial::editorial(book, options, &report.suggestions);
    report.marketing = editorial::marketing(book);
    report.entity_index = entities::defaults_for_bi(book, options);
    report
}

fn analyze_base(book: &Book) -> BookBiReport {
    let mut chapters = Vec::with_capacity(book.chapters.len());
    let mut total_sentence_chars = 0;
    let mut total_sentences = 0;
    // Borrow exact IR paragraph text: internal whitespace and line breaks are evidence.
    let mut para_seen: BTreeMap<&str, (usize, Vec<usize>)> = BTreeMap::new();

    for (ci, ch) in book.chapters.iter().enumerate() {
        let mut chars = 0usize;
        let mut paragraphs = 0usize;
        let mut dialogue_chars = 0usize;
        let mut sentences = 0usize;
        let mut sentence_chars = 0usize;
        let mut headings = 0usize;
        for b in &ch.blocks {
            let n = b.text.chars().count();
            chars += n;
            if !matches!(b.kind, BlockKind::Heading { .. } | BlockKind::Separator) {
                let count = sentence_count(&b.text);
                if count > 0 {
                    sentence_chars += n;
                    sentences += count;
                }
            }
            match b.kind {
                BlockKind::Paragraph => {
                    paragraphs += 1;
                    dialogue_chars += quoted_chars(&b.text);
                    if b.text.chars().filter(|c| !c.is_whitespace()).nth(11).is_some() {
                        let entry = para_seen.entry(&b.text).or_insert((0, Vec::new()));
                        entry.0 += 1;
                        if entry.1.last().copied() != Some(ci) {
                            entry.1.push(ci);
                        }
                    }
                }
                BlockKind::Dialogue => {
                    paragraphs += 1;
                    dialogue_chars += n;
                }
                BlockKind::StageDirection
                | BlockKind::Exercise
                | BlockKind::KnowledgeBox
                | BlockKind::Sidebar
                | BlockKind::Quote
                | BlockKind::Verse => {
                    paragraphs += 1;
                }
                BlockKind::Heading { .. } => headings += 1,
                BlockKind::Separator => {}
            }
        }
        total_sentence_chars += sentence_chars;
        total_sentences += sentences;
        // A length-based estimate over the sentence-scored text, not a reading grade.
        let avg = if sentences > 0 {
            sentence_chars as f32 / sentences as f32
        } else {
            0.0
        };
        chapters.push(ChapterBi {
            index: ci,
            title: ch.title.clone(),
            chars,
            paragraphs,
            dialogue_ratio: if chars > 0 { dialogue_chars as f32 / chars as f32 } else { 0.0 },
            avg_sentence_len: (avg * 10.0).round() / 10.0,
            readability: readability_of(avg),
            headings,
        });
    }

    let total_chars: usize = chapters.iter().map(|c| c.chars).sum();
    let total_paragraphs: usize = chapters.iter().map(|c| c.paragraphs).sum();
    let overall_avg = if total_sentences > 0 {
        total_sentence_chars as f32 / total_sentences as f32
    } else {
        0.0
    };
    let dialogue_chars: usize = book
        .chapters
        .iter()
        .flat_map(|c| c.blocks.iter())
        .map(|b| match b.kind {
            BlockKind::Dialogue => b.text.chars().count(),
            BlockKind::Paragraph => quoted_chars(&b.text),
            _ => 0,
        })
        .sum();

    // 重复段落（出现 ≥2 次）。
    let mut repeated_groups: Vec<_> = para_seen
        .into_iter()
        .filter(|(_, (count, _))| *count >= 2)
        .collect();
    repeated_groups.sort_by(|(a_text, (a_count, _)), (b_text, (b_count, _))| {
        b_count.cmp(a_count).then_with(|| a_text.len().cmp(&b_text.len()))
    });
    let repeated: Vec<_> = repeated_groups
        .into_iter()
        .take(10)
        .map(|(text, (count, chapters))| RepeatedSegment {
            text: text.to_owned(),
            count,
            chapters,
        })
        .collect();

    // 结构优化建议（非侵入：只提议）。
    let mut suggestions = Vec::new();
    if !chapters.is_empty() && total_chars > 0 {
        let mean = total_chars as f32 / chapters.len() as f32;
        for c in &chapters {
            if mean >= 400.0 && c.chars as f32 > mean * 2.0 && c.chars > 1500 {
                suggestions.push(Suggestion {
                    kind: "chapter_long".into(),
                    chapter_index: Some(c.index),
                    message: format!(
                        "《{}》篇幅过长（{} 字，约为全书均值的 {:.1} 倍），建议在场景或时间转折处拆分为两章",
                        c.title,
                        c.chars,
                        c.chars as f32 / mean
                    ),
                });
            }
            if mean >= 400.0 && (c.chars as f32) < mean * 0.35 && c.chars > 0 {
                suggestions.push(Suggestion {
                    kind: "chapter_short".into(),
                    chapter_index: Some(c.index),
                    message: format!(
                        "《{}》篇幅偏短（{} 字，仅均值的 {:.0}%），可考虑与相邻章节合并",
                        c.title,
                        c.chars,
                        c.chars as f32 / mean * 100.0
                    ),
                });
            }
        }
        // 篇幅极差 → 节奏评语。
        let max = chapters.iter().map(|c| c.chars).max().unwrap_or(0) as f32;
        let min = chapters.iter().map(|c| c.chars).min().unwrap_or(0).max(1) as f32;
        let rhythm = if chapters.len() >= 2 && max / min > 3.0 {
            "篇幅失衡"
        } else if chapters.len() >= 2 && max / min < 1.4 {
            "节奏均衡"
        } else {
            "节奏平稳"
        };
        let mut report = BookBiReport {
            title: book.meta.title.clone(),
            chapters: chapters.clone(),
            total_chars,
            total_paragraphs,
            dialogue_ratio: (dialogue_chars as f32 / total_chars as f32 * 1000.0).round() / 1000.0,
            readability: readability_of(overall_avg),
            rhythm: rhythm.to_string(),
            repeated_paragraphs: repeated,
            suggestions,
            editorial: EditorialReport::default(),
            marketing: MarketingDraft::default(),
        entity_index: EntityIndex::default(),
        };
        if overall_avg > 45.0 {
            report.suggestions.push(Suggestion {
                kind: "long_sentence".into(),
                chapter_index: None,
                message: format!(
                    "平均句长 {:.1} 字，长句偏多；建议拆分长句以提升阅读流畅度（可读性 {:.0}/100）",
                    overall_avg, report.readability
                ),
            });
        }
        if report.dialogue_ratio < 0.05 && chapters.len() >= 2 {
            report.suggestions.push(Suggestion {
                kind: "dialogue_low".into(),
                chapter_index: None,
                message: format!(
                    "对白占比仅 {:.0}%，叙事可能偏静态；可适当加入人物对话或场景动作",
                    report.dialogue_ratio * 100.0
                ),
            });
        }
        if !report.repeated_paragraphs.is_empty() {
            report.suggestions.push(Suggestion {
                kind: "repeated".into(),
                chapter_index: None,
                message: format!(
                    "检测到 {} 处完全相同的段落，请人工复核是否为刻意重复（例：{}）",
                    report.repeated_paragraphs.len(),
                    truncate_chars(&report.repeated_paragraphs[0].text, 24)
                ),
            });
        }
        if chapters.len() == 1 && total_chars > 10_000 {
            report.suggestions.push(Suggestion {
                kind: "split_chapters".into(),
                chapter_index: None,
                message: format!("全书仅 1 章且 {total_chars} 字，建议按场景或时间线分章"),
            });
        }
        return report;
    }

    BookBiReport {
        title: book.meta.title.clone(),
        chapters,
        total_chars,
        total_paragraphs,
        dialogue_ratio: 0.0,
        readability: readability_of(overall_avg),
        rhythm: "节奏平稳".into(),
        repeated_paragraphs: repeated,
        suggestions,
        editorial: EditorialReport::default(),
        marketing: MarketingDraft::default(),
        entity_index: EntityIndex::default(),
    }
}

fn truncate_chars(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{t}…")
    } else {
        t
    }
}

/// 渲染为 Markdown 体检报告。
pub fn render_markdown(report: &BookBiReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# 书稿体检 BI 报告 · {}\n\n", report.title));
    out.push_str(&format!(
        "- 全书字数：{} 字 · 正文段：{} · 对白占比：{:.1}% · 可读性：{:.0}/100 · 节奏：{}\n\n",
        report.total_chars,
        report.total_paragraphs,
        report.dialogue_ratio * 100.0,
        report.readability,
        report.rhythm
    ));
    out.push_str("## 章节节奏\n\n| 章 | 标题 | 字数 | 段数 | 对白占比 | 平均句长 | 可读性 |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for c in &report.chapters {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {:.0}% | {:.1} | {:.0} |\n",
            c.index + 1,
            c.title,
            c.chars,
            c.paragraphs,
            c.dialogue_ratio * 100.0,
            c.avg_sentence_len,
            c.readability
        ));
    }
    if !report.repeated_paragraphs.is_empty() {
        out.push_str("\n## 重复段落\n\n");
        for r in &report.repeated_paragraphs {
            out.push_str(&format!(
                "- 出现 {} 次（章节 {:?}）：{}\n",
                r.count,
                r.chapters.iter().map(|i| i + 1).collect::<Vec<_>>(),
                truncate_chars(&r.text, 40)
            ));
        }
    }
    out.push_str("\n## 结构优化建议（仅提议，不修改原文）\n\n");
    if report.suggestions.is_empty() {
        out.push_str("- 暂无结构性问题。\n");
    } else {
        for s in &report.suggestions {
            out.push_str(&format!("- [{}] {}\n", s.kind, s.message));
        }
    }
    render_editorial(report, &mut out);
    out.push_str("\n> 本报告由 AutoBookForge 确定性 BI 统计生成（无模型、零网络）。\n");
    out
}


fn render_editorial(report: &BookBiReport, out: &mut String) {
    let editor = &report.editorial;
    let line = |anchor: &SourceAnchor| {
        if let Some(block) = anchor.block_index {
            format!("第 {} 章，第 {} 块", anchor.chapter_index + 1, block + 1)
        } else {
            format!("第 {} 章", anchor.chapter_index + 1)
        }
    };
    if !editor.characters.is_empty() {
        out.push_str("\n## 人物频次与同段出现\n\n");
        for hit in &editor.characters {
            if let Some(first) = hit.evidence.first() {
                out.push_str(&format!("- {}：{} 次，首见 {}\n", hit.name, hit.count, line(&first.anchor)));
            }
        }
        for edge in &editor.cooccurrences {
            out.push_str(&format!("- {} / {}：同段 {} 次（不推断关系）\n", edge.first, edge.second, edge.count));
        }
    }
    for (heading, marks) in [("时间标记", &editor.timeline), ("场景标记", &editor.scenes)] {
        if !marks.is_empty() {
            out.push_str(&format!("\n## {heading}\n\n"));
            for mark in marks {
                out.push_str(&format!("- {}（{}）\n", continuity::markdown_label(&mark.label), line(&mark.evidence.anchor)));
            }
        }
    }
    if !editor.foreshadowing.is_empty() {
        out.push_str("\n## 伏笔标记\n\n");
        for item in &editor.foreshadowing {
            out.push_str(&format!("- {}：埋设 {} 处，回收 {} 处\n", continuity::markdown_label(&item.label), item.setups.len(), item.payoffs.len()));
        }
    }
    continuity::render_continuity(&editor.continuity, out);
    if let Some(events) = &editor.event_dates {
        event_dates::render(events, out);
    }
    dialogue_turns::render(&editor.dialogue_turns, out);
    if editor.mood.iter().any(|m| m.positive > 0 || m.negative > 0) {
        out.push_str("\n## 情绪词频（词表线索）\n\n");
        for m in &editor.mood {
            out.push_str(&format!("- 第 {} 章：正向 {}，负向 {}\n", m.chapter_index+1, m.positive, m.negative));
        }
    }
    if !editor.terms.is_empty() || !editor.watch_hits.is_empty() {
        out.push_str("\n## 术语与人工复核词\n\n");
        for t in &editor.terms {
            out.push_str(&format!("- 建议术语「{}」：{} 次\n", t.preferred, t.preferred_count));
            for v in &t.variants {
                out.push_str(&format!("  - 变体「{}」：{} 次\n", v.value, v.count));
            }
        }
        for hit in &editor.watch_hits {
            out.push_str(&format!("- 复核词「{}」：{} 次（待人工判读）\n", hit.name, hit.count));
        }
    }
    if !editor.structure.is_empty() {
        out.push_str("\n## 可定位的结构建议\n\n");
        for recommendation in &editor.structure {
            out.push_str(&format!("- {}：{}\n", line(&recommendation.anchor), recommendation.rationale));
        }
    }
    let draft = &report.marketing;
    if !draft.basis.is_empty() {
        out.push_str(&format!("\n## 宣发草稿与投稿方向\n\n> {}\n\n", draft.basis));
        for (label, values) in [
            ("书名", &draft.title_candidates),
            ("简介", &draft.description_candidates),
            ("卖点", &draft.selling_points),
            ("方向", &draft.channel_suggestions),
        ] {
            for value in values {
                out.push_str(&format!("- {label}：{value}\n"));
            }
        }
        out.push_str(&format!("- 读者：{}\n", draft.audience_profile));
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn book_with(chapters: Vec<(&str, Vec<Block>)>) -> Book {
        let mut b = Book::new(BookMeta {
            title: "体检测试".into(),
            ..Default::default()
        });
        for (i, (title, blocks)) in chapters.into_iter().enumerate() {
            let mut ch = Chapter::new(format!("c{i}"), title);
            ch.blocks = blocks;
            b.push(ch);
        }
        b
    }

    #[test]
    fn analyzes_rhythm_dialogue_and_readability() {
        let long_para = "这是一段很长的正文。".repeat(180);
        let mid_para = "第二章的正文内容。".repeat(75);
        let b = book_with(vec![
            ("第一章", vec![
                Block::heading(2, "第一章"),
                Block::paragraph(format!("他迫不急待地出发了。{long_para}")),
                Block::paragraph("「你来了。」她说。"),
            ]),
            ("第二章", vec![
                Block::heading(2, "第二章"),
                Block::paragraph(mid_para),
            ]),
            ("第三章", vec![
                Block::heading(2, "第三章"),
                Block::paragraph("短章。"),
            ]),
        ]);
        let r = analyze(&b);
        assert_eq!(r.chapters.len(), 3);
        assert_eq!(r.total_chars, r.chapters.iter().map(|c| c.chars).sum::<usize>());
        assert!(r.dialogue_ratio > 0.0, "引号内对白应计入对白占比");
        assert_eq!(r.rhythm, "篇幅失衡");
        assert!(r.suggestions.iter().any(|s| s.kind == "chapter_long"), "{:?}", r.suggestions);
        assert!(r.suggestions.iter().any(|s| s.kind == "chapter_short"), "{:?}", r.suggestions);
        let md = render_markdown(&r);
        assert!(md.contains("书稿体检 BI 报告"));
        assert!(md.contains("| 1 | 第一章 |"));
    }


    #[test]
    fn sentence_length_and_readability_ignore_heading_and_separator_text() {
        let body = "灯亮了。";
        let heading = "🌙目录".repeat(90);
        let separator = "——".repeat(80);
        let book = book_with(vec![
            ("Plain", vec![Block::paragraph(body)]),
            ("Styled", vec![
                Block::heading(2, heading.clone()),
                Block { kind: BlockKind::Separator, text: separator.clone(), span: None, translation: None },
                Block::paragraph(body),
            ]),
        ]);
        let baseline = analyze(&book_with(vec![
            ("Plain", vec![Block::paragraph(body)]),
            ("Styled", vec![Block::paragraph(body)]),
        ]));
        let report = analyze(&book);
        assert_eq!(report.chapters[0].avg_sentence_len, 4.0);
        assert_eq!(report.chapters[1].avg_sentence_len, 4.0);
        assert_eq!(report.chapters[1].readability, baseline.chapters[1].readability);
        assert_eq!(report.readability, baseline.readability);
        assert_eq!(report.chapters[1].headings, 1);
        assert_eq!(report.total_chars, baseline.total_chars + heading.chars().count() + separator.chars().count());
        assert!(!report.suggestions.iter().any(|item| item.kind == "long_sentence"));

        let long = analyze(&book_with(vec![("Body", vec![Block::paragraph(format!("{}。", "灯".repeat(60)))])]));
        assert_eq!(long.chapters[0].avg_sentence_len, 61.0);
        assert!(long.readability < report.readability);
        assert!(long.suggestions.iter().any(|item| item.kind == "long_sentence"));
    }

    #[test]
    fn repeated_paragraphs_are_detected() {
        let para = "夜色像一块浸了水的黑布，沉沉地压在山口上。";
        let b = book_with(vec![
            ("第一章", vec![Block::paragraph(para), Block::paragraph("其它内容。")]),
            ("第二章", vec![Block::paragraph(para)]),
        ]);
        let r = analyze(&b);
        assert_eq!(r.repeated_paragraphs.len(), 1);
        assert_eq!(r.repeated_paragraphs[0].count, 2);
        assert_eq!(r.repeated_paragraphs[0].chapters, vec![0, 1]);
        assert!(r.suggestions.iter().any(|s| s.kind == "repeated"));
    }

    #[test]
    fn dialogue_blocks_count_as_dialogue_ratio() {
        let b = book_with(vec![("剧本", vec![
            Block::stage_direction("【舞台】灯亮。"),
            Block::dialogue("先生：今日讲哪一首？"),
            Block::dialogue("学生：讲《山行》。"),
            Block::dialogue("先生：好，先读一遍。"),
        ])]);
        let r = analyze(&b);
        assert!(r.dialogue_ratio > 0.5, "对白块应占主要比例：{}", r.dialogue_ratio);
        assert!(r.readability >= 0.0 && r.readability <= 100.0);
    }

    #[test]
    fn empty_book_is_safe() {
        let b = Book::new(BookMeta { title: "空".into(), ..Default::default() });
        let r = analyze(&b);
        assert_eq!(r.total_chars, 0);
        assert!(r.chapters.is_empty());
        assert!(r.suggestions.is_empty());
    }
}
