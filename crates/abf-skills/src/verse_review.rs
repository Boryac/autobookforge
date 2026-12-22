//! Audit the actual native ingest treatment of an explicitly authored verse selection.
use abf_ingest::structure::{heading_of, reconstruct_with_heading_policy, HeadingPolicy};
use abf_proofread::{detect_protect_regions, firewall::contains_html};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::chapter_plan::ChapterPlanPolicy;
use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const VERSE_REVIEW_NAME: &str = "skill-poetry-detector";
pub const VERSE_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE: usize = 128 * 1024;
const MAX_LINES: usize = 12_000;
const MAX_CHOICE: usize = 1024;
const KEEP_BASELINE: &str = "keep-baseline";

pub struct AuthoredVersePlan<'a> {
    pub candidate_id: &'a str,
    pub policy: ChapterPlanPolicy,
    pub chapter_ordinal: usize,
    pub first_line: usize,
    /// Literal physical source lines with explicit nonempty stanza grouping.
    pub stanzas: &'a [&'a [&'a str]],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeVerseLineState {
    ExactNativeLine,
    MergedAcrossSourceLines,
    NativeTextNormalized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerseLineAudit {
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub native_block_byte_start: usize,
    pub native_block_byte_end: usize,
    pub state: NativeVerseLineState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerseStanzaAudit {
    pub ordinal: usize,
    pub preceding_blank_lines: usize,
    pub native_stanza_boundary_preserved: bool,
    pub lines: Vec<VerseLineAudit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerseIntegrityAudit {
    pub chapter_ordinal: usize,
    pub exact_native_lines: usize,
    pub merged_native_lines: usize,
    pub normalized_native_lines: usize,
    pub native_verse_structure_preserved: bool,
    pub stanzas: Vec<VerseStanzaAudit>,
}

pub struct VerseReview<'a> {
    source: &'a str,
    plan_id: String,
    audit: VerseIntegrityAudit,
}

impl VerseReview<'_> {
    pub fn audit(&self) -> &VerseIntegrityAudit {
        &self.audit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerseDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerseSelection {
    pub candidate_id: String,
    pub disposition: VerseDisposition,
    pub audit: Option<VerseIntegrityAudit>,
    pub source_edited: bool,
    pub repair_applied: bool,
    pub rendering_verified: bool,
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

fn valid_line(line: &str) -> bool {
    !line.trim().is_empty()
        && line.chars().count() <= 1024
        && !contains_html(line)
        && !line.starts_with("    ")
        && !line.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    plan: &AuthoredVersePlan<'_>,
) -> Result<VerseReview<'a>, SkillError> {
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
            "verse audit requires bounded UTF-8 LF/CRLF manuscript",
        ));
    }
    if !valid_id(plan.candidate_id)
        || plan.chapter_ordinal == 0
        || plan.first_line == 0
        || !(1..=8).contains(&plan.stanzas.len())
        || plan.stanzas.iter().any(|stanza| {
            !(1..=8).contains(&stanza.len()) || stanza.iter().any(|line| !valid_line(line))
        })
    {
        return Err(fail(
            "verse audit requires exact chapter, line and bounded author-declared stanzas",
        ));
    }
    let expected: Vec<_> = plan
        .stanzas
        .iter()
        .flat_map(|stanza| stanza.iter().copied())
        .collect();
    if expected.len() < 2 {
        return Err(fail("verse audit needs at least two authored lines"));
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom = source.len() - text.len();
    let mut lines = Vec::new();
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        if lines.len() == MAX_LINES {
            return Err(fail("verse audit exceeds its physical-line budget"));
        }
        lines.push((offset, raw.trim_end_matches(['\r', '\n'])));
        offset += raw.len();
    }
    let policy = match plan.policy {
        ChapterPlanPolicy::LegacyText => HeadingPolicy::Legacy,
        ChapterPlanPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
    };
    let (book, _) = reconstruct_with_heading_policy(text, Default::default(), policy)
        .map_err(|_| fail("native ingest rejected the declared verse heading policy"))?;
    let chapter = book
        .chapters
        .get(plan.chapter_ordinal - 1)
        .ok_or_else(|| fail("verse plan refers to an unknown native chapter"))?;
    let span = chapter
        .span
        .ok_or_else(|| fail("verse chapter has no native source span"))?;
    let (heading, body) = chapter
        .blocks
        .split_first()
        .ok_or_else(|| fail("verse chapter has no native body"))?;
    let heading_span = heading
        .span
        .ok_or_else(|| fail("verse chapter has no explicit heading location"))?;
    let heading_text = text
        .get(heading_span.start..heading_span.end)
        .ok_or_else(|| fail("verse chapter heading has no exact source slice"))?;
    let has_heading = match plan.policy {
        ChapterPlanPolicy::LegacyText => heading_of(heading_text).is_some(),
        ChapterPlanPolicy::MarkdownAtxHierarchy => heading_text.trim_start().starts_with('#'),
    };
    if !has_heading || body.is_empty() || heading_span.start != span.start {
        return Err(fail(
            "verse audit requires an explicit nonempty native chapter",
        ));
    }

    let chapter_lines: Vec<_> =
        lines
            .iter()
            .enumerate()
            .filter_map(|(index, &(start, line))| {
                let end = start + line.len();
                (start >= heading_span.end && end <= span.end && !line.trim().is_empty())
                    .then_some((index + 1, start, end, line))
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
        .ok_or_else(|| fail("author verse does not match exact native chapter source"))?;
    if matching.next().is_some() || matched[0].0 != plan.first_line {
        return Err(fail(
            "verse must uniquely match at its exact author-declared first line",
        ));
    }
    let first = matched[0].1;
    let last = matched[matched.len() - 1].2;
    if detect_protect_regions(text)
        .iter()
        .any(|range| range.start < last && first < range.end)
    {
        return Err(fail("verse crosses native code or table protection"));
    }

    let mut audit = VerseIntegrityAudit {
        chapter_ordinal: plan.chapter_ordinal,
        exact_native_lines: 0,
        merged_native_lines: 0,
        normalized_native_lines: 0,
        native_verse_structure_preserved: true,
        stanzas: Vec::new(),
    };
    let mut index = 0;
    let mut previous_block = None;
    for (stanza_index, stanza) in plan.stanzas.iter().enumerate() {
        let preceding_blank_lines = if index == 0 {
            0
        } else {
            matched[index].0 - matched[index - 1].0 - 1
        };
        if index > 0 && preceding_blank_lines == 0 {
            return Err(fail("declared stanza break has no source blank separator"));
        }
        let mut stanza_audit = VerseStanzaAudit {
            ordinal: stanza_index + 1,
            preceding_blank_lines,
            native_stanza_boundary_preserved: true,
            lines: Vec::new(),
        };
        for within in 0..stanza.len() {
            let (line, start, end, original) = matched[index];
            if within != 0 && line != matched[index - 1].0 + 1 {
                return Err(fail("source blank line interrupts an authored stanza"));
            }
            if original.trim_start().starts_with('#') || heading_of(original).is_some() {
                return Err(fail("a verse line overlaps heading-like source"));
            }
            let Some((block, native)) = body.iter().find_map(|block| {
                let native = block.span?;
                (native.start <= start && end <= native.end).then_some((block, native))
            }) else {
                return Err(fail("verse line is not covered by a native body block"));
            };
            if within == 0 && previous_block.is_some_and(|previous_end| native.start < previous_end)
            {
                stanza_audit.native_stanza_boundary_preserved = false;
            }
            let state = if native.start != start || native.end != end {
                audit.merged_native_lines += 1;
                NativeVerseLineState::MergedAcrossSourceLines
            } else if block.text != original {
                audit.normalized_native_lines += 1;
                NativeVerseLineState::NativeTextNormalized
            } else {
                audit.exact_native_lines += 1;
                NativeVerseLineState::ExactNativeLine
            };
            stanza_audit.lines.push(VerseLineAudit {
                line,
                byte_start: start + bom,
                byte_end: end + bom,
                native_block_byte_start: native.start + bom,
                native_block_byte_end: native.end + bom,
                state,
            });
            previous_block = Some(native.end);
            index += 1;
        }
        audit.native_verse_structure_preserved &= stanza_audit.native_stanza_boundary_preserved;
        audit.stanzas.push(stanza_audit);
    }
    audit.native_verse_structure_preserved &=
        audit.merged_native_lines == 0 && audit.normalized_native_lines == 0;
    Ok(VerseReview {
        source,
        plan_id: plan.candidate_id.into(),
        audit,
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &VerseReview<'_>,
    choice_json: &str,
) -> Result<VerseSelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes() {
        return Err(fail("verse audit source no longer matches exact bytes"));
    }
    if choice_json.len() > MAX_CHOICE {
        return Err(fail("verse audit choice exceeds the byte limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({"candidate_id": &choice.candidate_id})).map_err(SkillError::Firewall)?;
    let (disposition, audit) = match choice.candidate_id.as_str() {
        KEEP_BASELINE => (VerseDisposition::BaselineRetained, None),
        id if id == review.plan_id => (
            VerseDisposition::EditorReviewRequired,
            Some(review.audit.clone()),
        ),
        _ => return Err(fail("verse choice is not the exact verified author plan")),
    };
    Ok(VerseSelection {
        candidate_id: choice.candidate_id,
        disposition,
        audit,
        source_edited: false,
        repair_applied: false,
        rendering_verified: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const MANUSCRIPT: &str = concat!(
        "\u{feff}第一章 河岸\r\n这是前记。\r\n\r\n江天一色秋\r\n残月映远舟\r\n\r\n",
        "归舟贴岸。\r\n　白鸟照波。\r\n\r\n第二章 水门\r\n作者的原文。"
    );
    const STANZAS: &[&[&str]] = &[
        &["江天一色秋", "残月映远舟"],
        &["归舟贴岸。", "　白鸟照波。"],
    ];
    const BASELINE_FIXTURE: &str =
        include_str!("../../../skills/examples/skill-poetry-detector/fixtures/keep-baseline.json");

    fn plan() -> AuthoredVersePlan<'static> {
        AuthoredVersePlan {
            candidate_id: "review-verse",
            policy: ChapterPlanPolicy::LegacyText,
            chapter_ordinal: 1,
            first_line: 4,
            stanzas: STANZAS,
        }
    }

    #[test]
    fn actual_native_ingest_reports_folded_and_trimmed_verse_at_exact_raw_ranges() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine
                .find(VERSE_REVIEW_NAME)
                .unwrap()
                .manifest
                .output_schema,
            VERSE_REVIEW_SCHEMA
        );
        let review = engine.inspect_verse(MANUSCRIPT, &plan()).unwrap();
        let audit = review.audit();
        assert_eq!(
            (
                audit.exact_native_lines,
                audit.merged_native_lines,
                audit.normalized_native_lines
            ),
            (1, 2, 1)
        );
        assert!(!audit.native_verse_structure_preserved);
        assert_eq!(audit.stanzas[1].preceding_blank_lines, 1);
        assert!(audit.stanzas[1].native_stanza_boundary_preserved);
        let first = &audit.stanzas[0].lines;
        assert_eq!(
            first[0].state,
            NativeVerseLineState::MergedAcrossSourceLines
        );
        assert_eq!(
            first[1].state,
            NativeVerseLineState::MergedAcrossSourceLines
        );
        assert_eq!(
            first[0].native_block_byte_start,
            first[1].native_block_byte_start
        );
        assert_eq!(
            &MANUSCRIPT[first[0].native_block_byte_start..first[0].native_block_byte_end],
            "江天一色秋\r\n残月映远舟"
        );
        assert_eq!(
            audit.stanzas[1].lines[0].state,
            NativeVerseLineState::ExactNativeLine
        );
        assert_eq!(
            audit.stanzas[1].lines[1].state,
            NativeVerseLineState::NativeTextNormalized
        );
        for (verified, declared) in audit.stanzas.iter().zip(STANZAS.iter()) {
            for (location, literal) in verified.lines.iter().zip(declared.iter()) {
                assert_eq!(
                    &MANUSCRIPT[location.byte_start..location.byte_end],
                    *literal
                );
            }
        }
        assert_eq!(first[0].byte_start, MANUSCRIPT.find("江天一色秋").unwrap());
        let selected = engine
            .choose_verse(MANUSCRIPT, &review, r#"{"candidate_id":"review-verse"}"#)
            .unwrap();
        assert_eq!(selected.disposition, VerseDisposition::EditorReviewRequired);
        assert_eq!(selected.audit.as_ref(), Some(audit));
        assert!(
            !selected.source_edited
                && !selected.repair_applied
                && !selected.rendering_verified
                && !selected.publication_approved
        );
        assert!(!serde_json::to_string(&selected)
            .unwrap()
            .contains("江天一色秋"));
        let baseline = engine
            .choose_verse(MANUSCRIPT, &review, BASELINE_FIXTURE)
            .unwrap();
        assert_eq!(baseline.disposition, VerseDisposition::BaselineRetained);
        assert!(baseline.audit.is_none());
        assert!(engine.apply(VERSE_REVIEW_NAME, BASELINE_FIXTURE).is_err());
        assert!(engine
            .choose_verse(&MANUSCRIPT.replace("\r\n", "\n"), &review, BASELINE_FIXTURE)
            .is_err());
        assert!(engine
            .choose_verse(
                MANUSCRIPT,
                &review,
                r#"{"candidate_id":"review-verse","auto_repair":true}"#
            )
            .is_err());
    }

    #[test]
    fn punctuation_separated_author_verse_is_preserved_by_actual_native_ingest() {
        let engine = SkillEngine::with_builtins();
        let lines = ["潮退归岸。", "渔灯独亮。"];
        let stanzas = [lines.as_slice()];
        let source = "# 夜渡\n潮退归岸。\n渔灯独亮。\n# 余记\n附记原文。";
        let author = AuthoredVersePlan {
            candidate_id: "exact-lines",
            policy: ChapterPlanPolicy::MarkdownAtxHierarchy,
            chapter_ordinal: 1,
            first_line: 2,
            stanzas: &stanzas,
        };
        let review = engine.inspect_verse(source, &author).unwrap();
        assert!(review.audit().native_verse_structure_preserved);
        assert_eq!(review.audit().exact_native_lines, 2);
        let choice = engine
            .choose_verse(source, &review, r#"{"candidate_id":"exact-lines"}"#)
            .unwrap();
        assert!(!choice.rendering_verified);
    }

    #[test]
    fn ambiguous_fenced_missing_or_contradictory_stanzas_are_held_not_repaired() {
        let engine = SkillEngine::with_builtins();
        let prose = MANUSCRIPT.replace("\r\n\r\n归舟", "\r\n归舟");
        assert!(engine.inspect_verse(&prose, &plan()).is_err());
        let source = MANUSCRIPT.replace("江天一色秋\r\n残月映远舟", "江天一色秋\r\n\r\n残月映远舟");
        assert!(engine.inspect_verse(&source, &plan()).is_err());
        let repeated = MANUSCRIPT.replace(
            "第二章 水门",
            "江天一色秋\r\n残月映远舟\r\n\r\n归舟贴岸。\r\n　白鸟照波。\r\n第二章 水门",
        );
        assert!(engine.inspect_verse(&repeated, &plan()).is_err());
        let fenced = MANUSCRIPT
            .replace("这是前记。", "```txt")
            .replace("第二章 水门", "```\r\n第二章 水门");
        assert!(engine.inspect_verse(&fenced, &plan()).is_err());
        assert!(engine
            .inspect_verse(
                MANUSCRIPT,
                &AuthoredVersePlan {
                    first_line: 3,
                    ..plan()
                }
            )
            .is_err());
        assert!(engine
            .inspect_verse(
                MANUSCRIPT,
                &AuthoredVersePlan {
                    chapter_ordinal: 2,
                    ..plan()
                }
            )
            .is_err());
    }
}
