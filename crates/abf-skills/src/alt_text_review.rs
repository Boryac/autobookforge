//! Cross-check the already reviewed Python image evidence; never decode or describe art.
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};

use crate::skill::SkillError;

pub const ALT_TEXT_REVIEW_NAME: &str = "skill-alt-text-writer";
pub const ALT_TEXT_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const BASELINE: &str = "keep-baseline";
const REVIEWED: &str = "review-accepted-alt";

/// The authority must supply a separate exact snapshot from the successful Python review.
/// Equality here detects drift; it does not authenticate that authority or recompute SHA-256.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AltTextEvidence<'a> {
    pub png: &'a [u8],
    pub origin_evidence: &'a [u8],
    pub approval_receipt: &'a [u8],
    pub proposal: &'a [u8],
    pub author_review: &'a [u8],
    pub figure_manifest: &'a [u8],
    pub decoded_asset_row: &'a [u8],
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct AltTextAudit {
    pub asset_id: String,
    pub chapter_index: usize,
    pub external_decoded_pixels: [u32; 2],
    pub python_recorded_png_sha256: String,
    pub python_recorded_evidence_sha256: String,
    pub alt_chars: usize,
    pub caption_chars: usize,
}

pub struct AltTextReview<'a> {
    snapshot: AltTextEvidence<'a>,
    audit: AltTextAudit,
}

impl AltTextReview<'_> {
    pub fn audit(&self) -> &AltTextAudit {
        &self.audit
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct AltTextSelection {
    pub candidate_id: String,
    pub audit_for_editor: Option<AltTextAudit>,
    pub native_sha256_recomputed: bool,
    pub native_image_decoded: bool,
    pub alt_generated_or_applied: bool,
    pub image_description_verified: bool,
    pub rights_verified: bool,
    pub publication_approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    state: String,
    manifest: String,
    manifest_sha256: String,
    proposal_sha256: String,
    review_sha256: String,
    registry_sha256: String,
    source_png_sha256: String,
    evidence_sha256: String,
    publication_approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    schema: String,
    asset_id: String,
    source_png_sha256: String,
    alt: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthorReview {
    schema: String,
    decision: String,
    proposal_sha256: String,
    registry_sha256: String,
    human_use_scope: String,
    chapter_index: u32,
    caption: String,
    #[serde(default, deserialize_with = "present_text")]
    after_paragraph: Option<String>,
    #[serde(default, deserialize_with = "present_text")]
    chapter_title: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    chapter_index: u32,
    png: String,
    sha256: String,
    alt: String,
    caption: String,
    #[serde(default, deserialize_with = "present_text")]
    after_paragraph: Option<String>,
    #[serde(default, deserialize_with = "present_text")]
    chapter_title: Option<String>,
    #[serde(default, deserialize_with = "present_text")]
    placement: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecodedAsset {
    id: String,
    source_label: String,
    credit: String,
    human_use_scope: String,
    status: String,
    eligible_for_manifest: bool,
    findings: Vec<String>,
    png: String,
    png_sha256: String,
    evidence: String,
    evidence_sha256: String,
    pixels: [u32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactChoice {
    candidate_id: String,
}

fn present_text<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    String::deserialize(d).map(Some)
}

fn fail(message: &str) -> SkillError {
    SkillError::Schema(message.into())
}

fn parse<T: DeserializeOwned>(bytes: &[u8], limit: usize) -> Result<T, SkillError> {
    if bytes.is_empty() || bytes.len() > limit {
        return Err(fail(
            "alt review evidence is empty or exceeds the input limit",
        ));
    }
    serde_json::from_slice(bytes)
        .map_err(|_| fail("alt review expects exact Python evidence schemas"))
}

fn sha_label(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn leaf(s: &str) -> bool {
    let Some((stem, ext)) = s.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem.len() <= 80
        && stem.as_bytes()[0].is_ascii_alphanumeric()
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && !ext.is_empty()
        && ext.len() <= 8
        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn line(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= max
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c,
            '<' | '>' | '\u{00AD}' | '\u{061C}' | '\u{200B}'..='\u{200F}' |
            '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

pub(crate) fn inspect<'a>(
    current: AltTextEvidence<'_>,
    python_verified: AltTextEvidence<'a>,
) -> Result<AltTextReview<'a>, SkillError> {
    if current.png.len() > 8 * 1024 * 1024
        || !current.png.starts_with(b"\x89PNG\r\n\x1a\n")
        || current.origin_evidence.is_empty()
        || current.origin_evidence.len() > 1024 * 1024
        || current.approval_receipt.len() > 4096
        || current.proposal.len() > 4096
        || current.author_review.len() > 16 * 1024
        || current.figure_manifest.len() > 16 * 1024
        || current.decoded_asset_row.len() > 4096
        || current != python_verified
    {
        return Err(fail("alt review needs exact bounded current bytes matching the independently verified snapshot"));
    }
    let approval: Approval = parse(current.approval_receipt, 4096)?;
    let proposal: Proposal = parse(current.proposal, 4096)?;
    let author: AuthorReview = parse(current.author_review, 16 * 1024)?;
    let manifest: Manifest = parse(current.figure_manifest, 16 * 1024)?;
    let asset: DecodedAsset = parse(current.decoded_asset_row, 4096)?;
    if approval.state != "author_accepted_manifest_prepared"
        || approval.publication_approved
        || !leaf(&approval.manifest)
        || !approval.manifest.to_ascii_lowercase().ends_with(".json")
        || ![
            &approval.manifest_sha256,
            &approval.proposal_sha256,
            &approval.review_sha256,
            &approval.registry_sha256,
            &approval.source_png_sha256,
            &approval.evidence_sha256,
        ]
        .iter()
        .all(|value| sha_label(value))
        || proposal.schema != "autobookforge.alt-text-proposal.v1"
        || !id(&proposal.asset_id)
        || approval.source_png_sha256 != proposal.source_png_sha256
        || author.schema != "autobookforge.alt-text-author-review.v1"
        || author.decision != "accept"
        || author.proposal_sha256 != approval.proposal_sha256
        || author.registry_sha256 != approval.registry_sha256
        || asset.status != "CHECKED"
        || !asset.eligible_for_manifest
        || !asset.findings.is_empty()
        || asset.id != proposal.asset_id
        || asset.png_sha256 != approval.source_png_sha256
        || asset.evidence_sha256 != approval.evidence_sha256
        || asset.human_use_scope != author.human_use_scope
        || !line(&asset.human_use_scope, 512)
        || !line(&asset.source_label, 512)
        || !line(&asset.credit, 512)
        || !leaf(&asset.png)
        || !asset.png.to_ascii_lowercase().ends_with(".png")
        || !leaf(&asset.evidence)
        || asset.png.eq_ignore_ascii_case(&asset.evidence)
        || asset.pixels.iter().any(|&d| d == 0 || d > 8192)
        || u64::from(asset.pixels[0]) * u64::from(asset.pixels[1]) > 16_000_000
        || !line(&proposal.alt, 240)
        || !line(&author.caption, 512)
        || !line(&manifest.caption, 512)
        || manifest.alt != proposal.alt
        || manifest.caption != format!("{} | {}", author.caption, asset.credit)
        || manifest.chapter_index != author.chapter_index
        || manifest.png != asset.png
        || manifest.sha256 != approval.source_png_sha256
    {
        return Err(fail(
            "alt review authority, image, scope, text or SHA-256 labels disagree",
        ));
    }
    let placement_matches = match (&author.after_paragraph, &author.chapter_title) {
        (Some(paragraph), None) => {
            line(paragraph, 16_384)
                && manifest.after_paragraph.as_ref() == Some(paragraph)
                && manifest.chapter_title.is_none()
                && manifest.placement.is_none()
        }
        (None, Some(title)) => {
            line(title, 512)
                && manifest.chapter_title.as_ref() == Some(title)
                && manifest.after_paragraph.is_none()
                && manifest.placement.as_deref() == Some("chapter_opener")
        }
        _ => false,
    };
    if !placement_matches {
        return Err(fail("alt review needs one exact author-approved placement"));
    }
    Ok(AltTextReview {
        snapshot: python_verified,
        audit: AltTextAudit {
            asset_id: asset.id,
            chapter_index: author.chapter_index as usize,
            external_decoded_pixels: asset.pixels,
            python_recorded_png_sha256: approval.source_png_sha256,
            python_recorded_evidence_sha256: approval.evidence_sha256,
            alt_chars: proposal.alt.chars().count(),
            caption_chars: author.caption.chars().count(),
        },
    })
}

pub(crate) fn select(
    current: AltTextEvidence<'_>,
    review: &AltTextReview<'_>,
    choice_json: &str,
) -> Result<AltTextSelection, SkillError> {
    if choice_json.len() > 1024 || current != review.snapshot {
        return Err(fail(
            "alt review exact evidence snapshot or choice bounds changed",
        ));
    }
    let choice: ExactChoice = parse(choice_json.as_bytes(), 1024)?;
    let audit_for_editor = match choice.candidate_id.as_str() {
        BASELINE => None,
        REVIEWED => Some(review.audit.clone()),
        _ => {
            return Err(fail(
                "alt review only permits retaining baseline or reviewing the accepted alt",
            ))
        }
    };
    Ok(AltTextSelection {
        candidate_id: choice.candidate_id,
        audit_for_editor,
        native_sha256_recomputed: false,
        native_image_decoded: false,
        alt_generated_or_applied: false,
        image_description_verified: false,
        rights_verified: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    // Fixture emitted by the real Python choose / Pillow catalog / author approve
    // paths; synthetic 32 × 16 plate, all file bytes preserved.
    const GOOD: AltTextEvidence<'static> = AltTextEvidence {
        png: &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 16,
            8, 2, 0, 0, 0, 248, 98, 234, 14, 0, 0, 0, 39, 73, 68, 65, 84, 120, 156, 99, 84, 80,
            213, 99, 160, 37, 96, 162, 169, 233, 12, 163, 22, 16, 1, 70, 227, 128, 32, 24, 13, 34,
            130, 96, 52, 136, 8, 130, 161, 31, 68, 0, 31, 121, 0, 147, 159, 156, 190, 190, 0, 0, 0,
            0, 73, 69, 78, 68, 174, 66, 96, 130,
        ],
        origin_evidence: r#"Author-created synthetic geometric plate; local review only."#
            .as_bytes(),
        approval_receipt: r#"{
  "state": "author_accepted_manifest_prepared",
  "manifest": "figure.json",
  "manifest_sha256": "7dbcd56707d32c3d1bdaff7fb42741c6bd225c98834324594673ce0346f8ad10",
  "proposal_sha256": "dfaa1956ccb1030c78d36e4444e1b582449a35c3342843bbd1ebdf372b685ea0",
  "review_sha256": "35b84ee01f1d9d25486fe681e2548160d41aaae605eb32e651f80b882e2c5a75",
  "registry_sha256": "6bc14344a4fcbd6bedcf4c36cc8987a48764c7e371a06e1c3fedfa2777f23a22",
  "source_png_sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "evidence_sha256": "a103cec771f2ad0912a19d91c1da2624f823e31b91320ece22e65d73eceed0e4",
  "publication_approved": false
}
"#
        .as_bytes(),
        proposal: r#"{
  "schema": "autobookforge.alt-text-proposal.v1",
  "asset_id": "author-plate",
  "source_png_sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "alt": "深色底图。"
}
"#
        .as_bytes(),
        author_review: r#"{
  "schema": "autobookforge.alt-text-author-review.v1",
  "decision": "accept",
  "proposal_sha256": "dfaa1956ccb1030c78d36e4444e1b582449a35c3342843bbd1ebdf372b685ea0",
  "registry_sha256": "6bc14344a4fcbd6bedcf4c36cc8987a48764c7e371a06e1c3fedfa2777f23a22",
  "human_use_scope": "local review only",
  "chapter_index": 0,
  "after_paragraph": "Authored anchor.",
  "caption": "Diagram sample."
}
"#
        .as_bytes(),
        figure_manifest: r#"{
  "chapter_index": 0,
  "after_paragraph": "Authored anchor.",
  "png": "plate.png",
  "sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "alt": "深色底图。",
  "caption": "Diagram sample. | Author geometry fixture"
}
"#
        .as_bytes(),
        decoded_asset_row: r#"{
  "id": "author-plate",
  "source_label": "Synthetic source",
  "credit": "Author geometry fixture",
  "human_use_scope": "local review only",
  "status": "CHECKED",
  "eligible_for_manifest": true,
  "findings": [],
  "png": "plate.png",
  "png_sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "evidence": "origin.txt",
  "evidence_sha256": "a103cec771f2ad0912a19d91c1da2624f823e31b91320ece22e65d73eceed0e4",
  "pixels": [
    32,
    16
  ]
}
"#
        .as_bytes(),
    };

    const OPENER: AltTextEvidence<'static> = AltTextEvidence {
        approval_receipt: r#"{
  "state": "author_accepted_manifest_prepared",
  "manifest": "figure.json",
  "manifest_sha256": "4a354eb08471ea60d6c90f89000746c9cdb69ab4782191cd4b02a978234b9992",
  "proposal_sha256": "dfaa1956ccb1030c78d36e4444e1b582449a35c3342843bbd1ebdf372b685ea0",
  "review_sha256": "333126a447cadb7d6ca66aa930249edd021344286adadaea8bf606019011a7ec",
  "registry_sha256": "6bc14344a4fcbd6bedcf4c36cc8987a48764c7e371a06e1c3fedfa2777f23a22",
  "source_png_sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "evidence_sha256": "a103cec771f2ad0912a19d91c1da2624f823e31b91320ece22e65d73eceed0e4",
  "publication_approved": false
}
"#
        .as_bytes(),
        author_review: r#"{
  "schema": "autobookforge.alt-text-author-review.v1",
  "decision": "accept",
  "proposal_sha256": "dfaa1956ccb1030c78d36e4444e1b582449a35c3342843bbd1ebdf372b685ea0",
  "registry_sha256": "6bc14344a4fcbd6bedcf4c36cc8987a48764c7e371a06e1c3fedfa2777f23a22",
  "human_use_scope": "local review only",
  "chapter_index": 0,
  "caption": "Diagram sample.",
  "chapter_title": "Opening"
}
"#
        .as_bytes(),
        figure_manifest: r#"{
  "chapter_index": 0,
  "placement": "chapter_opener",
  "chapter_title": "Opening",
  "png": "plate.png",
  "sha256": "05e355bcb1ccf126622efaf891f5bcd25105cf70a897cbddd19f0730bce978d4",
  "alt": "深色底图。",
  "caption": "Diagram sample. | Author geometry fixture"
}
"#
        .as_bytes(),
        ..GOOD
    };

    #[test]
    fn real_python_bundle_has_only_exact_native_evidence_review() {
        let engine = SkillEngine::with_builtins();
        let review = engine.inspect_alt_text(GOOD, GOOD).unwrap();
        assert!(engine.inspect_alt_text(OPENER, OPENER).is_ok());
        assert!(engine.inspect_alt_text(OPENER, GOOD).is_err());
        assert_eq!(review.audit().external_decoded_pixels, [32, 16]);
        assert_eq!(review.audit().alt_chars, "深色底图。".chars().count());
        assert_eq!(
            review.audit().caption_chars,
            "Diagram sample.".chars().count()
        );
        let selected = engine
            .choose_alt_text(GOOD, &review, r#"{"candidate_id":"review-accepted-alt"}"#)
            .unwrap();
        assert_eq!(selected.audit_for_editor.as_ref(), Some(review.audit()));
        assert!(
            !selected.native_sha256_recomputed
                && !selected.native_image_decoded
                && !selected.alt_generated_or_applied
                && !selected.image_description_verified
                && !selected.rights_verified
                && !selected.publication_approved
        );
        let json = serde_json::to_string(&selected).unwrap();
        assert!(!json.contains("深色底图。") && !json.contains("Diagram sample."));
        let baseline = engine
            .choose_alt_text(GOOD, &review, r#"{"candidate_id":"keep-baseline"}"#)
            .unwrap();
        assert!(baseline.audit_for_editor.is_none());
        assert!(engine
            .apply(
                ALT_TEXT_REVIEW_NAME,
                r#"{"candidate_id":"review-accepted-alt"}"#
            )
            .is_err());
    }

    #[test]
    fn changed_live_image_evidence_and_text_are_held() {
        let engine = SkillEngine::with_builtins();
        let review = engine.inspect_alt_text(GOOD, GOOD).unwrap();
        let mut image = GOOD.png.to_vec();
        image[31] ^= 1;
        let mut origin = GOOD.origin_evidence.to_vec();
        origin.push(b'!');
        let review_lf = [GOOD.author_review, b"\n"].concat();
        for changed in [
            AltTextEvidence {
                png: &image,
                ..GOOD
            },
            AltTextEvidence {
                origin_evidence: &origin,
                ..GOOD
            },
            AltTextEvidence {
                author_review: &review_lf,
                ..GOOD
            },
        ] {
            assert!(engine.inspect_alt_text(changed, GOOD).is_err());
            assert!(engine
                .choose_alt_text(
                    changed,
                    &review,
                    r#"{"candidate_id":"review-accepted-alt"}"#
                )
                .is_err());
        }
        for choice in [
            r#"{"candidate_id":"unlisted"}"#,
            r#"{"candidate_id":"review-accepted-alt","alt":"invented"}"#,
            r#"{"candidate_id":"review-accepted-alt","candidate_id":"keep-baseline"}"#,
        ] {
            assert!(engine.choose_alt_text(GOOD, &review, choice).is_err());
        }
    }

    #[test]
    fn contradictory_or_nonexact_external_records_are_held_even_if_borrowed_bytes_match() {
        let engine = SkillEngine::with_builtins();
        let approval = String::from_utf8_lossy(GOOD.approval_receipt);
        let author = String::from_utf8_lossy(GOOD.author_review);
        let asset = String::from_utf8_lossy(GOOD.decoded_asset_row);
        let manifest = String::from_utf8_lossy(GOOD.figure_manifest);
        let falsely_published = approval.replace("false", "true");
        let duplicate =
            approval.replacen('{', r#"{"state":"author_accepted_manifest_prepared","#, 1);
        let veto = author.replace(r#""accept""#, r#""veto""#);
        let shape_unknown = author.replacen('{', r#"{"new_alt":"made up","#, 1);
        let dimensions = asset.replace("32,", "10000,");
        let credit = manifest.replace("Author geometry fixture", "Different credit");
        let placement = manifest.replace("Authored anchor.", "Different anchor.");
        let conflicting_caption = manifest.replace("Diagram sample.", "New caption.");
        for changed in [
            AltTextEvidence {
                approval_receipt: falsely_published.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                approval_receipt: duplicate.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                author_review: veto.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                author_review: shape_unknown.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                decoded_asset_row: dimensions.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                figure_manifest: credit.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                figure_manifest: placement.as_bytes(),
                ..GOOD
            },
            AltTextEvidence {
                figure_manifest: conflicting_caption.as_bytes(),
                ..GOOD
            },
        ] {
            assert!(engine.inspect_alt_text(changed, changed).is_err());
        }
    }
}
