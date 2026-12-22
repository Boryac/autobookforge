//! Source-bound native editorial review for the example anti-piracy skill.
use abf_proofread::{proofread_text, PatchKind, PatchStatus, ProofLevel, ProofreadConfig};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const AD_REVIEW_NAME: &str = "skill-anti-piracy-cleaner";
pub const AD_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const KEEP_BASELINE: &str = "keep-baseline";
const MAX_SOURCE_BYTES: usize = 128 * 1024;
const MAX_SOURCE_LINES: usize = 12_000;
const MAX_CANDIDATES: usize = 100;
const MAX_PROTECTED_RANGES: usize = 64;
const MAX_CHOICE_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdReviewReason {
    CopiedNavigation,
    ExplicitPromotion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdReviewCandidate {
    pub candidate_id: String,
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub reason: AdReviewReason,
}

/// A bounded set tied to immutable exact UTF-8 source bytes in this process.
/// The source is private, nonserializable and never sent to a model.
pub struct AdReview<'a> {
    source: &'a str,
    candidates: Vec<AdReviewCandidate>,
    truncated: bool,
}

impl AdReview<'_> {
    pub fn candidates(&self) -> &[AdReviewCandidate] {
        &self.candidates
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdReviewDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdReviewSelection {
    pub candidate_id: String,
    pub disposition: AdReviewDisposition,
    pub selected: Option<AdReviewCandidate>,
    pub source_edited: bool,
    pub deletion_approved: bool,
    pub publication_approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactChoice {
    candidate_id: String,
}

fn native_reason(reason: &str) -> Option<AdReviewReason> {
    // ProofPatch currently has prose reasons, not typed rule IDs. Accept only
    // these two known L1 review reasons; a rename/new rule fails closed.
    match reason {
        "疑似导入网页的整行导航，建议人工核对后删除" => {
            Some(AdReviewReason::CopiedNavigation)
        }
        "疑似导入网页的独立推广行，建议人工核对后删除" => {
            Some(AdReviewReason::ExplicitPromotion)
        }
        _ => None,
    }
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    caller_config: &ProofreadConfig,
) -> Result<AdReview<'a>, SkillError> {
    if source.is_empty() || source.len() > MAX_SOURCE_BYTES {
        return Err(SkillError::Schema(
            "ad review source exceeds its bounded UTF-8 scope".into(),
        ));
    }
    if source.contains('\0')
        || source
            .split_inclusive('\n')
            .take(MAX_SOURCE_LINES + 1)
            .count()
            > MAX_SOURCE_LINES
        || source
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || source.ends_with('\r')
    {
        return Err(SkillError::Schema(
            "ad review requires bounded LF/CRLF manuscript rows".into(),
        ));
    }
    if caller_config.protect_regions.len() > MAX_PROTECTED_RANGES
        || caller_config
            .protect_regions
            .iter()
            .any(|span| span.start >= span.end || source.get(span.start..span.end).is_none())
    {
        return Err(SkillError::Schema(
            "ad review has invalid author-protected source ranges".into(),
        ));
    }
    // Only transfer the author's protected regions. Caller levels, model
    // settings and terms cannot activate any other review path.
    let config = ProofreadConfig {
        levels: vec![ProofLevel::L1],
        protect_regions: caller_config.protect_regions.clone(),
        enable_l4: false,
        ..Default::default()
    };
    let reviewed = proofread_text(source, &config);
    let starts: Vec<_> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(offset, _)| offset + 1))
        .collect();
    let mut candidates = Vec::new();
    let mut truncated = false;
    for patch in reviewed.patches {
        if patch.level != ProofLevel::L1
            || patch.kind != PatchKind::Review
            || patch.status != PatchStatus::Proposed
            || patch.replacement.as_deref() != Some("")
        {
            continue;
        }
        let Some(reason) = native_reason(&patch.reason) else {
            continue;
        };
        let (start, end) = (patch.span.start, patch.span.end);
        let Ok(index) = starts.binary_search(&start) else {
            continue;
        };
        let Some(tail) = source.get(end..) else {
            continue;
        };
        if source.get(start..end) != Some(patch.original.as_str())
            || !(tail.is_empty() || tail.starts_with('\n') || tail.starts_with("\r\n"))
        {
            continue;
        }
        if candidates.len() == MAX_CANDIDATES {
            truncated = true;
            break;
        }
        candidates.push(AdReviewCandidate {
            line: index + 1,
            candidate_id: format!("line-{}", index + 1),
            byte_start: start,
            byte_end: end,
            reason,
        });
    }
    Ok(AdReview {
        source,
        candidates,
        truncated,
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &AdReview<'_>,
    choice_json: &str,
) -> Result<AdReviewSelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes() {
        return Err(SkillError::Schema(
            "ad review source no longer matches exact bytes".into(),
        ));
    }
    if choice_json.len() > MAX_CHOICE_BYTES {
        return Err(SkillError::Schema(
            "ad review choice exceeds byte limit".into(),
        ));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({ "candidate_id": &choice.candidate_id }))
        .map_err(SkillError::Firewall)?;
    let (disposition, selected) = if choice.candidate_id == KEEP_BASELINE {
        (AdReviewDisposition::BaselineRetained, None)
    } else {
        if review.truncated {
            return Err(SkillError::Schema(
                "ad review candidate scope was truncated".into(),
            ));
        }
        let found = review
            .candidates
            .iter()
            .find(|row| row.candidate_id == choice.candidate_id)
            .ok_or_else(|| {
                SkillError::Schema("ad review choice is not in the exact current review".into())
            })?;
        (
            AdReviewDisposition::EditorReviewRequired,
            Some(found.clone()),
        )
    };
    Ok(AdReviewSelection {
        candidate_id: choice.candidate_id,
        disposition,
        selected,
        source_edited: false,
        deletion_approved: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const TEXT: &str = concat!(
        "ISBN 9781234567890\r\n版权说明：https://example.org/edition\r\n\r\n",
        "上一章 | 目录 | 下一章\r\n\r\n",
        "【广告】下载本站APP！\r\n\r\n",
        "原文：请关注本站公众号。\r\n正文里的合法链接：https://example.org/source\r\n\r\n",
        "```txt\r\n\r\n上一章 | 目录 | 下一章\r\n\r\n```\r\n"
    );
    const BASELINE_FIXTURE: &str = include_str!(
        "../../../skills/examples/skill-anti-piracy-cleaner/fixtures/keep-baseline.json"
    );

    #[test]
    fn native_inspection_and_choice_cross_the_live_skill_engine_without_editing() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine.find(AD_REVIEW_NAME).unwrap().manifest.output_schema,
            AD_REVIEW_SCHEMA
        );
        let review = engine
            .inspect_ad_review(TEXT, &ProofreadConfig::default())
            .unwrap();
        let rows = review.candidates();
        assert!(!review.truncated());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].candidate_id, "line-4");
        assert_eq!(rows[0].reason, AdReviewReason::CopiedNavigation);
        assert_eq!(
            &TEXT[rows[0].byte_start..rows[0].byte_end],
            "上一章 | 目录 | 下一章"
        );
        assert_eq!(rows[1].candidate_id, "line-6");
        assert_eq!(rows[1].reason, AdReviewReason::ExplicitPromotion);
        assert_eq!(
            &TEXT[rows[1].byte_start..rows[1].byte_end],
            "【广告】下载本站APP！"
        );
        let selected = engine
            .choose_ad_review(TEXT, &review, r#"{"candidate_id":"line-4"}"#)
            .unwrap();
        assert_eq!(
            selected.disposition,
            AdReviewDisposition::EditorReviewRequired
        );
        assert_eq!(selected.selected.as_ref(), Some(&rows[0]));
        assert!(
            !selected.source_edited
                && !selected.deletion_approved
                && !selected.publication_approved
        );
        let receipt = serde_json::to_string(&selected).unwrap();
        assert!(!receipt.contains("上一章"));
        assert!(!receipt.contains("replacement"));
        let retained = engine
            .choose_ad_review(TEXT, &review, BASELINE_FIXTURE)
            .unwrap();
        assert_eq!(retained.disposition, AdReviewDisposition::BaselineRetained);
        assert!(retained.selected.is_none());
        let l1 = proofread_text(
            TEXT,
            &ProofreadConfig {
                levels: vec![ProofLevel::L1],
                ..Default::default()
            },
        );
        assert!(l1.accepted().next().is_none());
    }

    #[test]
    fn exact_snapshot_rejects_bad_ids_and_unbound_generic_apply() {
        let engine = SkillEngine::with_builtins();
        let review = engine
            .inspect_ad_review(TEXT, &ProofreadConfig::default())
            .unwrap();
        assert!(engine.apply(AD_REVIEW_NAME, BASELINE_FIXTURE).is_err());
        assert!(engine
            .apply(AD_REVIEW_NAME, r#"{"candidate_id":"line-4"}"#)
            .is_err());
        for bad in [
            r#"{"candidate_id":"line-1"}"#,
            r#"{"candidate_id":"line-04"}"#,
            r#"{"candidate_id":"line-4","delete":true}"#,
            r#"{"candidate_id":"line-4","candidate_id":"line-6"}"#,
            r#"{"candidate_id":4}"#,
            r#"{"candidate_id":"<html></html>"}"#,
            r#"{"candidate_id":"line-4"}{}"#,
        ] {
            assert!(
                engine.choose_ad_review(TEXT, &review, bad).is_err(),
                "{bad}"
            );
        }
        assert!(engine
            .choose_ad_review(&TEXT.replace("\r\n", "\n"), &review, BASELINE_FIXTURE)
            .is_err());
        assert!(engine
            .choose_ad_review(&format!("{TEXT}末尾新增。"), &review, BASELINE_FIXTURE)
            .is_err());
        assert!(SkillEngine::new(Vec::new())
            .inspect_ad_review(TEXT, &ProofreadConfig::default())
            .is_err());
    }

    #[test]
    fn explicit_regions_and_truncated_native_candidates_fail_closed() {
        let engine = SkillEngine::with_builtins();
        let proposed = proofread_text(TEXT, &ProofreadConfig::default());
        let protected = proposed
            .patches
            .iter()
            .find(|patch| patch.original == "上一章 | 目录 | 下一章")
            .unwrap()
            .span;
        let cfg = ProofreadConfig {
            protect_regions: vec![protected],
            levels: vec![ProofLevel::L4],
            enable_l4: true,
            ..Default::default()
        };
        let review = engine.inspect_ad_review(TEXT, &cfg).unwrap();
        assert_eq!(review.candidates().len(), 1);
        assert_eq!(review.candidates()[0].candidate_id, "line-6");
        let repeated = "上一章 | 目录 | 下一章\n\n".repeat(MAX_CANDIDATES + 1);
        let truncated = engine
            .inspect_ad_review(&repeated, &ProofreadConfig::default())
            .unwrap();
        assert!(truncated.truncated());
        assert_eq!(truncated.candidates().len(), MAX_CANDIDATES);
        assert!(engine
            .choose_ad_review(&repeated, &truncated, r#"{"candidate_id":"line-1"}"#)
            .is_err());
        assert!(engine
            .choose_ad_review(&repeated, &truncated, BASELINE_FIXTURE)
            .unwrap()
            .selected
            .is_none());
        assert!(engine
            .inspect_ad_review("bad\x00text", &ProofreadConfig::default())
            .is_err());
        assert!(engine
            .inspect_ad_review("bad\rtext", &ProofreadConfig::default())
            .is_err());
        assert!(engine
            .inspect_ad_review(
                &"x".repeat(MAX_SOURCE_BYTES + 1),
                &ProofreadConfig::default()
            )
            .is_err());
    }
}
