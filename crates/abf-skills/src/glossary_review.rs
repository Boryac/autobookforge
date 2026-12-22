//! Exact author glossary references plus bounded native L2 terminology advice.
use abf_ingest::structure::{reconstruct_with_heading_policy, HeadingPolicy};
use abf_proofread::{
    detect_protect_regions,
    firewall::{contains_html, levenshtein},
    proofread_text, PatchKind, PatchStatus, ProofLevel, ProofreadConfig,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};

use crate::chapter_plan::ChapterPlanPolicy;
use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const GLOSSARY_REVIEW_NAME: &str = "skill-glossary-extractor";
pub const GLOSSARY_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE_BYTES: usize = 128 * 1024;
const MAX_PHYSICAL_LINES: usize = 12_000;
const MAX_ENTRIES: usize = 6;
const MAX_REFERENCES: usize = 3;
const MAX_ADVICE: usize = 64;
const MAX_PROTECTED: usize = 64;
const MAX_CHOICE_BYTES: usize = 1024;
const KEEP_BASELINE: &str = "keep-baseline";

/// One-based native chapter and original physical source line.
pub struct GlossaryAnchor<'a> {
    pub chapter_ordinal: usize,
    pub line: usize,
    pub exact_paragraph: &'a str,
}

/// Canonical term and definition come only from the author.
pub struct GlossaryEntryPlan<'a> {
    pub term: &'a str,
    pub definition: &'a str,
    pub references: &'a [GlossaryAnchor<'a>],
}

pub struct AuthoredGlossaryPlan<'a> {
    pub candidate_id: &'a str,
    pub policy: ChapterPlanPolicy,
    pub entries: &'a [GlossaryEntryPlan<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GlossaryLocation {
    pub entry_ordinal: usize,
    pub chapter_ordinal: usize,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

pub struct GlossaryReview<'a> {
    source: &'a str,
    plan_id: String,
    references: Vec<GlossaryLocation>,
    terminology_advice: Vec<GlossaryLocation>,
    advice_truncated: bool,
}

impl GlossaryReview<'_> {
    pub fn references(&self) -> &[GlossaryLocation] {
        &self.references
    }
    pub fn terminology_advice(&self) -> &[GlossaryLocation] {
        &self.terminology_advice
    }
    pub fn advice_truncated(&self) -> bool {
        self.advice_truncated
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GlossaryDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GlossarySelection {
    pub candidate_id: String,
    pub disposition: GlossaryDisposition,
    pub verified_references: Vec<GlossaryLocation>,
    pub terminology_advice: Vec<GlossaryLocation>,
    pub advice_truncated: bool,
    pub source_edited: bool,
    pub glossary_published: bool,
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

fn plain_line(value: &str, bytes: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= bytes
        && !contains_html(value)
        && !value.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

fn exact_occurrence(line: &str, term: &str) -> Option<usize> {
    let first = line.find(term)?;
    let width = term.chars().next()?.len_utf8();
    (!line[first + width..].contains(term)).then_some(first)
}

fn unique_native_term(original: &str, canonical: &str, terms: &HashMap<&str, usize>) -> bool {
    if terms.contains_key(original) || !plain_line(original, 80) {
        return false;
    }
    let first = original.chars().next();
    let count = original.chars().count();
    terms
        .keys()
        .filter(|term| {
            term.chars().next() == first
                && term.chars().count() == count
                && levenshtein(original, term) == 1
        })
        .count()
        == 1
        && levenshtein(original, canonical) == 1
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    plan: &AuthoredGlossaryPlan<'_>,
    protected_config: &ProofreadConfig,
) -> Result<GlossaryReview<'a>, SkillError> {
    if source.is_empty()
        || source.len() > MAX_SOURCE_BYTES
        || source.contains('\0')
        || source
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || source.ends_with('\r')
    {
        return Err(fail(
            "glossary review requires bounded UTF-8 LF/CRLF manuscript",
        ));
    }
    if !valid_id(plan.candidate_id) || !(1..=MAX_ENTRIES).contains(&plan.entries.len()) {
        return Err(fail(
            "glossary needs one plan ID and one to six explicitly authored terms",
        ));
    }
    if protected_config.protect_regions.len() > MAX_PROTECTED
        || protected_config
            .protect_regions
            .iter()
            .any(|span| span.start >= span.end || source.get(span.start..span.end).is_none())
    {
        return Err(fail("glossary contains invalid author-protected ranges"));
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom = source.len() - text.len();
    // Ingest and L2 both work in decoded coordinates. Shift their positions
    // back to the original bytes, preserving first-line fence recognition.
    let protected = {
        let mut ranges = detect_protect_regions(text);
        for range in &mut ranges {
            range.start += bom;
            range.end += bom;
        }
        ranges.extend_from_slice(&protected_config.protect_regions);
        ranges
    };
    let mut lines = Vec::new();
    let mut offset = bom;
    for raw in text.split_inclusive('\n') {
        if lines.len() == MAX_PHYSICAL_LINES {
            return Err(fail("glossary review physical-line limit exceeded"));
        }
        lines.push((offset, raw.trim_end_matches(['\r', '\n'])));
        offset += raw.len();
    }
    let policy = match plan.policy {
        ChapterPlanPolicy::LegacyText => HeadingPolicy::Legacy,
        ChapterPlanPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
    };
    let (book, _) = reconstruct_with_heading_policy(text, Default::default(), policy)
        .map_err(|_| fail("native ingest rejected the declared glossary heading policy"))?;
    let mut bodies = Vec::new();
    for (index, chapter) in book.chapters.iter().enumerate() {
        for block in &chapter.blocks {
            let Some(span) = block.span else { continue };
            let Some(original) = text.get(span.start..span.end) else {
                continue;
            };
            // Marker lookalikes can be literal text, but they are not safe
            // glossary anchors; a real heading also lacks its original prefix.
            if original.trim_start().starts_with('#')
                || (chapter
                    .span
                    .is_some_and(|chapter_span| chapter_span.start == span.start)
                    && original.trim() == chapter.title)
            {
                continue;
            }
            bodies.push((
                span.start + bom,
                span.end + bom,
                index + 1,
                block.text.as_str(),
            ));
        }
    }
    let mut canonical_terms = HashMap::new();
    let mut positions = HashSet::new();
    let mut references = Vec::new();
    for (index, entry) in plan.entries.iter().enumerate() {
        let entry_ordinal = index + 1;
        if !plain_line(entry.term, 80)
            || entry.term.trim() != entry.term
            || !(2..=16).contains(&entry.term.chars().count())
            || !plain_line(entry.definition, 800)
            || entry.definition.trim() != entry.definition
            || !(1..=MAX_REFERENCES).contains(&entry.references.len())
            || canonical_terms.insert(entry.term, entry_ordinal).is_some()
        {
            return Err(fail(
                "glossary needs distinct bounded author terms, definitions and exact references",
            ));
        }
        for reference in entry.references {
            let Some((start, line)) = reference
                .line
                .checked_sub(1)
                .and_then(|i| lines.get(i))
                .copied()
            else {
                return Err(fail("glossary reference line does not exist"));
            };
            let stop = start + line.len();
            if !positions.insert(reference.line)
                || reference.exact_paragraph != line
                || line.len() > 1800
                || protected
                    .iter()
                    .any(|range| range.start < stop && start < range.end)
                || !bodies.iter().any(|&(a, b, chapter, rendered)| {
                    a == start
                        && b == stop
                        && chapter == reference.chapter_ordinal
                        && rendered == line.trim()
                })
            {
                return Err(fail(
                    "glossary reference is not an exact unprotected native body paragraph",
                ));
            }
            let at = exact_occurrence(line, entry.term).ok_or_else(|| {
                fail("glossary term does not occur exactly once in its author reference")
            })?;
            references.push(GlossaryLocation {
                entry_ordinal,
                chapter_ordinal: reference.chapter_ordinal,
                line: reference.line,
                byte_start: start + at,
                byte_end: start + at + entry.term.len(),
            });
        }
    }

    // Actual native L2 diagnostics are independent of the verified reference table.
    // No unrelated dictionary patches or model routes are admitted.
    let config = ProofreadConfig {
        levels: vec![ProofLevel::L2],
        terms: plan
            .entries
            .iter()
            .map(|entry| entry.term.to_string())
            .collect(),
        protect_regions: protected_config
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
            .collect(),
        enable_l4: false,
        ..Default::default()
    };
    let reviewed = proofread_text(text, &config);
    let mut terminology_advice = Vec::new();
    let mut advice_truncated = false;
    for patch in reviewed.patches {
        if patch.level != ProofLevel::L2
            || patch.kind != PatchKind::Review
            || patch.status != PatchStatus::Proposed
            || patch.reason != "专有名词一致性（疑似笔误）"
        {
            continue;
        }
        let Some(term) = patch.replacement.as_deref() else {
            continue;
        };
        let Some(&entry_ordinal) = canonical_terms.get(term) else {
            continue;
        };
        let (start, end) = (patch.span.start + bom, patch.span.end + bom);
        let block_index = bodies.partition_point(|&(a, _, _, _)| a <= start);
        let line_index = lines.partition_point(|&(a, _)| a <= start);
        if block_index == 0
            || line_index == 0
            || source.get(start..end) != Some(patch.original.as_str())
            || !unique_native_term(&patch.original, term, &canonical_terms)
        {
            continue;
        }
        let (_, body_end, chapter_ordinal, _) = bodies[block_index - 1];
        let (line_start, line) = lines[line_index - 1];
        if end > body_end || end > line_start + line.len() {
            continue;
        }
        if terminology_advice.len() == MAX_ADVICE {
            advice_truncated = true;
            break;
        }
        terminology_advice.push(GlossaryLocation {
            entry_ordinal,
            chapter_ordinal,
            line: line_index,
            byte_start: start,
            byte_end: end,
        });
    }

    Ok(GlossaryReview {
        source,
        plan_id: plan.candidate_id.into(),
        references,
        terminology_advice,
        advice_truncated,
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &GlossaryReview<'_>,
    choice_json: &str,
) -> Result<GlossarySelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes() {
        return Err(fail("glossary source no longer matches exact bytes"));
    }
    if choice_json.len() > MAX_CHOICE_BYTES {
        return Err(fail("glossary choice exceeds the byte limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({"candidate_id": &choice.candidate_id})).map_err(SkillError::Firewall)?;
    let (disposition, verified_references, terminology_advice, advice_truncated) =
        match choice.candidate_id.as_str() {
            KEEP_BASELINE => (
                GlossaryDisposition::BaselineRetained,
                Vec::new(),
                Vec::new(),
                false,
            ),
            id if id == review.plan_id => (
                GlossaryDisposition::EditorReviewRequired,
                review.references.clone(),
                review.terminology_advice.clone(),
                review.advice_truncated,
            ),
            _ => {
                return Err(fail(
                    "glossary choice is not the exact verified author plan",
                ))
            }
        };
    Ok(GlossarySelection {
        candidate_id: choice.candidate_id,
        disposition,
        verified_references,
        terminology_advice,
        advice_truncated,
        source_edited: false,
        glossary_published: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const SOURCE: &str = concat!(
        "\u{feff}第一章 河岸\r\n出来便到了河西塔。\r\n\r\n稿中另作河西台。\r\n\r\n",
        "到了白石巷。\r\n\r\n又到了白石港。\r\n\r\n青石桥上看水。\r\n\r\n青石庙外看水。\r\n\r\n",
        "青石亭有长椅。\r\n\r\n```text\r\n河西台不是正文。\r\n```\r\n第二章 水门\r\n原文保留。"
    );
    const BASELINE_FIXTURE: &str = include_str!(
        "../../../skills/examples/skill-glossary-extractor/fixtures/keep-baseline.json"
    );

    fn plan<'a>(entries: &'a [GlossaryEntryPlan<'a>]) -> AuthoredGlossaryPlan<'a> {
        AuthoredGlossaryPlan {
            candidate_id: "review-glossary",
            policy: ChapterPlanPolicy::LegacyText,
            entries,
        }
    }

    #[test]
    fn native_glossary_references_are_exact_and_l2_advice_is_separate_and_unambiguous() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine
                .find(GLOSSARY_REVIEW_NAME)
                .unwrap()
                .manifest
                .output_schema,
            GLOSSARY_REVIEW_SCHEMA
        );
        let refs = [
            [GlossaryAnchor {
                chapter_ordinal: 1,
                line: 2,
                exact_paragraph: "出来便到了河西塔。",
            }],
            [GlossaryAnchor {
                chapter_ordinal: 1,
                line: 6,
                exact_paragraph: "到了白石巷。",
            }],
            [GlossaryAnchor {
                chapter_ordinal: 1,
                line: 8,
                exact_paragraph: "又到了白石港。",
            }],
            [GlossaryAnchor {
                chapter_ordinal: 1,
                line: 10,
                exact_paragraph: "青石桥上看水。",
            }],
            [GlossaryAnchor {
                chapter_ordinal: 1,
                line: 12,
                exact_paragraph: "青石庙外看水。",
            }],
        ];
        let entries = [
            GlossaryEntryPlan {
                term: "河西塔",
                definition: "作者定义：西岸的古塔。",
                references: &refs[0],
            },
            GlossaryEntryPlan {
                term: "白石巷",
                definition: "一处居住巷道。",
                references: &refs[1],
            },
            GlossaryEntryPlan {
                term: "白石港",
                definition: "一处渡口。",
                references: &refs[2],
            },
            GlossaryEntryPlan {
                term: "青石桥",
                definition: "青石搭成的桥。",
                references: &refs[3],
            },
            GlossaryEntryPlan {
                term: "青石庙",
                definition: "岸边寺庙。",
                references: &refs[4],
            },
        ];
        let review = engine
            .inspect_glossary(SOURCE, &plan(&entries), &ProofreadConfig::default())
            .unwrap();
        assert_eq!(review.references().len(), 5);
        for (reference, entry) in review.references().iter().zip(entries.iter()) {
            assert_eq!(
                &SOURCE[reference.byte_start..reference.byte_end],
                entry.term
            );
        }
        let [advice] = review.terminology_advice() else {
            panic!("only one unambiguous native warning should reach review")
        };
        assert_eq!(&SOURCE[advice.byte_start..advice.byte_end], "河西台");
        assert_eq!(
            (advice.entry_ordinal, advice.chapter_ordinal, advice.line),
            (1, 1, 4)
        );
        assert!(!review.advice_truncated());
        let selected = engine
            .choose_glossary(SOURCE, &review, r#"{"candidate_id":"review-glossary"}"#)
            .unwrap();
        assert_eq!(
            selected.disposition,
            GlossaryDisposition::EditorReviewRequired
        );
        assert_eq!(selected.terminology_advice, review.terminology_advice());
        assert_eq!(selected.verified_references, review.references());
        assert!(
            !selected.source_edited
                && !selected.glossary_published
                && !selected.publication_approved
        );
        let receipt = serde_json::to_string(&selected).unwrap();
        assert!(
            !receipt.contains("河西塔")
                && !receipt.contains("河西台")
                && !receipt.contains("作者定义")
        );
        let kept = engine
            .choose_glossary(SOURCE, &review, BASELINE_FIXTURE)
            .unwrap();
        assert_eq!(kept.disposition, GlossaryDisposition::BaselineRetained);
        assert!(kept.verified_references.is_empty() && kept.terminology_advice.is_empty());
        assert!(engine
            .apply(GLOSSARY_REVIEW_NAME, BASELINE_FIXTURE)
            .is_err());
        assert!(engine
            .choose_glossary(&SOURCE.replace("\r\n", "\n"), &review, BASELINE_FIXTURE)
            .is_err());
        for bad in [
            r#"{"candidate_id":"new"}"#,
            r#"{"candidate_id":"review-glossary","definition":"猜词"}"#,
            r#"{"candidate_id":"review-glossary","candidate_id":"review-glossary"}"#,
        ] {
            assert!(engine.choose_glossary(SOURCE, &review, bad).is_err());
        }
    }

    #[test]
    fn source_binding_holds_headings_wrapped_code_duplicate_terms_and_missing_definition() {
        let engine = SkillEngine::with_builtins();
        let validate =
            |source: &str, term: &str, definition: &str, reference: GlossaryAnchor<'_>| {
                engine
                    .inspect_glossary(
                        source,
                        &plan(&[GlossaryEntryPlan {
                            term,
                            definition,
                            references: &[reference],
                        }]),
                        &ProofreadConfig::default(),
                    )
                    .is_ok()
            };
        assert!(!validate(
            SOURCE,
            "河岸",
            "作者定名。",
            GlossaryAnchor {
                chapter_ordinal: 1,
                line: 1,
                exact_paragraph: "第一章 河岸",
            }
        ));
        assert!(!validate(
            SOURCE,
            "河西台",
            "作者定名。",
            GlossaryAnchor {
                chapter_ordinal: 1,
                line: 17,
                exact_paragraph: "河西台不是正文。",
            }
        ));
        assert!(!validate(
            SOURCE,
            "河西塔",
            "",
            GlossaryAnchor {
                chapter_ordinal: 1,
                line: 2,
                exact_paragraph: "出来便到了河西塔。",
            }
        ));
        assert!(!validate(
            SOURCE,
            "河西塔",
            "作者定名。",
            GlossaryAnchor {
                chapter_ordinal: 2,
                line: 2,
                exact_paragraph: "出来便到了河西塔。",
            }
        ));
        assert!(!validate(
            "第一章 河岸\n河西塔在此\n正文硬折行。",
            "河西塔",
            "作者定名。",
            GlossaryAnchor {
                chapter_ordinal: 1,
                line: 2,
                exact_paragraph: "河西塔在此",
            }
        ));
        assert!(!validate(
            "第一章 河岸\n白白白。",
            "白白",
            "作者定名。",
            GlossaryAnchor {
                chapter_ordinal: 1,
                line: 2,
                exact_paragraph: "白白白。",
            }
        ));
    }

    #[test]
    fn author_protection_blocks_exact_references_and_native_advice_without_enabling_model_routes() {
        let engine = SkillEngine::with_builtins();
        let proofs = proofread_text(
            SOURCE,
            &ProofreadConfig {
                levels: vec![ProofLevel::L2],
                terms: vec!["河西塔".into()],
                ..Default::default()
            },
        );
        let span = proofs
            .patches
            .iter()
            .find(|patch| patch.original == "河西台")
            .unwrap()
            .span;
        let cfg = ProofreadConfig {
            protect_regions: vec![span],
            levels: vec![ProofLevel::L4],
            enable_l4: true,
            ..Default::default()
        };
        let good_refs = [GlossaryAnchor {
            chapter_ordinal: 1,
            line: 2,
            exact_paragraph: "出来便到了河西塔。",
        }];
        let good = [GlossaryEntryPlan {
            term: "河西塔",
            definition: "作者确认。",
            references: &good_refs,
        }];
        assert!(engine
            .inspect_glossary(SOURCE, &plan(&good), &cfg)
            .unwrap()
            .terminology_advice()
            .is_empty());
        let protected_refs = [GlossaryAnchor {
            chapter_ordinal: 1,
            line: 4,
            exact_paragraph: "稿中另作河西台。",
        }];
        let prohibited = [GlossaryEntryPlan {
            term: "河西台",
            definition: "作者确认。",
            references: &protected_refs,
        }];
        assert!(engine
            .inspect_glossary(SOURCE, &plan(&prohibited), &cfg)
            .is_err());
    }
    #[test]
    fn initial_bom_prefixed_fence_does_not_leak_native_terminology_advice() {
        let engine = SkillEngine::with_builtins();
        let source = concat!(
            "\u{feff}```text\r\n示例写作河西台。\r\n```\r\n",
            "第一章 河岸\r\n来到河西塔。\r\n\r\n日记写成河西台。"
        );
        let refs = [GlossaryAnchor {
            chapter_ordinal: 2,
            line: 5,
            exact_paragraph: "来到河西塔。",
        }];
        let entries = [GlossaryEntryPlan {
            term: "河西塔",
            definition: "作者登记。",
            references: &refs,
        }];
        let review = engine
            .inspect_glossary(source, &plan(&entries), &ProofreadConfig::default())
            .unwrap();
        let [advice] = review.terminology_advice() else {
            panic!("only prose warning should remain after BOM and literal handling")
        };
        assert_eq!(advice.line, 7);
        assert_eq!(&source[advice.byte_start..advice.byte_end], "河西台");
    }
}
