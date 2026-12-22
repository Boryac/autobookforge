//! Read-only reconciliation of an explicitly authored system panel with native Book IR.
use abf_ingest::structure::{heading_of, reconstruct_with_heading_policy, HeadingPolicy};
use abf_proofread::{detect_protect_regions, firewall::contains_html, ProofreadConfig};
use serde::{Deserialize, Serialize};

use crate::skill::SkillError;

pub const SYSTEM_PANEL_REVIEW_NAME: &str = "skill-system-panel";
pub const SYSTEM_PANEL_REVIEW_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE: usize = 128 * 1024;
const BASELINE: &str = "keep-baseline";

pub struct AuthoredSystemPanelPlan<'a> {
    pub candidate_id: &'a str,
    /// Zero-based final chapter index, like the Python panel manifest.
    pub chapter_index: usize,
    pub chapter_title: &'a str,
    pub title: &'a str,
    pub rows: &'a [&'a str],
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct SystemPanelLine {
    pub line: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub native_block_byte_start: usize,
    pub native_block_byte_end: usize,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct SystemPanelAudit {
    pub chapter_index: usize,
    pub title: SystemPanelLine,
    pub rows: Vec<SystemPanelLine>,
    pub shared_native_boundaries: usize,
}

pub struct SystemPanelReview<'a> {
    source: &'a str,
    candidate_id: String,
    audit: SystemPanelAudit,
}

impl SystemPanelReview<'_> {
    pub fn audit(&self) -> &SystemPanelAudit {
        &self.audit
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct SystemPanelSelection {
    pub candidate_id: String,
    pub audit_for_editor: Option<SystemPanelAudit>,
    pub source_edited: bool,
    pub formatting_applied: bool,
    pub attributes_inferred: bool,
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

fn literal(s: &str, limit: usize) -> bool {
    !s.is_empty()
        && s == s.trim()
        && s.chars().count() <= limit
        && !contains_html(s)
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    plan: &AuthoredSystemPanelPlan<'_>,
    author: &ProofreadConfig,
) -> Result<SystemPanelReview<'a>, SkillError> {
    if source.is_empty()
        || source.len() > MAX_SOURCE
        || source.contains('\0')
        || source.ends_with('\r')
        || source
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'\r' && w[1] != b'\n')
    {
        return Err(fail(
            "system panel needs a bounded exact UTF-8 LF/CRLF source",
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
        || !literal(plan.chapter_title, 90)
        || !literal(plan.title, 100)
        || !(1..=8).contains(&plan.rows.len())
        || plan.rows.iter().any(|row| !literal(row, 320))
    {
        return Err(fail(
            "system panel needs an exact chapter, panel title and one to eight full rows",
        ));
    }
    if author.protect_regions.len() > 64
        || author
            .protect_regions
            .iter()
            .any(|p| p.start >= p.end || source.get(p.start..p.end).is_none())
    {
        return Err(fail(
            "system panel author protection has invalid or oversized ranges",
        ));
    }

    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom = source.len() - text.len();
    let (book, _) =
        reconstruct_with_heading_policy(text, Default::default(), HeadingPolicy::Legacy)
            .map_err(|_| fail("system panel native ingest rejected the source"))?;
    let chapter = book
        .chapters
        .get(plan.chapter_index)
        .filter(|chapter| chapter.title == plan.chapter_title)
        .ok_or_else(|| {
            fail("system panel did not match the exact native chapter index and title")
        })?;
    let chapter_span = chapter
        .span
        .ok_or_else(|| fail("system panel chapter has no native span"))?;
    let (heading, body) = chapter
        .blocks
        .split_first()
        .ok_or_else(|| fail("system panel chapter requires an explicit heading and body"))?;
    let heading_span = heading
        .span
        .filter(|span| span.start == chapter_span.start)
        .ok_or_else(|| fail("system panel chapter has no explicit heading source span"))?;
    if text
        .get(heading_span.start..heading_span.end)
        .and_then(heading_of)
        .is_none()
        || body.is_empty()
    {
        return Err(fail(
            "system panel requires an explicit, nonempty native chapter",
        ));
    }

    let mut offset = 0;
    let mut body_lines = Vec::new();
    for (idx, raw) in text.split_inclusive('\n').enumerate() {
        if idx == 12_000 {
            return Err(fail("system panel physical line budget exceeded"));
        }
        let start = offset;
        offset += raw.len();
        let row = raw.trim_end_matches(['\r', '\n']);
        let end = start + row.len();
        if start >= heading_span.end && end <= chapter_span.end && !row.trim().is_empty() {
            body_lines.push((idx + 1, start, end, row));
        }
    }
    let mut matched = body_lines.windows(1 + plan.rows.len()).filter(|run| {
        run[0].3 == plan.title
            && run[1..]
                .iter()
                .map(|row| row.3)
                .eq(plan.rows.iter().copied())
    });
    let run = matched
        .next()
        .ok_or_else(|| fail("system panel full literal run not found"))?;
    if matched.next().is_some() {
        return Err(fail("system panel full literal run is ambiguous"));
    }
    let start = run[0].1;
    let end = run[run.len() - 1].2;
    if detect_protect_regions(text)
        .iter()
        .any(|p| p.start < end && start < p.end)
        || author
            .protect_regions
            .iter()
            .any(|p| p.start < end + bom && start + bom < p.end)
    {
        return Err(fail(
            "system panel overlaps native literal or author-protected source",
        ));
    }
    let locations: Vec<_> = run
        .iter()
        .map(|&(line, start, end, row)| {
            if row.starts_with('#') || heading_of(row).is_some() {
                return Err(fail("system panel includes structural heading text"));
            }
            let span = body
                .iter()
                .filter_map(|block| block.span)
                .find(|span| span.start <= start && end <= span.end)
                .ok_or_else(|| fail("system panel row is outside a complete native body span"))?;
            Ok(SystemPanelLine {
                line,
                byte_start: start + bom,
                byte_end: end + bom,
                native_block_byte_start: span.start + bom,
                native_block_byte_end: span.end + bom,
            })
        })
        .collect::<Result<_, SkillError>>()?;
    let shared_native_boundaries = locations
        .windows(2)
        .filter(|window| {
            window[0].native_block_byte_start == window[1].native_block_byte_start
                && window[0].native_block_byte_end == window[1].native_block_byte_end
        })
        .count();
    Ok(SystemPanelReview {
        source,
        candidate_id: id.into(),
        audit: SystemPanelAudit {
            chapter_index: plan.chapter_index,
            title: locations[0].clone(),
            rows: locations[1..].to_vec(),
            shared_native_boundaries,
        },
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &SystemPanelReview<'_>,
    choice_json: &str,
) -> Result<SystemPanelSelection, SkillError> {
    if current_source != review.source || choice_json.len() > 1024 {
        return Err(fail("system panel exact source or choice bounds changed"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| fail("system panel review only accepts an exact candidate id"))?;
    let audit_for_editor = if choice.candidate_id == BASELINE {
        None
    } else if choice.candidate_id == review.candidate_id {
        Some(review.audit.clone())
    } else {
        return Err(fail(
            "system panel review choice is not in the author-approved pair",
        ));
    };
    Ok(SystemPanelSelection {
        candidate_id: choice.candidate_id,
        audit_for_editor,
        source_edited: false,
        formatting_applied: false,
        attributes_inferred: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const RAW: &str = "\u{feff}第一章 明灯\r\n\r\n她说：“【系统】不是面板。”\r\n\r\n【系统】观察记录\r\n\r\n状态：3/10\r\n信标：东门 & 北窗\r\n\r\n后文。\r\n\r\n第二章 屋外\r\n从这里开始。\r\n";
    const ROWS: &[&str] = &["状态：3/10", "信标：东门 & 北窗"];

    fn plan<'a>(rows: &'a [&'a str]) -> AuthoredSystemPanelPlan<'a> {
        AuthoredSystemPanelPlan {
            candidate_id: "observations",
            chapter_index: 0,
            chapter_title: "第一章 明灯",
            title: "【系统】观察记录",
            rows,
        }
    }

    #[test]
    fn matches_exact_authored_rows_and_real_native_fold_with_original_coordinates() {
        let engine = SkillEngine::with_builtins();
        let review = engine
            .inspect_system_panel(RAW, &plan(ROWS), &ProofreadConfig::default())
            .unwrap();
        let audit = review.audit();
        assert_eq!(audit.title.line, 5);
        assert_eq!(
            &RAW[audit.title.byte_start..audit.title.byte_end],
            "【系统】观察记录"
        );
        assert_eq!(audit.rows.len(), ROWS.len());
        for (location, row) in audit.rows.iter().zip(ROWS) {
            assert_eq!(&RAW[location.byte_start..location.byte_end], *row);
            assert!(location.native_block_byte_start <= location.byte_start);
            assert!(location.byte_end <= location.native_block_byte_end);
        }
        assert_eq!(audit.shared_native_boundaries, 1);
        let exact = engine
            .choose_system_panel(RAW, &review, r#"{"candidate_id":"observations"}"#)
            .unwrap();
        assert_eq!(exact.audit_for_editor.as_ref(), Some(audit));
        assert!(
            !exact.source_edited
                && !exact.formatting_applied
                && !exact.attributes_inferred
                && !exact.publication_approved
        );
        let baseline = engine
            .choose_system_panel(RAW, &review, r#"{"candidate_id":"keep-baseline"}"#)
            .unwrap();
        assert!(baseline.audit_for_editor.is_none());
        assert!(engine
            .apply(
                SYSTEM_PANEL_REVIEW_NAME,
                r#"{"candidate_id":"observations"}"#
            )
            .is_err());
    }

    #[test]
    fn rejects_stale_full_rows_wrong_chapter_and_protected_regions() {
        let engine = SkillEngine::with_builtins();
        let default = ProofreadConfig::default();
        let review = engine
            .inspect_system_panel(RAW, &plan(ROWS), &default)
            .unwrap();
        let changed = RAW.replace("3/10", "4/10");
        assert!(engine
            .choose_system_panel(&changed, &review, r#"{"candidate_id":"observations"}"#)
            .is_err());
        assert!(engine
            .choose_system_panel(
                RAW,
                &review,
                r#"{"candidate_id":"observations","stats":[]}"#
            )
            .is_err());
        assert!(engine
            .choose_system_panel(RAW, &review, r#"{"candidate_id":"unbound"}"#)
            .is_err());
        assert!(engine
            .inspect_system_panel(&changed, &plan(ROWS), &default)
            .is_err());
        assert!(engine
            .inspect_system_panel(
                RAW,
                &AuthoredSystemPanelPlan {
                    chapter_index: 1,
                    ..plan(ROWS)
                },
                &default
            )
            .is_err());
        let start = RAW.find("3/10").unwrap();
        let mut protected = default;
        let mut span = detect_protect_regions("~~~\nplaceholder\n~~~\n")[0];
        span.start = start;
        span.end = start + 4;
        protected.protect_regions.push(span);
        assert!(engine
            .inspect_system_panel(RAW, &plan(ROWS), &protected)
            .is_err());
    }

    #[test]
    fn refuses_ambiguous_runs_and_fenced_lookalikes() {
        let block = "【系统】观察记录\n\n状态：3/10\n信标：东门 & 北窗";
        let duplicate = format!("第一章 明灯\n\n{block}\n\n{block}\n");
        let fenced = format!("第一章 明灯\n\n~~~\n{block}\n~~~\n");
        let engine = SkillEngine::with_builtins();
        assert!(engine
            .inspect_system_panel(&duplicate, &plan(ROWS), &ProofreadConfig::default())
            .is_err());
        assert!(engine
            .inspect_system_panel(&fenced, &plan(ROWS), &ProofreadConfig::default())
            .is_err());
    }
}
