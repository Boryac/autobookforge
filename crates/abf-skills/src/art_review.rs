//! Review an author-supplied native cover pair without applying either draft.
use abf_ingest::structure::reconstruct;
use abf_visual::{render_cover, CoverOptions, CoverPalette};
use serde::{Deserialize, Serialize};

use crate::skill::SkillError;

pub const ART_REVIEW_NAME: &str = "skill-art-director";
pub const ART_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_MANUSCRIPT: usize = 8 * 1024 * 1024;
const MAX_COVER: usize = 128 * 1024;
const MAX_CHOICE: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ArtReviewSource<'a> {
    pub manuscript: &'a str,
    pub title: &'a str,
    pub author: Option<&'a str>,
}

pub struct CoverReviewDraft<'a> {
    pub id: &'a str,
    pub palette: u8,
    pub svg: &'a [u8],
}

pub struct ArtReview<'a> {
    source: ArtReviewSource<'a>,
    baseline: &'a [u8],
    candidate: &'a [u8],
    baseline_id: String,
    candidate_id: String,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtReviewDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct ArtReviewSelection {
    pub candidate_id: String,
    pub disposition: ArtReviewDisposition,
    pub svg_bytes_verified: bool,
    pub cover_applied: bool,
    pub visual_quality_verified: bool,
    pub rights_verified: bool,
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
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_label(s: &str, limit: usize) -> bool {
    !s.is_empty()
        && s == s.trim()
        && s.chars().count() <= limit
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

pub(crate) fn inspect<'a>(
    source: ArtReviewSource<'a>,
    baseline: CoverReviewDraft<'a>,
    candidate: CoverReviewDraft<'a>,
) -> Result<ArtReview<'a>, SkillError> {
    if source.manuscript.is_empty()
        || source.manuscript.len() > MAX_MANUSCRIPT
        || source.manuscript.contains('\0')
        || !valid_label(source.title, 48)
        || source.author.is_some_and(|author| !valid_label(author, 32))
    {
        return Err(fail(
            "art review requires bounded exact source and explicit plain cover metadata",
        ));
    }
    if baseline.id == candidate.id
        || baseline.palette == candidate.palette
        || baseline.svg == candidate.svg
    {
        return Err(fail("art review requires distinct baseline and candidate"));
    }
    // The cover uses only explicit metadata; do not parse or guess it from manuscript prose.
    let mut meta = reconstruct("", source.title).0.meta;
    meta.author = source.author.map(str::to_owned);
    for draft in [&baseline, &candidate] {
        if !valid_id(draft.id)
            || draft.palette >= 6
            || draft.svg.is_empty()
            || draft.svg.len() > MAX_COVER
        {
            return Err(fail(
                "art review accepts only a bounded native SVG and one of six preset palettes",
            ));
        }
        let options = CoverOptions {
            palette: CoverPalette::from_index(draft.palette.into()),
            ..CoverOptions::default()
        };
        if render_cover(&meta, &options).as_bytes() != draft.svg {
            return Err(fail(
                "art review SVG must exactly match native cover rendering for this metadata",
            ));
        }
    }
    Ok(ArtReview {
        source,
        baseline: baseline.svg,
        candidate: candidate.svg,
        baseline_id: baseline.id.into(),
        candidate_id: candidate.id.into(),
    })
}

pub(crate) fn select(
    current: ArtReviewSource<'_>,
    baseline_svg: &[u8],
    candidate_svg: &[u8],
    review: &ArtReview<'_>,
    choice_json: &str,
) -> Result<ArtReviewSelection, SkillError> {
    if current != review.source
        || baseline_svg != review.baseline
        || candidate_svg != review.candidate
    {
        return Err(fail("art review source, metadata or SVG evidence changed"));
    }
    if choice_json.len() > MAX_CHOICE {
        return Err(fail("art review choice exceeds the input limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| fail("art review only accepts an exact candidate id"))?;
    let disposition = if choice.candidate_id == review.baseline_id {
        ArtReviewDisposition::BaselineRetained
    } else if choice.candidate_id == review.candidate_id {
        ArtReviewDisposition::EditorReviewRequired
    } else {
        return Err(fail("art review choice is not in the author-approved pair"));
    };
    Ok(ArtReviewSelection {
        candidate_id: choice.candidate_id,
        disposition,
        svg_bytes_verified: true,
        cover_applied: false,
        visual_quality_verified: false,
        rights_verified: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const SOURCE: ArtReviewSource<'_> = ArtReviewSource {
        manuscript: "\u{feff}第一章 春雨\r\n青石湿润。\r\n",
        title: "春雨 & 北风",
        author: Some("作者甲"),
    };

    fn actual(palette: u8) -> String {
        let mut book = reconstruct(SOURCE.manuscript, SOURCE.title).0;
        book.meta.author = SOURCE.author.map(str::to_owned);
        render_cover(
            &book.meta,
            &CoverOptions {
                palette: CoverPalette::from_index(palette.into()),
                ..CoverOptions::default()
            },
        )
    }

    fn draft<'a>(id: &'a str, palette: u8, svg: &'a str) -> CoverReviewDraft<'a> {
        CoverReviewDraft {
            id,
            palette,
            svg: svg.as_bytes(),
        }
    }

    #[test]
    fn actual_native_cover_pair_is_review_only() {
        let baseline = actual(0);
        let candidate = actual(1);
        assert!(candidate.contains("春雨 &amp; 北风"));
        assert!(candidate.contains("作者甲"));
        assert_ne!(baseline, candidate);
        let engine = SkillEngine::with_builtins();
        let review = engine
            .inspect_art_review(
                SOURCE,
                draft("quiet", 0, &baseline),
                draft("paper", 1, &candidate),
            )
            .unwrap();
        for (id, disposition) in [
            ("quiet", ArtReviewDisposition::BaselineRetained),
            ("paper", ArtReviewDisposition::EditorReviewRequired),
        ] {
            let choice = engine
                .choose_art_review(
                    SOURCE,
                    baseline.as_bytes(),
                    candidate.as_bytes(),
                    &review,
                    &format!(r#"{{"candidate_id":"{id}"}}"#),
                )
                .unwrap();
            assert_eq!(choice.disposition, disposition);
            assert!(choice.svg_bytes_verified);
            assert!(
                !choice.cover_applied
                    && !choice.visual_quality_verified
                    && !choice.rights_verified
                    && !choice.publication_approved
            );
        }
        assert!(engine
            .apply(ART_REVIEW_NAME, r#"{"candidate_id":"paper"}"#)
            .is_err());
    }

    #[test]
    fn rejects_altered_or_misattributed_svg_and_collapsed_presets() {
        let baseline = actual(0);
        let candidate = actual(1);
        let mutated = format!("{candidate}<script/>");
        let engine = SkillEngine::with_builtins();
        for wrong in [
            draft("paper", 1, &mutated),
            draft("paper", 0, &candidate),
            draft("paper", 6, &baseline),
            draft("quiet", 1, &candidate),
        ] {
            assert!(engine
                .inspect_art_review(SOURCE, draft("quiet", 0, &baseline), wrong)
                .is_err());
        }
        assert!(engine
            .inspect_art_review(
                ArtReviewSource {
                    title: "other title",
                    ..SOURCE
                },
                draft("quiet", 0, &baseline),
                draft("paper", 1, &candidate)
            )
            .is_err());
    }

    #[test]
    fn rejects_stale_metadata_source_evidence_and_unapproved_fields() {
        let baseline = actual(0);
        let candidate = actual(1);
        let engine = SkillEngine::with_builtins();
        let review = engine
            .inspect_art_review(
                SOURCE,
                draft("quiet", 0, &baseline),
                draft("paper", 1, &candidate),
            )
            .unwrap();
        for (source, baseline_bytes, candidate_bytes, json) in [
            (
                ArtReviewSource {
                    manuscript: "changed",
                    ..SOURCE
                },
                baseline.as_bytes(),
                candidate.as_bytes(),
                r#"{"candidate_id":"paper"}"#,
            ),
            (
                ArtReviewSource {
                    author: None,
                    ..SOURCE
                },
                baseline.as_bytes(),
                candidate.as_bytes(),
                r#"{"candidate_id":"paper"}"#,
            ),
            (
                SOURCE,
                candidate.as_bytes(),
                baseline.as_bytes(),
                r#"{"candidate_id":"paper"}"#,
            ),
            (
                SOURCE,
                baseline.as_bytes(),
                candidate.as_bytes(),
                r#"{"candidate_id":"unbound"}"#,
            ),
            (
                SOURCE,
                baseline.as_bytes(),
                candidate.as_bytes(),
                r#"{"candidate_id":"paper","css":"body{}"}"#,
            ),
            (
                SOURCE,
                baseline.as_bytes(),
                candidate.as_bytes(),
                r#"{"candidate_id":"paper","candidate_id":"quiet"}"#,
            ),
        ] {
            assert!(engine
                .choose_art_review(source, baseline_bytes, candidate_bytes, &review, json)
                .is_err());
        }
    }
}
