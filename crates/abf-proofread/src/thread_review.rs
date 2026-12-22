//! Exact author-declared setup/payoff reconciliation, not narrative inference.
use std::collections::{HashMap, HashSet};

use abf_ir::{content_fingerprint, text_fingerprint, AuthorSource, BlockKind, Book, Chapter, Span};
use serde::{Deserialize, Serialize};

use crate::{chapter_review::heading_matches, detect_protect_regions};

pub const THREAD_REVIEW_SCHEMA: &str = "autobookforge.authored-story-threads.v1";
const MAX_SOURCE: usize = 4 * 1024 * 1024;
const MAX_SIDECAR: usize = 32 * 1024;
const MAX_CHAPTERS: usize = 1024;
const MAX_BLOCKS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ThreadReviewError {
    #[error("Story review input or chapter exceeds its budget.")]
    OutsideBudget,
    #[error("Story review requires a bounded exact author sidecar and valid protection ranges.")]
    InvalidSidecar,
    #[error("Story review sidecar does not bind this exact source.")]
    StaleSource,
    #[error("Story review chapter IDs or source ranges are ambiguous.")]
    AmbiguousBookMap,
    #[error("Story review anchor is missing, ambiguous, structural, or protected.")]
    UnboundAnchor,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    schema: String,
    source_blake3: String,
    threads: Vec<Thread>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Thread {
    id: String,
    setup: Anchor,
    resolution: Resolution,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    chapter_id: String,
    paragraph: String,
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum Resolution {
    Open {},
    Payoff { anchor: Anchor },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadStatus {
    ReviewDeclaredOpen,
    RecordedLaterPayoff,
    SameChapterPair,
    ReviewReversePresentation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThreadLocation {
    pub chapter_id: String,
    pub chapter_index: usize,
    pub source_span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThreadFinding {
    pub id: String,
    pub status: ThreadStatus,
    pub setup: ThreadLocation,
    pub payoff: Option<ThreadLocation>,
    pub intervening_chapters: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThreadReview {
    pub source_blake3: String,
    pub sidecar_blake3: String,
    pub findings: Vec<ThreadFinding>,
    pub source_edited: bool,
    pub story_chronology_inferred: bool,
    pub missing_payoff_inferred: bool,
}

fn thread_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn canonical_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s == s.trim() && !s.chars().any(char::is_control)
}

fn anchor_is_literal(anchor: &Anchor) -> bool {
    let text = &anchor.paragraph;
    canonical_id(&anchor.chapter_id)
        && !text.is_empty()
        && text.len() <= 2048
        && text.trim() == text
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
        })
}

fn whole_physical_line(source: &AuthorSource, span: Span) -> bool {
    let before = &source.as_str()[..span.start];
    let after = &source.as_str()[span.end..];
    (before.is_empty() || before == "\u{feff}" || before.ends_with('\n'))
        && (after.is_empty() || after.starts_with('\n') || after.starts_with("\r\n"))
}

fn overlaps(a: Span, b: Span) -> bool {
    a.start < b.end && b.start < a.end
}

struct LocationIndex<'a> {
    source: &'a AuthorSource,
    chapters: HashMap<&'a str, (usize, &'a Chapter, Span)>,
    protected: Vec<Span>,
}

impl LocationIndex<'_> {
    fn anchor(&self, anchor: &Anchor) -> Result<ThreadLocation, ThreadReviewError> {
        use ThreadReviewError::*;
        if !anchor_is_literal(anchor) {
            return Err(InvalidSidecar);
        }
        let &(index, chapter, chapter_span) = self
            .chapters
            .get(anchor.chapter_id.as_str())
            .ok_or(UnboundAnchor)?;
        if chapter.blocks.len() > MAX_BLOCKS {
            return Err(OutsideBudget);
        }
        let (heading, body) = chapter.blocks.split_first().ok_or(UnboundAnchor)?;
        let heading_span = heading
            .span
            .filter(|span| {
                span.start == chapter_span.start
                    && span.end > span.start
                    && span.end <= chapter_span.end
            })
            .ok_or(UnboundAnchor)?;
        if !matches!(heading.kind, BlockKind::Heading { .. })
            || !self
                .source
                .slice(heading_span)
                .is_some_and(|raw| heading_matches(chapter, &heading.text, raw))
        {
            return Err(UnboundAnchor);
        }
        let mut found = None;
        let mut previous_end = heading_span.end;
        for block in body {
            let Some(span) = block.span else {
                return Err(UnboundAnchor);
            };
            if span.start < previous_end || span.start >= span.end || span.end > chapter_span.end {
                return Err(UnboundAnchor);
            }
            let raw = self.source.slice(span).ok_or(UnboundAnchor)?;
            previous_end = span.end;
            if block.kind != BlockKind::Paragraph
                || block.text != anchor.paragraph
                || raw != anchor.paragraph
                || !whole_physical_line(self.source, span)
            {
                continue;
            }
            if found.is_some() || self.protected.iter().any(|p| overlaps(*p, span)) {
                return Err(UnboundAnchor);
            }
            found = Some(span);
        }
        Ok(ThreadLocation {
            chapter_id: chapter.id.clone(),
            chapter_index: index,
            source_span: found.ok_or(UnboundAnchor)?,
        })
    }
}

/// Reconcile an explicit author sidecar with exact native Body/AuthorSource spans.
/// The order is presentation order, never inferred narrative chronology.
pub fn review_authored_threads(
    book: &Book,
    source: &AuthorSource,
    sidecar: &[u8],
    author_protected: &[Span],
) -> Result<ThreadReview, ThreadReviewError> {
    use ThreadReviewError::*;
    let text = source.as_str();
    if source.is_empty()
        || source.len() > MAX_SOURCE
        || book.chapters.len() > MAX_CHAPTERS
        || sidecar.is_empty()
        || sidecar.len() > MAX_SIDECAR
        || text.bytes().filter(|&b| b == b'\n').take(20_000).count() == 20_000
    {
        return Err(OutsideBudget);
    }
    if text.contains('\0')
        || text.ends_with('\r')
        || text
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || author_protected.len() > 64
        || author_protected
            .iter()
            .any(|&span| span.start >= span.end || source.slice(span).is_none())
    {
        return Err(InvalidSidecar);
    }
    let plan: Sidecar = serde_json::from_slice(sidecar).map_err(|_| InvalidSidecar)?;
    if plan.schema != THREAD_REVIEW_SCHEMA || !(1..=16).contains(&plan.threads.len()) {
        return Err(InvalidSidecar);
    }
    let source_blake3 = text_fingerprint(text);
    if plan.source_blake3 != source_blake3 {
        return Err(StaleSource);
    }

    let mut chapters = HashMap::new();
    let mut previous_end = 0;
    for (index, chapter) in book.chapters.iter().enumerate() {
        let span = chapter.span.ok_or(AmbiguousBookMap)?;
        if !canonical_id(&chapter.id)
            || span.start < previous_end
            || span.start >= span.end
            || source.slice(span).is_none()
            || chapters
                .insert(chapter.id.as_str(), (index, chapter, span))
                .is_some()
        {
            return Err(AmbiguousBookMap);
        }
        previous_end = span.end;
    }
    let stripped = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bom = text.len() - stripped.len();
    let mut protected = detect_protect_regions(stripped);
    for span in &mut protected {
        span.start += bom;
        span.end += bom;
    }
    protected.extend_from_slice(author_protected);
    let locations = LocationIndex {
        source,
        chapters,
        protected,
    };

    let mut ids = HashSet::new();
    let mut findings = Vec::with_capacity(plan.threads.len());
    for thread in &plan.threads {
        if !thread_id(&thread.id) || !ids.insert(thread.id.as_str()) {
            return Err(InvalidSidecar);
        }
        let setup = locations.anchor(&thread.setup)?;
        let payoff = match &thread.resolution {
            Resolution::Open {} => None,
            Resolution::Payoff { anchor } => Some(locations.anchor(anchor)?),
        };
        let status = match &payoff {
            None => ThreadStatus::ReviewDeclaredOpen,
            Some(end) if end.source_span == setup.source_span => return Err(UnboundAnchor),
            Some(end) if end.source_span.start < setup.source_span.start => {
                ThreadStatus::ReviewReversePresentation
            }
            Some(end) if end.chapter_index == setup.chapter_index => ThreadStatus::SameChapterPair,
            Some(_) => ThreadStatus::RecordedLaterPayoff,
        };
        let intervening_chapters = payoff.as_ref().map(|end| {
            setup
                .chapter_index
                .abs_diff(end.chapter_index)
                .saturating_sub(1)
        });
        findings.push(ThreadFinding {
            id: thread.id.clone(),
            status,
            setup,
            payoff,
            intervening_chapters,
        });
    }
    findings.sort_by(|a, b| {
        (a.setup.source_span.start, a.id.as_str()).cmp(&(b.setup.source_span.start, b.id.as_str()))
    });
    Ok(ThreadReview {
        source_blake3,
        sidecar_blake3: content_fingerprint(sidecar),
        findings,
        source_edited: false,
        story_chronology_inferred: false,
        missing_payoff_inferred: false,
    })
}

#[cfg(test)]
mod tests {
    use abf_ir::{Block, BookMeta, Chapter};
    use serde_json::json;

    use super::*;

    const SETUP: &str = "锁孔有未干的蓝漆。";
    const SAME: &str = "他收起半张旧地图。";
    const MIDDLE: &str = "门廊挂了同一种蓝绳。";
    const PAYOFF: &str = "信使看见了完整旧地图。";

    fn fixture(duplicate: bool, fenced: bool) -> (Book, AuthorSource) {
        let mut raw = String::from("\u{feff}");
        let mut book = Book::new(BookMeta::default());
        for (i, title, rows) in [
            (1, "第一章 门楼", vec![SETUP, SAME]),
            (2, "第二章 门廊", vec![MIDDLE]),
            (
                3,
                "第三章 来信",
                if duplicate {
                    vec![PAYOFF, PAYOFF]
                } else {
                    vec![PAYOFF]
                },
            ),
        ] {
            let start = raw.len();
            raw.push_str(title);
            let mut chapter = Chapter::new(format!("ch{i}"), title);
            chapter.push(Block::heading(2, title).with_span(Span::new(start, raw.len())));
            raw.push_str("\r\n\r\n");
            if fenced && i == 3 {
                raw.push_str("~~~\r\n");
            }
            for row in rows {
                let at = raw.len();
                raw.push_str(row);
                chapter.push(Block::paragraph(row).with_span(Span::new(at, raw.len())));
                raw.push_str("\r\n\r\n");
            }
            if fenced && i == 3 {
                raw.push_str("~~~\r\n");
            }
            book.push(chapter.with_span(Span::new(start, raw.len())));
        }
        (book, AuthorSource::new(raw))
    }

    fn at(chapter: &str, paragraph: &str) -> serde_json::Value {
        json!({"chapter_id":chapter,"paragraph":paragraph})
    }

    fn sidecar(source: &AuthorSource, rows: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "schema": THREAD_REVIEW_SCHEMA, "source_blake3":text_fingerprint(source.as_str()), "threads":rows
        })).unwrap()
    }

    #[test]
    fn records_open_and_later_payoff_with_exact_raw_coordinates_without_guessing() {
        let (book, source) = fixture(false, false);
        let original = source.as_str().to_owned();
        let plan = sidecar(
            &source,
            json!([
                {"id":"ribbon","setup":at("ch2",MIDDLE),"resolution":{"state":"open"}},
                {"id":"map","setup":at("ch1",SETUP),"resolution":{"state":"payoff","anchor":at("ch3",PAYOFF)}}
            ]),
        );
        let review = review_authored_threads(&book, &source, &plan, &[]).unwrap();
        assert_eq!(review.sidecar_blake3, content_fingerprint(&plan));
        assert_eq!(review.source_blake3, text_fingerprint(&original));
        assert_eq!(review.findings.len(), 2);
        let map = &review.findings[0];
        assert_eq!(map.id, "map");
        assert_eq!(map.status, ThreadStatus::RecordedLaterPayoff);
        assert_eq!(map.intervening_chapters, Some(1));
        assert_eq!(source.slice(map.setup.source_span), Some(SETUP));
        assert_eq!(
            source.slice(map.payoff.as_ref().unwrap().source_span),
            Some(PAYOFF)
        );
        assert!(map.setup.source_span.start > "\u{feff}".len());
        let open = &review.findings[1];
        assert_eq!(open.status, ThreadStatus::ReviewDeclaredOpen);
        assert!(open.payoff.is_none() && open.intervening_chapters.is_none());
        assert!(
            !review.source_edited
                && !review.story_chronology_inferred
                && !review.missing_payoff_inferred
        );
        let wire = serde_json::to_string(&review).unwrap();
        assert!(!wire.contains(SETUP) && !wire.contains(PAYOFF) && !wire.contains("第一章 门楼"));
        assert_eq!(source.as_str(), original);
    }

    #[test]
    fn deliberate_reordering_and_same_chapter_are_distinct_review_metadata() {
        let (book, source) = fixture(false, false);
        let plan = sidecar(
            &source,
            json!([
                {"id":"backwards","setup":at("ch3",PAYOFF),"resolution":{"state":"payoff","anchor":at("ch2",MIDDLE)}},
                {"id":"within","setup":at("ch1",SETUP),"resolution":{"state":"payoff","anchor":at("ch1",SAME)}}
            ]),
        );
        let report = review_authored_threads(&book, &source, &plan, &[]).unwrap();
        assert_eq!(report.findings[0].status, ThreadStatus::SameChapterPair);
        assert_eq!(
            report.findings[1].status,
            ThreadStatus::ReviewReversePresentation
        );
        assert!(!report.story_chronology_inferred);
    }

    #[test]
    fn fail_closed_on_ambiguous_protected_or_changed_evidence() {
        let rows = json!([{"id":"map","setup":at("ch1",SETUP),"resolution":{"state":"payoff","anchor":at("ch3",PAYOFF)}}]);
        for (duplicate, fenced) in [(true, false), (false, true)] {
            let (book, source) = fixture(duplicate, fenced);
            assert_eq!(
                review_authored_threads(&book, &source, &sidecar(&source, rows.clone()), &[])
                    .unwrap_err(),
                ThreadReviewError::UnboundAnchor
            );
        }
        let (mut book, source) = fixture(false, false);
        let before = sidecar(&source, rows);
        let stale = AuthorSource::new(format!("{} ", source.as_str()));
        assert_eq!(
            review_authored_threads(&book, &stale, &before, &[]).unwrap_err(),
            ThreadReviewError::StaleSource
        );
        let blocked = source.find(PAYOFF).unwrap();
        assert_eq!(
            review_authored_threads(&book, &source, &before, &[blocked]).unwrap_err(),
            ThreadReviewError::UnboundAnchor
        );
        book.chapters[2].blocks[1].text = "Native normalization differs.".into();
        assert_eq!(
            review_authored_threads(&book, &source, &before, &[]).unwrap_err(),
            ThreadReviewError::UnboundAnchor
        );
    }

    #[test]
    fn open_requires_an_explicit_status_and_book_map_must_remain_unique() {
        let (mut book, source) = fixture(false, false);
        let missing = sidecar(&source, json!([{"id":"map","setup":at("ch1",SETUP)}]));
        assert_eq!(
            review_authored_threads(&book, &source, &missing, &[]).unwrap_err(),
            ThreadReviewError::InvalidSidecar
        );
        let two = sidecar(
            &source,
            json!([
                {"id":"map","setup":at("ch1",SETUP),"resolution":{"state":"open"}},
                {"id":"map","setup":at("ch2",MIDDLE),"resolution":{"state":"open"}}
            ]),
        );
        assert_eq!(
            review_authored_threads(&book, &source, &two, &[]).unwrap_err(),
            ThreadReviewError::InvalidSidecar
        );
        book.chapters[1].id = "ch1".into();
        let valid = sidecar(
            &source,
            json!([{"id":"map","setup":at("ch1",SETUP),"resolution":{"state":"open"}}]),
        );
        assert_eq!(
            review_authored_threads(&book, &source, &valid, &[]).unwrap_err(),
            ThreadReviewError::AmbiguousBookMap
        );
    }
}
