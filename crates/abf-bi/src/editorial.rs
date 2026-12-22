//! Deterministic, read-only editorial signals. Explicit markers and lexical hits
//! are observations, not inferred facts about a story or its readers.

use abf_ir::{Block, BlockKind, Book, Chapter, Span};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_EVIDENCE: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BiOptions {
    pub character_names: Vec<String>,
    pub terms: Vec<TermRule>,
    /// Exact user-selected review terms. Matches are not safety ratings.
    pub watch_terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermRule {
    pub preferred: String,
    pub variants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAnchor {
    pub chapter_id: String,
    pub chapter_index: usize,
    pub block_index: Option<usize>,
    /// Original source range of the whole block, not of the substring.
    pub source_span: Option<Span>,
}

impl SourceAnchor {
    pub(crate) fn new(chapter: &Chapter, chapter_index: usize, block: Option<usize>) -> Self {
        Self {
            chapter_id: chapter.id.clone(),
            chapter_index,
            block_index: block,
            source_span: match block {
                Some(i) => chapter.blocks[i].span,
                None => chapter.span,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub anchor: SourceAnchor,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedCount {
    pub name: String,
    pub count: usize,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cooccurrence {
    pub first: String,
    pub second: String,
    /// Number of distinct blocks containing both names, not a semantic relationship.
    pub count: usize,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryMarker {
    pub label: String,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Foreshadowing {
    pub label: String,
    pub setups: Vec<Evidence>,
    pub payoffs: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoodPoint {
    pub chapter_index: usize,
    pub positive: usize,
    pub negative: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantCount {
    pub value: String,
    pub count: usize,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermFinding {
    pub preferred: String,
    pub preferred_count: usize,
    pub variants: Vec<VariantCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureFinding {
    pub kind: String,
    pub anchor: SourceAnchor,
    pub rationale: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorialReport {
    pub characters: Vec<NamedCount>,
    #[serde(default)]
    pub dialogue_turns: crate::DialogueTurnReport,
    pub cooccurrences: Vec<Cooccurrence>,
    pub timeline: Vec<StoryMarker>,
    pub scenes: Vec<StoryMarker>,
    pub foreshadowing: Vec<Foreshadowing>,
    #[serde(default)]
    pub continuity: crate::NarrativeContinuityReport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_dates: Option<crate::EventDateReview>,
    pub mood: Vec<MoodPoint>,
    pub terms: Vec<TermFinding>,
    pub watch_hits: Vec<NamedCount>,
    pub structure: Vec<StructureFinding>,
    #[serde(default)]
    pub volume_intent: crate::VolumeIntentReport,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketingDraft {
    pub title_candidates: Vec<String>,
    pub description_candidates: Vec<String>,
    pub selling_points: Vec<String>,
    pub audience_profile: String,
    pub channel_suggestions: Vec<String>,
    pub basis: String,
}

fn exact_count(value: &str, term: &str) -> usize {
    if term.is_empty() {
        return 0;
    }
    let ascii_word_boundary = |c: char| c.is_ascii_alphanumeric() || c == '_';
    value
        .match_indices(term)
        .filter(|(i, _)| {
            let left = value[..*i].chars().next_back();
            let right = value[*i + term.len()..].chars().next();
            (!term.starts_with(ascii_word_boundary) || !left.is_some_and(ascii_word_boundary))
                && (!term.ends_with(ascii_word_boundary) || !right.is_some_and(ascii_word_boundary))
        })
        .count()
}

pub(crate) fn speaker(block: &Block) -> Option<&str> {
    if block.kind != BlockKind::Dialogue {
        return None;
    }
    let (name, _) = block.text.split_once(['：', ':', '　'])?;
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 24
        || !name.chars().any(char::is_alphabetic)
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '·' | '-' | '\''))
    {
        return None;
    }
    Some(name)
}

fn record_hit(target: &mut Vec<Evidence>, evidence: &Evidence) {
    if target.len() < MAX_EVIDENCE {
        target.push(evidence.clone());
    }
}

const POSITIVE: &[&str] = &[
    "微笑", "欢笑", "欢喜", "欣慰", "希望", "喜悦", "joy", "hope",
];
const NEGATIVE: &[&str] = &[
    "忧伤", "悲伤", "惊恐", "愤怒", "绝望", "痛苦", "fear", "grief",
];

pub(crate) fn editorial(
    book: &Book,
    options: &BiOptions,
    suggestions: &[super::Suggestion],
) -> EditorialReport {
    let mut report = EditorialReport::default();
    let names: BTreeSet<_> = options
        .character_names
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .chain(
            book.chapters
                .iter()
                .flat_map(|c| c.blocks.iter())
                .filter_map(speaker),
        )
        .collect();
    report.characters = names
        .into_iter()
        .map(|n| NamedCount {
            name: n.to_owned(),
            count: 0,
            evidence: Vec::new(),
        })
        .collect();
    report.watch_hits = options
        .watch_terms
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|n| NamedCount {
            name: n.to_owned(),
            count: 0,
            evidence: Vec::new(),
        })
        .collect();
    report.terms = options
        .terms
        .iter()
        .filter(|rule| !rule.preferred.trim().is_empty())
        .map(|rule| {
            let preferred = rule.preferred.trim();
            TermFinding {
                preferred: preferred.to_owned(),
                preferred_count: 0,
                variants: rule
                    .variants
                    .iter()
                    .map(|value| value.trim())
                    .filter(|value| !value.is_empty() && *value != preferred)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .map(|value| VariantCount {
                        value: value.to_owned(),
                        count: 0,
                        evidence: Vec::new(),
                    })
                    .collect(),
            }
        })
        .collect();

    let mut pairs: BTreeMap<(usize, usize), (usize, Vec<Evidence>)> = BTreeMap::new();
    let mut markers: BTreeMap<String, Foreshadowing> = BTreeMap::new();
    for (ci, chapter) in book.chapters.iter().enumerate() {
        let mut mood = MoodPoint {
            chapter_index: ci,
            positive: 0,
            negative: 0,
        };
        for (bi, block) in chapter.blocks.iter().enumerate() {
            let value = block.text.trim();
            if value.is_empty() || block.kind == BlockKind::Separator {
                continue;
            }
            let evidence = Evidence {
                anchor: SourceAnchor::new(chapter, ci, Some(bi)),
                excerpt: super::truncate_chars(value, 100),
            };
            if let Some((marker, content)) =
                value.strip_prefix('【').and_then(|v| v.split_once('】'))
            {
                let label = content.trim().trim_start_matches(['：', ':']).trim();
                if !label.is_empty() {
                    let mark = StoryMarker {
                        label: label.to_owned(),
                        evidence: evidence.clone(),
                    };
                    match marker {
                        "时间" => {
                            report.timeline.push(mark);
                            continue;
                        }
                        "场景" => {
                            report.scenes.push(mark);
                            continue;
                        }
                        "伏笔" | "回收" => {
                            let thread =
                                markers
                                    .entry(label.to_owned())
                                    .or_insert_with(|| Foreshadowing {
                                        label: label.to_owned(),
                                        ..Default::default()
                                    });
                            if marker == "伏笔" {
                                thread.setups.push(evidence);
                            } else {
                                thread.payoffs.push(evidence);
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            let mut found = Vec::new();
            for (i, entry) in report.characters.iter_mut().enumerate() {
                let count = exact_count(value, &entry.name);
                if count > 0 {
                    entry.count += count;
                    record_hit(&mut entry.evidence, &evidence);
                    found.push(i);
                }
            }
            for (offset, &a) in found.iter().enumerate() {
                for &b in &found[offset + 1..] {
                    let hit = pairs.entry((a, b)).or_default();
                    hit.0 += 1;
                    record_hit(&mut hit.1, &evidence);
                }
            }
            for entry in &mut report.watch_hits {
                let count = exact_count(value, &entry.name);
                if count > 0 {
                    entry.count += count;
                    record_hit(&mut entry.evidence, &evidence);
                }
            }
            for term in &mut report.terms {
                term.preferred_count += exact_count(value, &term.preferred);
                for variant in &mut term.variants {
                    let count = exact_count(value, &variant.value);
                    if count > 0 {
                        variant.count += count;
                        record_hit(&mut variant.evidence, &evidence);
                    }
                }
            }
            mood.positive += POSITIVE
                .iter()
                .map(|k| exact_count(value, k))
                .sum::<usize>();
            mood.negative += NEGATIVE
                .iter()
                .map(|k| exact_count(value, k))
                .sum::<usize>();
        }
        report.mood.push(mood);
    }

    report.cooccurrences = pairs
        .into_iter()
        .map(|((a, b), (count, evidence))| Cooccurrence {
            first: report.characters[a].name.clone(),
            second: report.characters[b].name.clone(),
            count,
            evidence,
        })
        .collect();
    report.cooccurrences.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.first.cmp(&b.first))
            .then_with(|| a.second.cmp(&b.second))
    });
    report.characters.retain(|entry| entry.count > 0);
    report
        .characters
        .sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    report.watch_hits.retain(|entry| entry.count > 0);
    report.terms.retain_mut(|term| {
        term.variants.retain(|v| v.count > 0);
        term.preferred_count > 0 || !term.variants.is_empty()
    });
    report.foreshadowing = markers.into_values().collect();
    report.continuity = crate::analyze_narrative_continuity(&report.timeline, &report.foreshadowing);
    report.event_dates = crate::analyze_event_dates(book);
    report.structure = structure_findings(book, suggestions, &report.scenes, &report.timeline);
    report.volume_intent = crate::analyze_volume_intent(book);
    report.dialogue_turns = crate::analyze_dialogue_turns(book);
    if report.volume_intent.declarations > 0 {
        report.structure.retain(|finding| finding.kind != "volume_break");
    }
    for volume in &report.volume_intent.volumes {
        report.structure.push(StructureFinding {
            kind: "author_volume_preview".into(),
            anchor: volume.declaration.clone(),
            rationale: format!("作者明示分卷 {}：含 {} 章。这里只供审阅，未改书稿。", volume.ordinal, volume.chapter_count),
        });
    }
    for issue in &report.volume_intent.issues {
        use crate::VolumeIssueKind::*;
        let rationale = match issue.kind {
            DuplicateChapterIdentity => "章节标识不唯一或为空，无法定位分卷。",
            MissingFirstDeclaration => "首章未声明分卷，请先明确未归组的前置章节。",
            InvalidLabel => "分卷名称为空、过长或包含控制字符。",
            NotAtChapterStart => "分卷标记不在章节起始处。",
            DuplicateDeclarationInChapter => "同一章内存在多条分卷声明。",
            RepeatedLabel => "分卷名称重复，未自动合并。",
        };
        report.structure.push(StructureFinding {
            kind: "author_volume_hold".into(),
            anchor: issue.anchor.clone(),
            rationale: rationale.into(),
        });
    }
    report
}

fn structure_findings(
    book: &Book,
    suggestions: &[super::Suggestion],
    scenes: &[StoryMarker],
    timeline: &[StoryMarker],
) -> Vec<StructureFinding> {
    let mut results: Vec<_> = suggestions
        .iter()
        .filter_map(|s| {
            let i = s.chapter_index?;
            let ch = book.chapters.get(i)?;
            Some(StructureFinding {
                kind: s.kind.clone(),
                anchor: SourceAnchor::new(ch, i, None),
                rationale: s.message.clone(),
            })
        })
        .collect();
    let sizes: Vec<_> = book.chapters.iter().map(Chapter::word_count).collect();
    let total: usize = sizes.iter().sum();
    if book.chapters.len() >= 4 && total >= 6000 {
        let mut prefix = 0usize;
        let mut candidate = None;
        for (i, size) in sizes.iter().copied().enumerate() {
            if i >= 2 && i + 2 <= sizes.len() && prefix > 0 && prefix < total {
                let imbalance = prefix.abs_diff(total - prefix);
                let marker_penalty = if scenes.iter().chain(timeline).any(|m| {
                    m.evidence.anchor.chapter_index == i
                        && m.evidence.anchor.block_index.unwrap_or(usize::MAX) <= 1
                }) {
                    0
                } else {
                    total / 20
                };
                let rank = imbalance.saturating_add(marker_penalty);
                if candidate.is_none_or(|(best, _, _)| rank < best) {
                    candidate = Some((rank, i, prefix));
                }
            }
            prefix += size;
        }
        if let Some((_, i, prefix)) = candidate {
            results.push(StructureFinding {
                kind: "volume_break".into(),
                anchor: SourceAnchor::new(&book.chapters[i], i, None),
                rationale: format!(
                    "可在此章前分卷：前卷约 {prefix} 字，后卷约 {} 字，篇幅相对平衡。",
                    total - prefix
                ),
            });
        }
    }
    // Only explicit changes support a transition-review hint; avoid guessing
    // whether unlabeled narrative text really lacks a transition.
    for (i, chapter) in book.chapters.iter().enumerate().skip(1) {
        for (markers, signal) in [(scenes, "场景"), (timeline, "时间")] {
            let prev = markers
                .iter()
                .rev()
                .find(|m| m.evidence.anchor.chapter_index == i - 1);
            let next = markers
                .iter()
                .find(|m| m.evidence.anchor.chapter_index == i);
            if let (Some(a), Some(b)) = (prev, next) {
                if a.label != b.label && b.evidence.anchor.block_index == Some(0) {
                    results.push(StructureFinding {
                        kind: "review_transition".into(),
                        anchor: SourceAnchor::new(chapter, i, Some(0)),
                        rationale: format!(
                            "显式{signal}由「{}」变为「{}」；请检查章际是否需要过渡。",
                            a.label, b.label
                        ),
                    });
                }
            }
        }
    }
    results
}

pub(crate) fn marketing(book: &Book) -> MarketingDraft {
    let meta = &book.meta;
    let mut draft = MarketingDraft {
        basis: "基于书稿现有元数据与正文的本地编辑草稿；不是市场调查或平台审核结论。".into(),
        ..Default::default()
    };
    let title = meta.title.trim();
    if !title.is_empty() {
        draft.title_candidates.push(title.into());
        if let Some(subtitle) = meta
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty() && *value != title)
        {
            draft.title_candidates.push(format!("{title}：{subtitle}"));
        }
    }
    if let Some(description) = meta
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        draft
            .description_candidates
            .push(super::truncate_chars(description, 220));
    }
    let opening = book
        .chapters
        .iter()
        .flat_map(|c| c.blocks.iter())
        .find(|b| {
            b.kind == BlockKind::Paragraph
                && !b.text.trim().is_empty()
                && !b.text.trim().starts_with('【')
        });
    if let Some(block) = opening {
        let excerpt = format!(
            "开篇节选：{}",
            super::truncate_chars(block.text.trim(), 140)
        );
        draft.description_candidates.push(excerpt);
    }
    if !book.chapters.is_empty() {
        draft
            .selling_points
            .push(format!("全书按 {} 章组织。", book.chapters.len()));
    }
    let subject = meta.subject.as_deref().unwrap_or("").trim();
    if !subject.is_empty() {
        draft.selling_points.push(format!("内容主题：{subject}。"));
    }
    let (audience, channel) = if ["小说", "文学", "fiction"]
        .iter()
        .any(|k| subject.contains(k))
    {
        ("喜欢人物与情节叙事的读者", "小说征稿栏目或电子书内容平台")
    } else if ["教材", "教辅", "教育"].iter().any(|k| subject.contains(k)) {
        ("希望系统学习相关主题的读者", "教育类出版机构或课程配套渠道")
    } else if ["学术", "研究", "专著"].iter().any(|k| subject.contains(k)) {
        ("相关领域的研究与专业读者", "学术出版社或专业书系")
    } else {
        (
            "根据主题和样章再确认目标读者",
            "先核对对应体裁的出版社投稿须知",
        )
    };
    draft.audience_profile = audience.into();
    draft.channel_suggestions.push(channel.into());
    draft
}
