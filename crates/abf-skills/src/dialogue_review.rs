//! Author-selected speaker/message pairs with a native nonmutating protection audit.
use abf_ingest::structure::{heading_of, reconstruct_with_heading_policy, HeadingPolicy};
use abf_proofread::{
    detect_protect_regions, firewall::contains_html, proofread_text, PatchStatus, ProofLevel,
    ProofreadConfig, ProofreadReport,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::chapter_plan::ChapterPlanPolicy;
use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const DIALOGUE_REVIEW_NAME: &str = "skill-dialogue-classifier";
pub const DIALOGUE_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE: usize = 128 * 1024;
const MAX_LINES: usize = 12_000;
const MAX_PROTECTED: usize = 64;
const MAX_CHOICE: usize = 1024;
const KEEP_BASELINE: &str = "keep-baseline";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogueSide {
    Left,
    Right,
}

pub struct DialogueTurnAnchor<'a> {
    pub speaker: &'a str,
    pub message: &'a str,
    pub side: DialogueSide,
}

pub struct AuthoredDialoguePlan<'a> {
    pub candidate_id: &'a str,
    pub policy: ChapterPlanPolicy,
    pub chapter_ordinal: usize,
    pub first_speaker_line: usize,
    pub turns: &'a [DialogueTurnAnchor<'a>],
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct DialogueLine {
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct VerifiedDialogueTurn {
    pub speaker: DialogueLine,
    pub message: DialogueLine,
    pub side: DialogueSide,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize)]
pub struct DialoguePatchCounts {
    pub l1: usize,
    pub l2: usize,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct DialogueProtectionAudit {
    pub chapter_ordinal: usize,
    pub protected_byte_start: usize,
    pub protected_byte_end: usize,
    pub baseline_proposed_overlaps: DialoguePatchCounts,
    pub protected_proposed_overlaps: DialoguePatchCounts,
}

pub struct DialogueReview<'a> {
    source: &'a str,
    plan_id: String,
    turns: Vec<VerifiedDialogueTurn>,
    protection: DialogueProtectionAudit,
}

impl DialogueReview<'_> {
    pub fn turns(&self) -> &[VerifiedDialogueTurn] {
        &self.turns
    }
    pub fn protection(&self) -> &DialogueProtectionAudit {
        &self.protection
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogueDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct DialogueSelection {
    pub candidate_id: String,
    pub disposition: DialogueDisposition,
    pub turns: Vec<VerifiedDialogueTurn>,
    pub protection: Option<DialogueProtectionAudit>,
    pub source_edited: bool,
    pub patches_accepted: bool,
    pub formatting_applied: bool,
    pub publication_approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactChoice {
    candidate_id: String,
}

fn fail(message: &str) -> SkillError {
    SkillError::Schema(message.into())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id != KEEP_BASELINE
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn authored_literal(value: &str, max_chars: usize) -> bool {
    !value.is_empty()
        && value == value.trim()
        && value.chars().count() <= max_chars
        && !contains_html(value)
        && !value.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

fn overlaps(
    report: &ProofreadReport,
    start: usize,
    end: usize,
) -> Result<DialoguePatchCounts, SkillError> {
    let mut result = DialoguePatchCounts::default();
    for patch in &report.patches {
        if patch.status != PatchStatus::Proposed {
            return Err(fail(
                "dialogue audit unexpectedly encountered a non-proposed patch",
            ));
        }
        let counter = match patch.level {
            ProofLevel::L1 => &mut result.l1,
            ProofLevel::L2 => &mut result.l2,
            _ => return Err(fail("dialogue audit must not invoke model review levels")),
        };
        if patch.span.start < end && start < patch.span.end {
            *counter += 1;
        }
    }
    Ok(result)
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    plan: &AuthoredDialoguePlan<'_>,
    author: &ProofreadConfig,
) -> Result<DialogueReview<'a>, SkillError> {
    if source.is_empty()
        || source.len() > MAX_SOURCE
        || source.contains('\0')
        || source
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || source.ends_with('\r')
    {
        return Err(fail(
            "dialogue review requires bounded UTF-8 LF/CRLF manuscript",
        ));
    }
    if !valid_id(plan.candidate_id)
        || !(2..=8).contains(&plan.turns.len())
        || plan.chapter_ordinal == 0
        || plan.first_speaker_line == 0
        || plan
            .turns
            .iter()
            .any(|turn| !authored_literal(turn.speaker, 48) || !authored_literal(turn.message, 640))
    {
        return Err(fail("dialogue needs exact chapter/line and two to eight authored speaker, message and side turns"));
    }
    if author.protect_regions.len() > MAX_PROTECTED
        || author
            .protect_regions
            .iter()
            .any(|span| span.start >= span.end || source.get(span.start..span.end).is_none())
    {
        return Err(fail(
            "dialogue review contains invalid author-protected byte ranges",
        ));
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom = source.len() - text.len();
    let mut lines = Vec::new();
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        if lines.len() == MAX_LINES {
            return Err(fail("dialogue physical-line budget exceeded"));
        }
        let literal = raw.trim_end_matches(['\r', '\n']);
        lines.push((offset, literal));
        offset += raw.len();
    }
    let policy = match plan.policy {
        ChapterPlanPolicy::LegacyText => HeadingPolicy::Legacy,
        ChapterPlanPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
    };
    let (book, _) = reconstruct_with_heading_policy(text, Default::default(), policy)
        .map_err(|_| fail("native ingest did not accept the declared dialogue heading policy"))?;
    let chapter = book
        .chapters
        .get(plan.chapter_ordinal - 1)
        .ok_or_else(|| fail("dialogue refers to an unknown native chapter"))?;
    let chapter_span = chapter
        .span
        .ok_or_else(|| fail("dialogue chapter has no native source span"))?;
    let (heading, body) = chapter
        .blocks
        .split_first()
        .ok_or_else(|| fail("dialogue chapter has no native body"))?;
    let heading_span = heading
        .span
        .ok_or_else(|| fail("dialogue chapter has no explicit heading location"))?;
    let heading_text = text
        .get(heading_span.start..heading_span.end)
        .ok_or_else(|| fail("dialogue heading span is not an exact source slice"))?;
    let has_explicit_heading = match plan.policy {
        ChapterPlanPolicy::LegacyText => heading_of(heading_text).is_some(),
        ChapterPlanPolicy::MarkdownAtxHierarchy => heading_text.trim_start().starts_with("#"),
    };
    if !has_explicit_heading || body.is_empty() || heading_span.start != chapter_span.start {
        return Err(fail("dialogue needs an explicit, nonempty native chapter"));
    }

    let expected: Vec<_> = plan
        .turns
        .iter()
        .flat_map(|turn| [turn.speaker, turn.message])
        .collect();
    let chapter_lines: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, &(start, literal))| {
            let end = start + literal.len();
            (start >= heading_span.end && end <= chapter_span.end && !literal.trim().is_empty())
                .then_some((index + 1, start, end, literal))
        })
        .collect();
    let mut matching = chapter_lines.windows(expected.len()).filter(|selection| {
        selection
            .iter()
            .map(|row| row.3)
            .eq(expected.iter().copied())
    });
    let matched = matching
        .next()
        .ok_or_else(|| fail("dialogue literal run did not match the native chapter"))?;
    if matching.next().is_some() || matched[0].0 != plan.first_speaker_line {
        return Err(fail(
            "dialogue literal run is not unique at the exact declared speaker line",
        ));
    }
    for &(_, start, end, literal) in matched {
        if literal.trim_start().starts_with('#')
            || heading_of(literal).is_some()
            || !body.iter().any(|block| {
                block
                    .span
                    .is_some_and(|span| span.start <= start && end <= span.end)
            })
        {
            return Err(fail("dialogue turn is not fully within native body spans"));
        }
    }
    let start = matched[0].1;
    let end = matched[matched.len() - 1].2;
    let existing: Vec<_> = author
        .protect_regions
        .iter()
        .copied()
        .filter_map(|mut range| {
            if range.end <= bom {
                return None;
            }
            range.start = range.start.saturating_sub(bom);
            range.end -= bom;
            Some(range)
        })
        .collect();
    if detect_protect_regions(text)
        .iter()
        .chain(existing.iter())
        .any(|range| range.start < end && start < range.end)
    {
        return Err(fail(
            "dialogue overlaps literal, table or author-protected source",
        ));
    }
    let mut config = ProofreadConfig {
        levels: vec![ProofLevel::L1, ProofLevel::L2],
        protect_regions: existing,
        enable_l4: false,
        ..Default::default()
    };
    let before = overlaps(&proofread_text(text, &config), start, end)?;
    // Narrow an existing validated native span to the author's exact dialogue.
    let mut exact = chapter_span;
    exact.start = start;
    exact.end = end;
    config.protect_regions.push(exact);
    let after = overlaps(&proofread_text(text, &config), start, end)?;
    if after != DialoguePatchCounts::default() {
        return Err(fail(
            "native proofreading still proposes changes inside protected dialogue",
        ));
    }

    let location = |row: (usize, usize, usize, &str)| DialogueLine {
        line: row.0,
        byte_start: row.1 + bom,
        byte_end: row.2 + bom,
    };
    let turns = matched
        .chunks_exact(2)
        .zip(plan.turns.iter())
        .map(|(rows, turn)| VerifiedDialogueTurn {
            speaker: location(rows[0]),
            message: location(rows[1]),
            side: turn.side,
        })
        .collect();
    Ok(DialogueReview {
        source,
        plan_id: plan.candidate_id.into(),
        turns,
        protection: DialogueProtectionAudit {
            chapter_ordinal: plan.chapter_ordinal,
            protected_byte_start: start + bom,
            protected_byte_end: end + bom,
            baseline_proposed_overlaps: before,
            protected_proposed_overlaps: after,
        },
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &DialogueReview<'_>,
    choice_json: &str,
) -> Result<DialogueSelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes() {
        return Err(fail("dialogue source no longer matches exact bytes"));
    }
    if choice_json.len() > MAX_CHOICE {
        return Err(fail("dialogue choice exceeds the byte limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({"candidate_id": &choice.candidate_id})).map_err(SkillError::Firewall)?;
    let (disposition, turns, protection) = match choice.candidate_id.as_str() {
        KEEP_BASELINE => (DialogueDisposition::BaselineRetained, Vec::new(), None),
        id if id == review.plan_id => (
            DialogueDisposition::EditorReviewRequired,
            review.turns.clone(),
            Some(review.protection.clone()),
        ),
        _ => {
            return Err(fail(
                "dialogue choice is not the exact verified author plan",
            ))
        }
    };
    Ok(DialogueSelection {
        candidate_id: choice.candidate_id,
        disposition,
        turns,
        protection,
        source_edited: false,
        patches_accepted: false,
        formatting_applied: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const SOURCE: &str = concat!(
        "\u{feff}第一章 旧车站\r\n前记：这是普通叙述。\r\n",
        "小周\r\nCafe\u{0301}说完。\r\n\r\n小林\r\n确实如此。。\r\n",
        "第二章 新车站\r\n说话人没有被推断。"
    );
    const BASELINE_FIXTURE: &str = include_str!(
        "../../../skills/examples/skill-dialogue-classifier/fixtures/keep-baseline.json"
    );
    const TURNS: [DialogueTurnAnchor<'static>; 2] = [
        DialogueTurnAnchor {
            speaker: "小周",
            message: "Cafe\u{0301}说完。",
            side: DialogueSide::Right,
        },
        DialogueTurnAnchor {
            speaker: "小林",
            message: "确实如此。。",
            side: DialogueSide::Left,
        },
    ];

    fn plan() -> AuthoredDialoguePlan<'static> {
        AuthoredDialoguePlan {
            candidate_id: "review-dialogue",
            policy: ChapterPlanPolicy::LegacyText,
            chapter_ordinal: 1,
            first_speaker_line: 3,
            turns: &TURNS,
        }
    }

    #[test]
    fn exact_authored_pairs_preserve_sides_and_materially_guard_real_l1_l2_patches() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine
                .find(DIALOGUE_REVIEW_NAME)
                .unwrap()
                .manifest
                .output_schema,
            DIALOGUE_REVIEW_SCHEMA
        );
        let review = engine
            .inspect_dialogue(SOURCE, &plan(), &ProofreadConfig::default())
            .unwrap();
        let turns = review.turns();
        assert_eq!(turns.len(), 2);
        for (location, author) in turns.iter().zip(TURNS.iter()) {
            assert_eq!(
                &SOURCE[location.speaker.byte_start..location.speaker.byte_end],
                author.speaker
            );
            assert_eq!(
                &SOURCE[location.message.byte_start..location.message.byte_end],
                author.message
            );
            assert_eq!(location.side, author.side);
        }
        assert_eq!((turns[0].speaker.line, turns[1].message.line), (3, 7));
        let protection = review.protection();
        assert_eq!(
            protection.baseline_proposed_overlaps,
            DialoguePatchCounts { l1: 1, l2: 1 }
        );
        assert_eq!(
            protection.protected_proposed_overlaps,
            DialoguePatchCounts::default()
        );
        assert_eq!(
            &SOURCE[protection.protected_byte_start..protection.protected_byte_end],
            "小周\r\nCafe\u{0301}说完。\r\n\r\n小林\r\n确实如此。。"
        );
        let choice = engine
            .choose_dialogue(SOURCE, &review, r#"{"candidate_id":"review-dialogue"}"#)
            .unwrap();
        assert_eq!(
            choice.disposition,
            DialogueDisposition::EditorReviewRequired
        );
        assert_eq!(choice.turns, turns);
        assert_eq!(choice.protection.as_ref(), Some(protection));
        assert!(
            !choice.source_edited
                && !choice.patches_accepted
                && !choice.formatting_applied
                && !choice.publication_approved
        );
        let receipt = serde_json::to_string(&choice).unwrap();
        assert!(
            !receipt.contains("小周") && !receipt.contains("Cafe") && !receipt.contains("replace")
        );
        let keep = engine
            .choose_dialogue(SOURCE, &review, BASELINE_FIXTURE)
            .unwrap();
        assert_eq!(keep.disposition, DialogueDisposition::BaselineRetained);
        assert!(keep.turns.is_empty() && keep.protection.is_none());
        assert!(engine
            .apply(DIALOGUE_REVIEW_NAME, BASELINE_FIXTURE)
            .is_err());
        assert!(engine
            .choose_dialogue(&SOURCE.replace("\r\n", "\n"), &review, BASELINE_FIXTURE)
            .is_err());
        for bad in [
            r#"{"candidate_id":"fake"}"#,
            r#"{"candidate_id":"review-dialogue","side":"new"}"#,
            r#"{"candidate_id":"review-dialogue","candidate_id":"review-dialogue"}"#,
        ] {
            assert!(engine.choose_dialogue(SOURCE, &review, bad).is_err());
        }
    }

    #[test]
    fn ambiguous_misaligned_inferred_or_native_protected_turns_hold() {
        let engine = SkillEngine::with_builtins();
        let cfg = ProofreadConfig::default();
        let expected = plan();
        assert!(engine
            .inspect_dialogue(
                SOURCE,
                &AuthoredDialoguePlan {
                    first_speaker_line: 4,
                    ..expected
                },
                &cfg
            )
            .is_err());
        let changed = SOURCE.replace("小林", "她说");
        assert!(engine.inspect_dialogue(&changed, &plan(), &cfg).is_err());
        let duplicate = "第一章 旧车站\n前记。\n小周\nCafe\u{0301}说完。\n小林\n确实如此。。\n小周\nCafe\u{0301}说完。\n小林\n确实如此。。";
        assert!(engine.inspect_dialogue(duplicate, &plan(), &cfg).is_err());
        let fence = "第一章 旧车站\n```\n小周\nCafe\u{0301}说完。\n小林\n确实如此。。\n```\n";
        assert!(engine.inspect_dialogue(fence, &plan(), &cfg).is_err());
        let cross_chapter =
            "第一章 旧车站\n前言。\n小周\nCafe\u{0301}说完。\n第二章 新车站\n小林\n确实如此。。";
        assert!(engine
            .inspect_dialogue(cross_chapter, &plan(), &cfg)
            .is_err());
    }

    #[test]
    fn author_protected_rows_cannot_be_reclassified_or_enable_a_model() {
        let engine = SkillEngine::with_builtins();
        let report = proofread_text(SOURCE, &ProofreadConfig::default());
        let span = report
            .patches
            .iter()
            .find(|patch| {
                patch.span.start > SOURCE.find("小周").unwrap()
                    && patch.span.end < SOURCE.find("小林").unwrap()
            })
            .unwrap()
            .span;
        let cfg = ProofreadConfig {
            levels: vec![ProofLevel::L4],
            enable_l4: true,
            protect_regions: vec![span],
            ..Default::default()
        };
        assert!(engine.inspect_dialogue(SOURCE, &plan(), &cfg).is_err());
        let other = ProofreadConfig {
            levels: vec![ProofLevel::L4],
            enable_l4: true,
            ..Default::default()
        };
        let review = engine.inspect_dialogue(SOURCE, &plan(), &other).unwrap();
        assert_eq!(
            review.protection().baseline_proposed_overlaps,
            DialoguePatchCounts { l1: 1, l2: 1 }
        );
        assert_eq!(
            review.protection().protected_proposed_overlaps,
            DialoguePatchCounts::default()
        );
    }
}
