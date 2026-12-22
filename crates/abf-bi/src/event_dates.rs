//! Exact author-declared event days, never inference from prose.
use abf_ir::{BlockKind, Book, Span};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use crate::{CalendarDay, DeclaredTime, SourceAnchor};

const PREFIX: &str = "【事件日期】";
const MAX_MARKERS: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDayClaim {
    pub day: CalendarDay,
    pub anchor: SourceAnchor,
    /// Exact UTF-8 byte coordinates within this block, not in the full source file.
    pub date_span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDateConflict {
    pub event_id: String,
    /// First occurrence for each distinct exact date, ordered by calendar day.
    pub claims: Vec<EventDayClaim>,
}

/// One event with exactly one recognized date; not a verified historical fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatedEvent {
    pub event_id: String,
    pub claim: EventDayClaim,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDateReview {
    pub valid_markers: usize,
    pub invalid_markers: Vec<SourceAnchor>,
    pub conflicts: Vec<EventDateConflict>,
    /// Calendar-ordered; held when the marker scan was truncated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub single_date_events: Vec<DatedEvent>,
    pub truncated: bool,
}

fn parse(raw: &str) -> Option<(&str, CalendarDay, Span)> {
    if raw.len() > 160 || raw.contains(['\n', '\r']) {
        return None;
    }
    let leading = raw.len() - raw.trim_start().len();
    let rest = raw.get(leading..)?.strip_prefix(PREFIX)?;
    let (label, tail) = rest.split_once('|')?;
    let id = label.trim();
    if !(1..=48).contains(&id.len()) || !id.as_bytes()[0].is_ascii_lowercase()
        || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    let iso = tail.trim();
    if iso.len() != 10 || !iso.bytes().enumerate().all(|(i,b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }) {
        return None;
    }
    let DeclaredTime::Dated { date } = crate::continuity::read_date(iso) else { return None };
    let start = leading + PREFIX.len() + label.len() + 1 + (tail.len() - tail.trim_start().len());
    Some((id, date, Span::new(start, start + iso.len())))
}

pub fn analyze_event_dates(book: &Book) -> Option<EventDateReview> {
    let mut report = EventDateReview::default();
    let mut observed = 0;
    let mut by_id: BTreeMap<&str, BTreeMap<CalendarDay, EventDayClaim>> = BTreeMap::new();
    'book: for (ci, chapter) in book.chapters.iter().enumerate() {
        for (bi, block) in chapter.blocks.iter().enumerate() {
            if block.kind != BlockKind::Paragraph || !block.text.trim_start().starts_with(PREFIX) {
                continue;
            }
            if observed == MAX_MARKERS {
                report.truncated = true;
                break 'book;
            }
            observed += 1;
            let anchor = SourceAnchor::new(chapter, ci, Some(bi));
            let Some((id,day,date_span)) = parse(&block.text) else {
                report.invalid_markers.push(anchor);
                continue;
            };
            report.valid_markers += 1;
            by_id.entry(id).or_default().entry(day).or_insert(EventDayClaim { day, anchor, date_span });
        }
    }
    for (id, claims) in by_id {
        if claims.len() > 1 {
            report.conflicts.push(EventDateConflict {
                event_id: id.to_owned(),
                claims: claims.into_values().collect(),
            });
        } else if !report.truncated {
            if let Some(claim) = claims.into_values().next() {
                report.single_date_events.push(DatedEvent {
                    event_id: id.to_owned(),
                    claim,
                });
            }
        }
    }
    report.single_date_events.sort_unstable_by(|a, b| {
        a.claim.day.cmp(&b.claim.day).then_with(|| a.event_id.cmp(&b.event_id))
    });
    (observed != 0).then_some(report)
}

pub(crate) fn render(review: &EventDateReview, out: &mut String) {
    out.push_str("\n### 作者标记的事件日期\n\n");
    out.push_str(&format!("- 有效标记 {}，未识别或无效 {}，同一事件的日期冲突 {}。\n",
        review.valid_markers, review.invalid_markers.len(), review.conflicts.len()));
    if review.truncated {
        out.push_str("- 已达到 1024 项标记上限；未检查后续标记，暂不列出单一有效日期。\n");
    }
    if !review.single_date_events.is_empty() {
        out.push_str("\n#### 单一有效日期的作者声明\n\n");
        out.push_str("按所声明日期排序；同一天重复声明时保留首次位置。不代表事实核验。\n\n");
        for item in &review.single_date_events {
            let claim = &item.claim;
            let a = &claim.anchor;
            out.push_str(&format!(
                "- {:04}-{:02}-{:02}：{}（第 {} 章 / 第 {} 块，块内 UTF-8 字节 {}–{}）\n",
                claim.day.year, claim.day.month, claim.day.day, item.event_id,
                a.chapter_index + 1, a.block_index.unwrap_or(0) + 1,
                claim.date_span.start, claim.date_span.end,
            ));
        }
    }
    if !review.conflicts.is_empty() {
        out.push_str("\n#### 同一事件的多日期冲突\n\n");
    }
    for item in &review.conflicts {
        out.push_str(&format!("- 日期冲突：{}\n", item.event_id));
        for claim in &item.claims {
            let a = &claim.anchor;
            out.push_str(&format!("  - {:04}-{:02}-{:02}（第 {} 章 / 第 {} 块，块内 UTF-8 字节 {}–{}）\n",
                claim.day.year, claim.day.month, claim.day.day, a.chapter_index+1, a.block_index.unwrap_or(0)+1,
                claim.date_span.start, claim.date_span.end));
        }
    }
    for a in &review.invalid_markers {
        out.push_str(&format!("- 无效或不完整的事件日期标记（第 {} 章 / 第 {} 块）。\n",
            a.chapter_index+1, a.block_index.unwrap_or(0)+1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    #[test]
    fn explicit_event_conflict_keeps_distinct_days_and_exact_date_bytes() {
        let mut book=Book::new(BookMeta{title:"Fixture".into(),..BookMeta::default()});
        let mut one=Chapter::new("a","First");
        one.push(Block::paragraph("　【事件日期】gate-crossing | 1901-05-12").with_span(Span::new(8,62)));
        one.push(Block::paragraph("【事件日期】gate-crossing | 1901-05-12"));
        one.push(Block::paragraph("【时间】1901-06-03"));
        one.push(Block::paragraph("“【事件日期】gate-crossing | 1901-05-01”"));
        book.push(one);
        let mut two=Chapter::new("b","Second");
        two.push(Block::paragraph("【事件日期】gate-crossing | 1901-05-15"));
        two.push(Block::paragraph("【事件日期】gate-crossing | 1901-02-29"));
        two.push(Block::paragraph("【事件日期】other-event | 1901-05-12"));
        two.push(Block::paragraph("【时间】1901-05-28"));
        book.push(two);
        let snapshot=book.clone();
        let report=crate::analyze(&book);
        let events=report.editorial.event_dates.as_ref().unwrap();
        assert_eq!(events.valid_markers,4);
        assert_eq!(events.invalid_markers.len(),1);
        assert_eq!(events.invalid_markers[0].block_index,Some(1));
        assert!(!events.truncated);
        assert_eq!(events.conflicts.len(),1);
        let conflict=&events.conflicts[0];
        assert_eq!(conflict.event_id,"gate-crossing");
        assert_eq!(conflict.claims.len(),2);
        for (claim, literal) in conflict.claims.iter().zip(["1901-05-12","1901-05-15"]) {
            let block=&book.chapters[claim.anchor.chapter_index].blocks[claim.anchor.block_index.unwrap()];
            assert_eq!(claim.date_span.slice(&block.text),Some(literal));
        }
        assert_eq!(conflict.claims[0].anchor.source_span,Some(Span::new(8,62)));
        assert_eq!(conflict.claims[1].anchor.chapter_id,"b");
        assert_eq!(report.editorial.continuity.backward_steps.len(),1);
        assert_eq!(book,snapshot);
        assert!(analyze_event_dates(&Book::default()).is_none());
    }
}

