//! Compare two author-supplied manuscript snapshots without inferring text or applying patches.
use std::ops::Range;

use abf_proofread::{detect_protect_regions, firewall::contains_html};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const RESTORATION_REVIEW_NAME: &str = "skill-de-censorship";
pub const RESTORATION_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE_BYTES: usize = 512 * 1024;
const MAX_SOURCE_LINES: usize = 12_000;
const MAX_CANDIDATES: usize = 8;
const MAX_CONTEXT_BYTES: usize = 256;
const MAX_READING_BYTES: usize = 256;
const MAX_PROTECTED: usize = 64;
const MAX_CHOICE_BYTES: usize = 1024;
const BASELINE: &str = "keep-baseline";

/// The caller supplies original UTF-8 text and optional author-protected byte ranges.
#[derive(Clone, Copy)]
pub struct RestorationSource<'a> {
    pub text: &'a str,
    pub protected: &'a [Range<usize>],
}

impl<'a> From<&'a str> for RestorationSource<'a> {
    fn from(text: &'a str) -> Self {
        Self {
            text,
            protected: &[],
        }
    }
}

/// One explicit plan row; line numbers are physical and one-based.
pub struct RestorationAnchor<'a> {
    pub id: &'a str,
    pub source_line: usize,
    pub reference_line: usize,
    pub left: &'a str,
    pub before: &'a str,
    pub reference_text: &'a str,
    pub right: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestorationLocation {
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestorationCandidate {
    pub candidate_id: String,
    pub source: RestorationLocation,
    pub reference: RestorationLocation,
}

/// Verified locations and privately retained immutable borrows of both sources.
pub struct RestorationReview<'a> {
    source: &'a str,
    reference: &'a str,
    candidates: Vec<RestorationCandidate>,
}

impl RestorationReview<'_> {
    pub fn candidates(&self) -> &[RestorationCandidate] {
        &self.candidates
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RestorationDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestorationSelection {
    pub candidate_id: String,
    pub disposition: RestorationDisposition,
    pub selected: Option<RestorationCandidate>,
    pub source_edited: bool,
    pub author_replacement_approved: bool,
    pub reference_authenticity_verified: bool,
    pub publication_approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactChoice {
    candidate_id: String,
}

fn fail(reason: &str) -> SkillError {
    SkillError::Schema(reason.into())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id != BASELINE
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_literal(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes && !contains_html(text)
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

struct Rows<'a> {
    lines: Vec<(usize, &'a str)>,
    protected: Vec<Range<usize>>,
}

fn prepare(source: RestorationSource<'_>) -> Result<Rows<'_>, SkillError> {
    let text = source.text;
    if text.is_empty()
        || text.len() > MAX_SOURCE_BYTES
        || text.contains('\0')
        || text
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || text.ends_with('\r')
    {
        return Err(fail(
            "reference restoration requires bounded UTF-8 LF/CRLF source text",
        ));
    }
    if source.protected.len() > MAX_PROTECTED
        || source
            .protected
            .iter()
            .any(|span| span.start >= span.end || text.get(span.clone()).is_none())
    {
        return Err(fail("invalid author-protected restoration range"));
    }
    let mut lines = Vec::new();
    let mut offset = 0;
    for chunk in text.split_inclusive('\n') {
        if lines.len() == MAX_SOURCE_LINES {
            return Err(fail("reference restoration physical-line limit exceeded"));
        }
        lines.push((offset, chunk.trim_end_matches(['\r', '\n'])));
        offset += chunk.len();
    }
    let mut protected: Vec<_> = detect_protect_regions(text)
        .into_iter()
        .map(|span| span.start..span.end)
        .collect();
    protected.extend_from_slice(source.protected);
    Ok(Rows { lines, protected })
}

fn locate(
    rows: &Rows<'_>,
    line: usize,
    left: &str,
    value: &str,
    right: &str,
) -> Result<RestorationLocation, SkillError> {
    let Some((offset, row)) = line.checked_sub(1).and_then(|i| rows.lines.get(i)).copied() else {
        return Err(fail(
            "restoration anchor does not identify an exact physical line",
        ));
    };
    let context = format!("{left}{value}{right}");
    let start = row
        .find(&context)
        .ok_or_else(|| fail("restoration context was not found"))?;
    let first_char_width = context.chars().next().unwrap().len_utf8();
    if row[start + first_char_width..].contains(&context) {
        return Err(fail(
            "restoration context matched more than once on its selected line",
        ));
    }
    let start_in_source = offset + start;
    let end_in_source = start_in_source + context.len();
    if rows
        .protected
        .iter()
        .any(|region| region.start < end_in_source && start_in_source < region.end)
    {
        return Err(fail(
            "restoration context overlaps a protected source or reference range",
        ));
    }
    if contains_html(row) {
        return Err(fail("restoration context is in an HTML-like row"));
    }
    let byte_start = start_in_source + left.len();
    Ok(RestorationLocation {
        line,
        byte_start,
        byte_end: byte_start + value.len(),
    })
}

pub(crate) fn inspect<'a>(
    source: RestorationSource<'a>,
    reference: RestorationSource<'a>,
    plan: &[RestorationAnchor<'_>],
) -> Result<RestorationReview<'a>, SkillError> {
    if plan.is_empty() || plan.len() > MAX_CANDIDATES {
        return Err(fail(
            "choose one to eight author-supplied exact restoration anchors",
        ));
    }
    let source_rows = prepare(source)?;
    let ref_rows = prepare(reference)?;
    let mut candidates: Vec<RestorationCandidate> = Vec::new();
    for item in plan {
        if !valid_id(item.id)
            || candidates
                .iter()
                .any(|candidate| candidate.candidate_id == item.id)
            || !valid_literal(item.left, MAX_CONTEXT_BYTES)
            || !valid_literal(item.right, MAX_CONTEXT_BYTES)
            || !valid_literal(item.before, MAX_READING_BYTES)
            || !valid_literal(item.reference_text, MAX_READING_BYTES)
            || item.before == item.reference_text
        {
            return Err(fail(
                "restoration anchors require unique IDs and distinct bounded literal readings",
            ));
        }
        let current = locate(
            &source_rows,
            item.source_line,
            item.left,
            item.before,
            item.right,
        )?;
        let original = locate(
            &ref_rows,
            item.reference_line,
            item.left,
            item.reference_text,
            item.right,
        )?;
        if candidates.iter().any(|row| {
            row.source.byte_start < current.byte_end && current.byte_start < row.source.byte_end
        }) {
            return Err(fail("restoration source readings overlap"));
        }
        candidates.push(RestorationCandidate {
            candidate_id: item.id.into(),
            source: current,
            reference: original,
        });
    }
    Ok(RestorationReview {
        source: source.text,
        reference: reference.text,
        candidates,
    })
}

pub(crate) fn select(
    current_source: &str,
    current_reference: &str,
    review: &RestorationReview<'_>,
    choice_json: &str,
) -> Result<RestorationSelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes()
        || current_reference.as_bytes() != review.reference.as_bytes()
    {
        return Err(fail(
            "restoration source or reference no longer matches exact bytes",
        ));
    }
    if choice_json.len() > MAX_CHOICE_BYTES {
        return Err(fail("restoration choice exceeds the byte limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({"candidate_id": &choice.candidate_id})).map_err(SkillError::Firewall)?;
    let (disposition, selected) = if choice.candidate_id == BASELINE {
        (RestorationDisposition::BaselineRetained, None)
    } else {
        let found = review
            .candidates
            .iter()
            .find(|row| row.candidate_id == choice.candidate_id)
            .ok_or_else(|| fail("restoration choice not in the exact author-confirmed plan"))?;
        (
            RestorationDisposition::EditorReviewRequired,
            Some(found.clone()),
        )
    };
    Ok(RestorationSelection {
        candidate_id: choice.candidate_id,
        disposition,
        selected,
        source_edited: false,
        author_replacement_approved: false,
        reference_authenticity_verified: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const SOURCE: &str = "\u{feff}原稿卷首。\r\n沿着□□岸边走。\r\n第三行。\r\n";
    const REFERENCE: &str = "原看本卷首。\n另一条异文。\n沿着河流岸边走。\n";
    const BASELINE_FIXTURE: &str =
        include_str!("../../../skills/examples/skill-de-censorship/fixtures/keep-baseline.json");

    fn anchor() -> RestorationAnchor<'static> {
        RestorationAnchor {
            id: "line-2a",
            source_line: 2,
            reference_line: 3,
            left: "沿着",
            before: "□□",
            reference_text: "河流",
            right: "岸边",
        }
    }

    #[test]
    fn native_engine_pins_literal_utf8_ranges_in_both_snapshots_and_emits_no_approval() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine
                .find(RESTORATION_REVIEW_NAME)
                .unwrap()
                .manifest
                .output_schema,
            RESTORATION_REVIEW_SCHEMA
        );
        let review = engine
            .inspect_restoration(SOURCE.into(), REFERENCE.into(), &[anchor()])
            .unwrap();
        let row = &review.candidates()[0];
        assert_eq!(row.source.line, 2);
        assert_eq!(row.reference.line, 3);
        assert_eq!(&SOURCE[row.source.byte_start..row.source.byte_end], "□□");
        assert_eq!(
            &REFERENCE[row.reference.byte_start..row.reference.byte_end],
            "河流"
        );
        assert_eq!(row.source.byte_start, SOURCE.find("□□").unwrap());
        let result = engine
            .choose_restoration(SOURCE, REFERENCE, &review, r#"{"candidate_id":"line-2a"}"#)
            .unwrap();
        assert_eq!(
            result.disposition,
            RestorationDisposition::EditorReviewRequired
        );
        assert_eq!(result.selected.as_ref(), Some(row));
        assert!(
            !result.source_edited
                && !result.author_replacement_approved
                && !result.reference_authenticity_verified
                && !result.publication_approved
        );
        let receipt = serde_json::to_string(&result).unwrap();
        assert!(!receipt.contains("□□") && !receipt.contains("河流"));
        let baseline = engine
            .choose_restoration(SOURCE, REFERENCE, &review, BASELINE_FIXTURE)
            .unwrap();
        assert_eq!(
            baseline.disposition,
            RestorationDisposition::BaselineRetained
        );
        assert!(baseline.selected.is_none());
        assert!(engine
            .apply(RESTORATION_REVIEW_NAME, BASELINE_FIXTURE)
            .is_err());
        assert!(engine
            .choose_restoration(
                &SOURCE.replace("\r\n", "\n"),
                REFERENCE,
                &review,
                BASELINE_FIXTURE
            )
            .is_err());
        assert!(engine
            .choose_restoration(
                SOURCE,
                &format!("{REFERENCE}续页。"),
                &review,
                BASELINE_FIXTURE
            )
            .is_err());
    }

    #[test]
    fn holds_ambiguous_protected_malformed_and_unlisted_reference_requests() {
        let engine = SkillEngine::with_builtins();
        let duplicate_reference =
            REFERENCE.replace("沿着河流岸边走。", "沿着河流岸边沿着河流岸边。");
        assert!(engine
            .inspect_restoration(
                SOURCE.into(),
                duplicate_reference.as_str().into(),
                &[anchor()]
            )
            .is_err());
        let changed = REFERENCE.replace("岸边", "河畔");
        assert!(engine
            .inspect_restoration(SOURCE.into(), changed.as_str().into(), &[anchor()])
            .is_err());
        let protected = SOURCE.find("□□").unwrap();
        let range = [protected..protected + "□□".len()];
        assert!(engine
            .inspect_restoration(
                RestorationSource {
                    text: SOURCE,
                    protected: &range
                },
                REFERENCE.into(),
                &[anchor()]
            )
            .is_err());
        let ref_code = "```text\n代码备注\n沿着河流岸边走。\n```";
        assert!(engine
            .inspect_restoration(SOURCE.into(), ref_code.into(), &[anchor()])
            .is_err());
        let html = REFERENCE.replace("沿着", "<script>沿着");
        assert!(engine
            .inspect_restoration(SOURCE.into(), html.as_str().into(), &[anchor()])
            .is_err());
        assert!(engine
            .inspect_restoration(SOURCE.into(), REFERENCE.into(), &[anchor(), anchor()])
            .is_err());
        assert!(engine
            .inspect_restoration(
                SOURCE.into(),
                REFERENCE.into(),
                &[
                    RestorationAnchor {
                        id: "other",
                        ..anchor()
                    },
                    anchor(),
                ]
            )
            .is_err());
        assert!(engine
            .inspect_restoration(
                SOURCE.into(),
                REFERENCE.into(),
                &[RestorationAnchor {
                    source_line: 0,
                    ..anchor()
                },]
            )
            .is_err());
        let review = engine
            .inspect_restoration(SOURCE.into(), REFERENCE.into(), &[anchor()])
            .unwrap();
        for invalid in [
            r#"{"candidate_id":"new-reading"}"#,
            r#"{"candidate_id":"line-2a","replacement":"湖水"}"#,
            r#"{"candidate_id":"line-2a","candidate_id":"line-2a"}"#,
        ] {
            assert!(engine
                .choose_restoration(SOURCE, REFERENCE, &review, invalid)
                .is_err());
        }
    }

    #[test]
    fn checks_overlapping_context_matches_and_input_caps() {
        let engine = SkillEngine::with_builtins();
        let overlap = RestorationAnchor {
            id: "a",
            source_line: 1,
            reference_line: 1,
            left: "甲",
            before: "甲",
            reference_text: "乙",
            right: "甲",
        };
        assert!(engine
            .inspect_restoration("甲甲甲甲".into(), "甲乙甲".into(), &[overlap])
            .is_err());
        assert!(engine
            .inspect_restoration("".into(), REFERENCE.into(), &[anchor()])
            .is_err());
        assert!(engine
            .inspect_restoration(
                ("甲".repeat(MAX_SOURCE_BYTES)).as_str().into(),
                REFERENCE.into(),
                &[anchor()]
            )
            .is_err());
        assert!(engine
            .inspect_restoration(SOURCE.into(), REFERENCE.into(), &[])
            .is_err());
    }
}
