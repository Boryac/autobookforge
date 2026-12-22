//! Bounded, literal dialogue-turn census. No NER, quotations, or identity merging.
use crate::SourceAnchor;
use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_CHAPTERS: usize = 4096;
const MAX_BLOCKS: usize = 100_000;
const MAX_SPEAKERS: usize = 512;
const MAX_ANCHORS: usize = 6;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogueCoverage {
    #[default]
    NotEvaluated,
    NoDialogue,
    UnattributedOnly,
    SomeAttributed,
    AllAttributed,
    LimitExceeded,
    AmbiguousChapterIds,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterDialogueTurns {
    pub chapter: SourceAnchor,
    pub coverage: DialogueCoverage,
    pub dialogue_blocks: usize,
    pub attributed: usize,
    pub first_unattributed: Option<SourceAnchor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiteralSpeakerTurns {
    /// Exact authored prefix, not a person identity or alias assertion.
    pub label: String,
    pub turns: usize,
    pub chapter_count: usize,
    pub first_anchors: Vec<SourceAnchor>,
    pub last_anchor: SourceAnchor,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueTurnReport {
    pub coverage: DialogueCoverage,
    pub dialogue_blocks: usize,
    pub attributed: usize,
    pub chapters: Vec<ChapterDialogueTurns>,
    pub speakers: Vec<LiteralSpeakerTurns>,
}

fn coverage(total: usize, attributed: usize) -> DialogueCoverage {
    match (total, attributed) {
        (0, _) => DialogueCoverage::NoDialogue,
        (_, 0) => DialogueCoverage::UnattributedOnly,
        (a, b) if a == b => DialogueCoverage::AllAttributed,
        _ => DialogueCoverage::SomeAttributed,
    }
}
fn incomplete(coverage: DialogueCoverage) -> DialogueTurnReport {
    DialogueTurnReport {
        coverage,
        ..Default::default()
    }
}

pub fn analyze_dialogue_turns(book: &Book) -> DialogueTurnReport {
    if book.chapters.len() > MAX_CHAPTERS
        || book
            .chapters
            .iter()
            .fold(0usize, |n, ch| n.saturating_add(ch.blocks.len()))
            > MAX_BLOCKS
    {
        return incomplete(DialogueCoverage::LimitExceeded);
    }
    let mut ids = BTreeSet::new();
    if book
        .chapters
        .iter()
        .any(|ch| ch.id.trim().is_empty() || ch.id.len() > 512 || !ids.insert(ch.id.as_str()))
    {
        return incomplete(DialogueCoverage::AmbiguousChapterIds);
    }
    let mut report = DialogueTurnReport::default();
    let mut speakers = BTreeMap::<&str, (LiteralSpeakerTurns, usize)>::new();
    for (ci, ch) in book.chapters.iter().enumerate() {
        let (mut total, mut attributed, mut missing) = (0, 0, None);
        for (bi, b) in ch.blocks.iter().enumerate() {
            if b.kind != BlockKind::Dialogue {
                continue;
            }
            total += 1;
            // The typed Dialogue IR also permits an ideographic-space delimiter.
            let label = b.text.split_once(['：', ':', '　']).and_then(|(prefix, rest)| {
                // Existing lexical label restrictions plus an actual, nonempty turn.
                let name = crate::editorial::speaker(b)?;
                (name == prefix.trim() && !rest.trim().is_empty()).then_some(name)
            });
            let Some(label) = label else {
                if missing.is_none() {
                    missing = Some(SourceAnchor::new(ch, ci, Some(bi)));
                }
                continue;
            };
            attributed += 1;
            if !speakers.contains_key(label) && speakers.len() >= MAX_SPEAKERS {
                return incomplete(DialogueCoverage::LimitExceeded);
            }
            let anchor = SourceAnchor::new(ch, ci, Some(bi));
            let (entry, last_chapter) = speakers.entry(label).or_insert_with(|| {
                (
                    LiteralSpeakerTurns {
                        label: label.into(),
                        turns: 0,
                        chapter_count: 0,
                        first_anchors: Vec::new(),
                        last_anchor: anchor.clone(),
                    },
                    usize::MAX,
                )
            });
            entry.turns += 1;
            if *last_chapter != ci {
                entry.chapter_count += 1;
                *last_chapter = ci;
            }
            if entry.first_anchors.len() < MAX_ANCHORS {
                entry.first_anchors.push(anchor.clone());
            }
            entry.last_anchor = anchor;
        }
        report.dialogue_blocks += total;
        report.attributed += attributed;
        report.chapters.push(ChapterDialogueTurns {
            chapter: SourceAnchor::new(ch, ci, None),
            coverage: coverage(total, attributed),
            dialogue_blocks: total,
            attributed,
            first_unattributed: missing,
        });
    }
    report.coverage = coverage(report.dialogue_blocks, report.attributed);
    report.speakers = speakers.into_values().map(|(s, _)| s).collect();
    report
        .speakers
        .sort_by(|a, b| b.turns.cmp(&a.turns).then_with(|| a.label.cmp(&b.label)));
    report
}

pub(crate) fn render(report: &DialogueTurnReport, out: &mut String) {
    use DialogueCoverage::*;
    if report.coverage == NotEvaluated {
        return;
    }
    out.push_str("\n## 原文标明的对白轮次\n\n");
    let status = match report.coverage {
        NoDialogue => "未见结构化对白段。",
        UnattributedOnly => "有结构化对白，但未见可归属的显式发言人。",
        SomeAttributed => "有未归属段，人数与关系未推断。",
        AllAttributed => "所见结构化对白均有显式发言人，未合并同名身份。",
        LimitExceeded => "超过检查上限，未给出不完整的计数。",
        AmbiguousChapterIds => "章节标识不能唯一定位，未给出计数。",
        NotEvaluated => unreachable!(),
    };
    out.push_str(status);
    out.push('\n');
    if matches!(
        report.coverage,
        SomeAttributed | AllAttributed | UnattributedOnly
    ) {
        out.push_str(&format!(
            "- 对白段 {}，可归属 {}，未归属 {}。\n",
            report.dialogue_blocks,
            report.attributed,
            report.dialogue_blocks - report.attributed
        ));
    }
    for s in report.speakers.iter().take(12) {
        if let Some(a) = s.first_anchors.first() {
            out.push_str(&format!(
                "- {}：{} 轮，{} 章，首见第 {} 章第 {} 段。\n",
                crate::continuity::markdown_label(&s.label),
                s.turns,
                s.chapter_count,
                a.chapter_index + 1,
                a.block_index.unwrap_or_default() + 1
            ));
        }
    }
}
