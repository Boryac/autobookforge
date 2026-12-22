//! Review exact author-attached scholarly notes, never verify their historical claims.
use abf_ingest::structure::{heading_of, reconstruct};
use abf_proofread::{detect_protect_regions, firewall::contains_html, ProofreadConfig};
use serde::{Deserialize, Serialize};

use crate::skill::SkillError;

pub const HISTORICAL_NOTE_REVIEW_NAME: &str = "skill-historical-annotator";
pub const HISTORICAL_NOTE_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const BASELINE: &str = "keep-baseline";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HistoricalNoteSource<'a> {
    pub manuscript: &'a str,
    pub reference_text: &'a str,
    pub reference_label: &'a str,
    pub reference_quotation: &'a str,
    pub annotation_label: &'a str,
    pub annotation_note: &'a str,
}

pub struct AuthoredHistoricalNotePlan<'a> {
    pub candidate_id: &'a str,
    pub chapter_index: usize,
    pub paragraph: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoricalNoteLocation {
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoricalNoteAudit {
    pub chapter_index: usize,
    pub paragraph: HistoricalNoteLocation,
    pub reference: HistoricalNoteLocation,
    pub reference_label_chars: usize,
    pub annotation_label_chars: usize,
    pub annotation_note_chars: usize,
}

pub struct HistoricalNoteReview<'a> {
    source: HistoricalNoteSource<'a>,
    candidate_id: String,
    audit: HistoricalNoteAudit,
}

impl HistoricalNoteReview<'_> {
    pub fn audit(&self) -> &HistoricalNoteAudit {
        &self.audit
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoricalNoteSelection {
    pub candidate_id: String,
    pub audit_for_editor: Option<HistoricalNoteAudit>,
    pub source_edited: bool,
    pub annotation_applied: bool,
    pub reference_authenticity_verified: bool,
    pub historical_claim_verified: bool,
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

fn bounded_text(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128 * 1024
        && !s.contains('\0')
        && !s.ends_with('\r')
        && !s
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'\r' && w[1] != b'\n')
        && s.bytes().filter(|&b| b == b'\n').take(12_000).count() < 12_000
}

fn literal(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= max
        && !contains_html(s)
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

fn unique_reference(raw: &str, quotation: &str) -> Result<HistoricalNoteLocation, SkillError> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let bom = raw.len() - text.len();
    let mut offset = 0;
    let mut found = None;
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += line.len();
        if line.trim_end_matches(['\r', '\n']) == quotation {
            if found.is_some() {
                return Err(fail("historical note supporting quotation is ambiguous"));
            }
            let end = start + quotation.len();
            if detect_protect_regions(text)
                .iter()
                .any(|p| p.start < end && start < p.end)
            {
                return Err(fail(
                    "historical note supporting quotation overlaps protected literal content",
                ));
            }
            found = Some(HistoricalNoteLocation {
                line: idx + 1,
                byte_start: bom + start,
                byte_end: bom + end,
            });
        }
    }
    found.ok_or_else(|| fail("historical note supporting quotation is not an exact reference line"))
}

pub(crate) fn inspect<'a>(
    source: HistoricalNoteSource<'a>,
    plan: &AuthoredHistoricalNotePlan<'_>,
    author: &ProofreadConfig,
) -> Result<HistoricalNoteReview<'a>, SkillError> {
    if !bounded_text(source.manuscript) || !bounded_text(source.reference_text) {
        return Err(fail(
            "historical note requires bounded exact manuscript and reference text",
        ));
    }
    let id = plan.candidate_id;
    if id.is_empty()
        || id.len() > 64
        || id == BASELINE
        || !id.as_bytes()[0].is_ascii_alphanumeric()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || !literal(plan.paragraph, 4096)
        || !literal(source.reference_quotation, 4096)
        || !literal(source.reference_label, 180)
        || !literal(source.annotation_label, 40)
        || !literal(source.annotation_note, 4096)
    {
        return Err(fail(
            "historical note needs exact author-provided paragraph, note and reference fields",
        ));
    }
    if author.protect_regions.len() > 64
        || author
            .protect_regions
            .iter()
            .any(|p| p.start >= p.end || source.manuscript.get(p.start..p.end).is_none())
    {
        return Err(fail(
            "historical note author protection has invalid or oversized ranges",
        ));
    }

    let text = source
        .manuscript
        .strip_prefix('\u{feff}')
        .unwrap_or(source.manuscript);
    let bom = source.manuscript.len() - text.len();
    let (book, _) = reconstruct(text, "");
    let chapter = book
        .chapters
        .get(plan.chapter_index)
        .ok_or_else(|| fail("historical note needs an exact native chapter index"))?;
    let (heading, body) = chapter
        .blocks
        .split_first()
        .ok_or_else(|| fail("historical note chapter has no explicit body"))?;
    if heading
        .span
        .filter(|span| {
            chapter
                .span
                .is_some_and(|chapter| chapter.start == span.start)
        })
        .and_then(|span| text.get(span.start..span.end))
        .and_then(heading_of)
        .is_none()
    {
        return Err(fail(
            "historical note needs an explicit native chapter heading",
        ));
    }
    let mut matches = body.iter().filter_map(|block| {
        let span = block.span?;
        (block.text == plan.paragraph
            && text
                .get(span.start..span.end)
                .is_some_and(|raw| raw == plan.paragraph))
        .then_some(span)
    });
    let raw = matches.next().ok_or_else(|| {
        fail("historical note anchor does not equal a complete raw and native body paragraph")
    })?;
    if matches.next().is_some()
        || plan.paragraph.starts_with(['#', '>'])
        || heading_of(plan.paragraph).is_some()
    {
        return Err(fail("historical note anchor is ambiguous or structural"));
    }
    if detect_protect_regions(text)
        .iter()
        .any(|p| p.start < raw.end && raw.start < p.end)
        || author
            .protect_regions
            .iter()
            .any(|p| p.start < raw.end + bom && raw.start + bom < p.end)
    {
        return Err(fail(
            "historical note anchor overlaps native literal or author-protected source",
        ));
    }
    let reference = unique_reference(source.reference_text, source.reference_quotation)?;
    Ok(HistoricalNoteReview {
        source,
        candidate_id: id.into(),
        audit: HistoricalNoteAudit {
            chapter_index: plan.chapter_index,
            paragraph: HistoricalNoteLocation {
                line: 1 + text[..raw.start].bytes().filter(|&b| b == b'\n').count(),
                byte_start: raw.start + bom,
                byte_end: raw.end + bom,
            },
            reference,
            reference_label_chars: source.reference_label.chars().count(),
            annotation_label_chars: source.annotation_label.chars().count(),
            annotation_note_chars: source.annotation_note.chars().count(),
        },
    })
}

pub(crate) fn select(
    current: HistoricalNoteSource<'_>,
    review: &HistoricalNoteReview<'_>,
    choice_json: &str,
) -> Result<HistoricalNoteSelection, SkillError> {
    if current != review.source || choice_json.len() > 1024 {
        return Err(fail(
            "historical note source, reference or note changed, or choice is oversized",
        ));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| fail("historical note review only accepts an exact candidate id"))?;
    let audit_for_editor = if choice.candidate_id == BASELINE {
        None
    } else if choice.candidate_id == review.candidate_id {
        Some(review.audit.clone())
    } else {
        return Err(fail(
            "historical note review choice is not in the author-approved pair",
        ));
    };
    Ok(HistoricalNoteSelection {
        candidate_id: choice.candidate_id,
        audit_for_editor,
        source_edited: false,
        annotation_applied: false,
        reference_authenticity_verified: false,
        historical_claim_verified: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const ANCHOR: &str = "雨后门楼重新开放。";
    const QUOTE: &str = "辛卯，重开北门。";
    const SOURCE: HistoricalNoteSource<'_> = HistoricalNoteSource {
        manuscript: "\u{feff}第一章 门楼\r\n\r\n雨后门楼重新开放。\r\n\r\n后记尚待补全。\r\n",
        reference_text: "\u{feff}原记抄本（学习样例）\r\n辛卯，重开北门。\r\n",
        reference_label: "作者提供的样本抄本，卷二",
        reference_quotation: QUOTE,
        annotation_label: "注一",
        annotation_note: "作者拟将此句收入后续的版本考证，年代仍待核对。",
    };

    fn plan(paragraph: &str) -> AuthoredHistoricalNotePlan<'_> {
        AuthoredHistoricalNotePlan {
            candidate_id: "note-a",
            chapter_index: 0,
            paragraph,
        }
    }

    #[test]
    fn exact_native_paragraph_and_reference_coordinates_do_not_verify_history() {
        let engine = SkillEngine::with_builtins();
        let review = engine
            .inspect_historical_note(SOURCE, &plan(ANCHOR), &ProofreadConfig::default())
            .unwrap();
        let audit = review.audit();
        let (original, reference) = (&audit.paragraph, &audit.reference);
        assert_eq!((original.line, reference.line), (3, 2));
        assert_eq!(
            &SOURCE.manuscript[original.byte_start..original.byte_end],
            ANCHOR
        );
        assert_eq!(
            &SOURCE.reference_text[reference.byte_start..reference.byte_end],
            QUOTE
        );
        let selected = engine
            .choose_historical_note(SOURCE, &review, r#"{"candidate_id":"note-a"}"#)
            .unwrap();
        assert_eq!(selected.audit_for_editor.as_ref(), Some(audit));
        assert!(
            !selected.source_edited
                && !selected.annotation_applied
                && !selected.reference_authenticity_verified
                && !selected.historical_claim_verified
                && !selected.publication_approved
        );
        let json = serde_json::to_string(&selected).unwrap();
        for private in [
            ANCHOR,
            QUOTE,
            SOURCE.annotation_note,
            SOURCE.reference_label,
        ] {
            assert!(!json.contains(private));
        }
        let baseline = engine
            .choose_historical_note(SOURCE, &review, r#"{"candidate_id":"keep-baseline"}"#)
            .unwrap();
        assert!(baseline.audit_for_editor.is_none());
        assert!(engine
            .apply(HISTORICAL_NOTE_REVIEW_NAME, r#"{"candidate_id":"note-a"}"#)
            .is_err());
    }

    #[test]
    fn refuses_hard_wrapped_and_duplicate_anchors_or_unquoted_sources() {
        let engine = SkillEngine::with_builtins();
        let guarded = ProofreadConfig::default();
        for changed in [
            HistoricalNoteSource {
                manuscript: "第一章 门楼\n\n雨后门楼\n重新开放。\n",
                ..SOURCE
            },
            HistoricalNoteSource {
                manuscript: "第一章 门楼\n\n雨后门楼重新开放。\n\n雨后门楼重新开放。\n",
                ..SOURCE
            },
            HistoricalNoteSource {
                manuscript: "第一章 门楼\n\n~~~\n雨后门楼重新开放。\n~~~\n",
                ..SOURCE
            },
            HistoricalNoteSource {
                reference_text: "辛卯，重开北门。\n\n辛卯，重开北门。\n",
                ..SOURCE
            },
            HistoricalNoteSource {
                reference_text: "原稿补记：辛卯，重开北门。\n",
                ..SOURCE
            },
            HistoricalNoteSource {
                reference_text: "~~~\n辛卯，重开北门。\n~~~\n",
                ..SOURCE
            },
        ] {
            assert!(engine
                .inspect_historical_note(changed, &plan(ANCHOR), &guarded)
                .is_err());
        }
    }

    #[test]
    fn enforces_author_protection_and_current_literal_metadata() {
        let engine = SkillEngine::with_builtins();
        let mut guard = ProofreadConfig::default();
        let review = engine
            .inspect_historical_note(SOURCE, &plan(ANCHOR), &guard)
            .unwrap();
        let anchor = SOURCE.manuscript.find(ANCHOR).unwrap();
        let mut protected = detect_protect_regions("~~~\nplaceholder\n~~~\n")[0];
        protected.start = anchor;
        protected.end = anchor + ANCHOR.len();
        guard.protect_regions.push(protected);
        assert!(engine
            .inspect_historical_note(SOURCE, &plan(ANCHOR), &guard)
            .is_err());
        for changed in [
            HistoricalNoteSource {
                reference_label: "Different edition",
                ..SOURCE
            },
            HistoricalNoteSource {
                annotation_note: "修改后的注释。",
                ..SOURCE
            },
            HistoricalNoteSource {
                reference_text: "旧版抄本\n辛卯，重开北门。\n",
                ..SOURCE
            },
        ] {
            assert!(engine
                .choose_historical_note(changed, &review, r#"{"candidate_id":"note-a"}"#)
                .is_err());
        }
        assert!(engine
            .choose_historical_note(
                SOURCE,
                &review,
                r#"{"candidate_id":"note-a","verified":true}"#
            )
            .is_err());
    }
}
