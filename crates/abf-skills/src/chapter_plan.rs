//! Source-bound verification of an author-declared chapter plan against native ingest.
use abf_ingest::structure::{reconstruct_with_heading_policy, HeadingPolicy};
use abf_proofread::detect_protect_regions;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

use crate::schema::firewall_check;
use crate::skill::SkillError;

pub const CHAPTER_PLAN_NAME: &str = "skill-semantic-chapter";
pub const CHAPTER_PLAN_SCHEMA: &str = "author-structure-choice-v1";
const MAX_SOURCE_BYTES: usize = 512 * 1024;
const MAX_PHYSICAL_LINES: usize = 12_000;
const MAX_CHAPTERS: usize = 128;
const MAX_TITLE_BYTES: usize = 320;
const MAX_CHOICE_BYTES: usize = 1024;
const BASELINE: &str = "keep-baseline";

/// Caller must choose the same explicit policy as the intended native intake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterPlanPolicy {
    LegacyText,
    MarkdownAtxHierarchy,
}

/// Literal heading text excludes only the UTF-8 BOM and physical line ending.
pub struct ChapterHeadingAnchor<'a> {
    pub line: usize,
    pub original: &'a str,
    pub expected_title: &'a str,
}

pub struct AuthoredChapterPlan<'a> {
    pub candidate_id: &'a str,
    pub policy: ChapterPlanPolicy,
    pub headings: &'a [ChapterHeadingAnchor<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifiedChapterLocation {
    pub chapter_ordinal: usize,
    pub heading_line: usize,
    pub heading_byte_start: usize,
    pub heading_byte_end: usize,
    pub chapter_byte_start: usize,
    pub chapter_byte_end: usize,
    pub native_block_count: usize,
}

/// Only the read-only locations are public. The exact source borrow stays private.
pub struct ChapterPlanReview<'a> {
    source: &'a str,
    plan_id: String,
    policy: ChapterPlanPolicy,
    chapters: Vec<VerifiedChapterLocation>,
}

impl ChapterPlanReview<'_> {
    pub fn chapters(&self) -> &[VerifiedChapterLocation] {
        &self.chapters
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterPlanDisposition {
    BaselineRetained,
    EditorReviewRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChapterPlanSelection {
    pub candidate_id: String,
    pub disposition: ChapterPlanDisposition,
    pub policy: ChapterPlanPolicy,
    pub chapters: Vec<VerifiedChapterLocation>,
    pub source_edited: bool,
    pub plan_applied: bool,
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
        && id != BASELINE
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn single_line_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.len() <= MAX_TITLE_BYTES
        && !title
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{FEFF}'))
}

pub(crate) fn inspect<'a>(
    source: &'a str,
    plan: &AuthoredChapterPlan<'_>,
) -> Result<ChapterPlanReview<'a>, SkillError> {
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
            "chapter plan requires bounded UTF-8 LF/CRLF manuscript",
        ));
    }
    if !valid_id(plan.candidate_id) || !(2..=MAX_CHAPTERS).contains(&plan.headings.len()) {
        return Err(fail(
            "declare one exact plan ID and 2–128 complete chapter headings",
        ));
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom_bytes = source.len() - text.len();
    let mut lines = Vec::new();
    let mut offset = 0;
    for chunk in text.split_inclusive('\n') {
        if lines.len() == MAX_PHYSICAL_LINES {
            return Err(fail("chapter plan physical-line limit exceeded"));
        }
        let line = chunk.trim_end_matches(['\r', '\n']);
        lines.push((offset, line));
        offset += chunk.len();
    }
    let protected = detect_protect_regions(text);
    let mut unique = HashSet::new();
    let mut previous = 0;
    for anchor in plan.headings {
        if anchor.line <= previous
            || (previous == 0 && anchor.line != 1)
            || !single_line_title(anchor.original)
            || !single_line_title(anchor.expected_title)
            || !unique.insert(anchor.original)
        {
            return Err(fail("chapter plan headings must be unique exact ordered physical rows starting at line one"));
        }
        let Some((start, literal)) = lines.get(anchor.line - 1).copied() else {
            return Err(fail("chapter plan refers to a missing physical row"));
        };
        if literal != anchor.original {
            return Err(fail(
                "chapter plan raw heading text no longer matches exactly",
            ));
        }
        if protected
            .iter()
            .any(|span| span.start < start + literal.len() && start < span.end)
        {
            return Err(fail("chapter heading overlaps native protected material"));
        }
        previous = anchor.line;
    }

    let policy = match plan.policy {
        ChapterPlanPolicy::LegacyText => HeadingPolicy::Legacy,
        ChapterPlanPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
    };
    let (book, _) = reconstruct_with_heading_policy(text, Default::default(), policy)
        .map_err(|_| fail("native ingest rejected the declared chapter policy"))?;
    if book.chapters.len() != plan.headings.len() {
        return Err(fail(
            "native ingest chapter count differs from the complete author plan",
        ));
    }

    let mut chapters = Vec::new();
    for (index, (anchor, chapter)) in plan.headings.iter().zip(book.chapters.iter()).enumerate() {
        let (start, literal) = lines[anchor.line - 1];
        let heading_end = start + literal.len();
        let end = plan
            .headings
            .get(index + 1)
            .map_or(text.len(), |next| lines[next.line - 1].0);
        let Some(span) = chapter.span else {
            return Err(fail("native chapter has no source range"));
        };
        if chapter.title != anchor.expected_title
            || span.start != start
            || span.end != end
            || chapter.blocks.len() < 2
        {
            return Err(fail(
                "native chapter title or exact nonempty extent differs from the author plan",
            ));
        }
        let (heading, body) = chapter.blocks.split_first().unwrap();
        let Some(heading_span) = heading.span else {
            return Err(fail("native chapter heading has no source range"));
        };
        if heading.text != anchor.expected_title
            || heading_span.start != start
            || heading_span.end != heading_end
        {
            return Err(fail(
                "native heading literal span differs from the author plan",
            ));
        }
        let mut last = heading_end;
        for block in body {
            let Some(block_span) = block.span else {
                return Err(fail("native body contains an unbound block"));
            };
            if block_span.start < last
                || block_span.end <= block_span.start
                || block_span.end > end
                || text
                    .get(last..block_span.start)
                    .is_none_or(|gap| !gap.trim().is_empty())
                || text.get(block_span.start..block_span.end).is_none()
            {
                return Err(fail(
                    "native body source spans overlap, omit content or leave the declared chapter",
                ));
            }
            last = block_span.end;
        }
        if text.get(last..end).is_none_or(|gap| !gap.trim().is_empty()) {
            return Err(fail(
                "native chapter did not account for all nonblank body source",
            ));
        }
        chapters.push(VerifiedChapterLocation {
            chapter_ordinal: index + 1,
            heading_line: anchor.line,
            heading_byte_start: start + bom_bytes,
            heading_byte_end: heading_end + bom_bytes,
            chapter_byte_start: start + bom_bytes,
            chapter_byte_end: end + bom_bytes,
            native_block_count: chapter.blocks.len(),
        });
    }
    Ok(ChapterPlanReview {
        source,
        plan_id: plan.candidate_id.into(),
        policy: plan.policy,
        chapters,
    })
}

pub(crate) fn select(
    current_source: &str,
    review: &ChapterPlanReview<'_>,
    choice_json: &str,
) -> Result<ChapterPlanSelection, SkillError> {
    if current_source.as_bytes() != review.source.as_bytes() {
        return Err(fail(
            "chapter-plan review source no longer matches exact bytes",
        ));
    }
    if choice_json.len() > MAX_CHOICE_BYTES {
        return Err(fail("chapter-plan choice exceeds the byte limit"));
    }
    let choice: ExactChoice = serde_json::from_str(choice_json)
        .map_err(|_| SkillError::Json("expected one exact candidate_id".into()))?;
    firewall_check(&json!({"candidate_id": &choice.candidate_id})).map_err(SkillError::Firewall)?;
    let (disposition, chapters) = match choice.candidate_id.as_str() {
        BASELINE => (ChapterPlanDisposition::BaselineRetained, Vec::new()),
        id if id == review.plan_id => (
            ChapterPlanDisposition::EditorReviewRequired,
            review.chapters.clone(),
        ),
        _ => {
            return Err(fail(
                "chapter-plan choice does not match the exact verified author plan",
            ))
        }
    };
    Ok(ChapterPlanSelection {
        candidate_id: choice.candidate_id,
        disposition,
        policy: review.policy,
        chapters,
        source_edited: false,
        plan_applied: false,
        publication_approved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillEngine;

    const MANUSCRIPT: &str = concat!(
        "\u{feff}第一章 河岸\r\n连续正文在此硬\r\n折行。\r\n\r\n",
        "~~~text\r\n第二章 只是代码示例\r\ncode sample\r\n~~~\r\n",
        "第二章 水门\r\n保留作者原话。"
    );
    const BASELINE_FIXTURE: &str =
        include_str!("../../../skills/examples/skill-semantic-chapter/fixtures/keep-baseline.json");

    fn txt_plan() -> [ChapterHeadingAnchor<'static>; 2] {
        [
            ChapterHeadingAnchor {
                line: 1,
                original: "第一章 河岸",
                expected_title: "第一章 河岸",
            },
            ChapterHeadingAnchor {
                line: 9,
                original: "第二章 水门",
                expected_title: "第二章 水门",
            },
        ]
    }

    #[test]
    fn exact_native_txt_spans_include_bom_offset_and_protect_fenced_body_headings() {
        let engine = SkillEngine::with_builtins();
        assert_eq!(
            engine
                .find(CHAPTER_PLAN_NAME)
                .unwrap()
                .manifest
                .output_schema,
            CHAPTER_PLAN_SCHEMA
        );
        let review = engine
            .inspect_chapter_plan(
                MANUSCRIPT,
                &AuthoredChapterPlan {
                    candidate_id: "review-plan",
                    policy: ChapterPlanPolicy::LegacyText,
                    headings: &txt_plan(),
                },
            )
            .unwrap();
        let [first, second] = review.chapters() else {
            panic!("expected the two confirmed chapters")
        };
        assert_eq!(first.heading_byte_start, 3);
        assert_eq!(
            &MANUSCRIPT[first.heading_byte_start..first.heading_byte_end],
            "第一章 河岸"
        );
        assert_eq!(first.chapter_byte_end, second.chapter_byte_start);
        assert_eq!(first.native_block_count, 3); // Heading, joined prose, literal fenced region.
        assert_eq!(second.heading_line, 9);
        assert_eq!(
            &MANUSCRIPT[second.heading_byte_start..second.heading_byte_end],
            "第二章 水门"
        );
        assert_eq!(second.chapter_byte_end, MANUSCRIPT.len());
        let result = engine
            .choose_chapter_plan(MANUSCRIPT, &review, r#"{"candidate_id":"review-plan"}"#)
            .unwrap();
        assert_eq!(
            result.disposition,
            ChapterPlanDisposition::EditorReviewRequired
        );
        assert_eq!(result.chapters, review.chapters());
        assert!(!result.source_edited && !result.plan_applied && !result.publication_approved);
        assert!(!serde_json::to_string(&result).unwrap().contains("河岸"));
        assert!(engine
            .choose_chapter_plan(MANUSCRIPT, &review, BASELINE_FIXTURE)
            .unwrap()
            .chapters
            .is_empty());
        assert!(engine.apply(CHAPTER_PLAN_NAME, BASELINE_FIXTURE).is_err());
        assert!(engine
            .choose_chapter_plan(&MANUSCRIPT.replace("\r\n", "\n"), &review, BASELINE_FIXTURE)
            .is_err());
        for invalid in [
            r#"{"candidate_id":"invented"}"#,
            r#"{"candidate_id":"review-plan","title":"changed"}"#,
            r#"{"candidate_id":"review-plan","candidate_id":"review-plan"}"#,
        ] {
            assert!(engine
                .choose_chapter_plan(MANUSCRIPT, &review, invalid)
                .is_err());
        }
    }

    #[test]
    fn native_atx_policy_keeps_nested_headings_inside_explicit_top_level_chapters() {
        let engine = SkillEngine::with_builtins();
        let source = "# 开篇\n## 上段\n几句原稿。\n### 旁注\n旁注正文。\n# 末页\n末页正文。";
        let headings = [
            ChapterHeadingAnchor {
                line: 1,
                original: "# 开篇",
                expected_title: "开篇",
            },
            ChapterHeadingAnchor {
                line: 6,
                original: "# 末页",
                expected_title: "末页",
            },
        ];
        let plan = AuthoredChapterPlan {
            candidate_id: "authored-atx",
            policy: ChapterPlanPolicy::MarkdownAtxHierarchy,
            headings: &headings,
        };
        let review = engine.inspect_chapter_plan(source, &plan).unwrap();
        assert_eq!(review.chapters()[0].native_block_count, 5);
        assert_eq!(
            review.chapters()[1].heading_byte_start,
            source.find("# 末页").unwrap()
        );
        assert!(engine
            .inspect_chapter_plan(
                source,
                &AuthoredChapterPlan {
                    policy: ChapterPlanPolicy::LegacyText,
                    ..plan
                }
            )
            .is_err());
    }

    #[test]
    fn altered_missing_protected_and_empty_source_chapters_are_held() {
        let engine = SkillEngine::with_builtins();
        let verify = |source: &str, headings: &[ChapterHeadingAnchor<'_>]| {
            engine
                .inspect_chapter_plan(
                    source,
                    &AuthoredChapterPlan {
                        candidate_id: "review-plan",
                        policy: ChapterPlanPolicy::LegacyText,
                        headings,
                    },
                )
                .is_ok()
        };
        assert!(!verify(
            MANUSCRIPT,
            &[
                ChapterHeadingAnchor {
                    line: 1,
                    original: "第一章 河岸",
                    expected_title: "第一章 另拟题目"
                },
                ChapterHeadingAnchor {
                    line: 9,
                    original: "第二章 水门",
                    expected_title: "第二章 水门"
                },
            ]
        ));
        assert!(!verify(
            MANUSCRIPT,
            &[
                ChapterHeadingAnchor {
                    line: 1,
                    original: "第一章 河岸",
                    expected_title: "第一章 河岸"
                },
                ChapterHeadingAnchor {
                    line: 6,
                    original: "第二章 只是代码示例",
                    expected_title: "第二章 只是代码示例"
                },
            ]
        ));
        let unplanned = format!("{MANUSCRIPT}\n第三章 附出\n仍属于原稿。");
        assert!(!verify(&unplanned, &txt_plan()));
        let short = "第一章 河岸\n第二章 水门\n实际正文。";
        assert!(!verify(
            short,
            &[
                ChapterHeadingAnchor {
                    line: 1,
                    original: "第一章 河岸",
                    expected_title: "第一章 河岸"
                },
                ChapterHeadingAnchor {
                    line: 2,
                    original: "第二章 水门",
                    expected_title: "第二章 水门"
                },
            ]
        ));
        assert!(!verify(&"甲".repeat(MAX_SOURCE_BYTES), &txt_plan()));
    }
}
