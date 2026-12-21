//! Author-declared chronology and narrative-thread review, never plot inference.

use serde::{Deserialize, Serialize};

use crate::{Foreshadowing, SourceAnchor, StoryMarker};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CalendarDay {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateIssue {
    MalformedDate,
    OutOfRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeclaredTime {
    Dated { date: CalendarDay },
    Undated,
    Invalid { issue: DateIssue },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrativeTimePoint {
    /// Index into EditorialReport.timeline in manuscript order.
    pub marker_index: usize,
    pub anchor: SourceAnchor,
    pub time: DeclaredTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateReversal {
    /// Consecutive *dated* points in manuscript order; undated labels are skipped.
    pub earlier_in_manuscript: usize,
    pub later_in_manuscript: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadObservation {
    NoSetupObserved,
    NoPayoffObserved,
    PayoffBeforeFirstSetup,
    SetupAndPayoffObserved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadContinuity {
    pub label: String,
    pub setup_count: usize,
    pub payoff_count: usize,
    pub first_setup: Option<SourceAnchor>,
    pub first_payoff: Option<SourceAnchor>,
    /// Observations about exact labels, not inferred plot mistakes or pairings.
    pub observation: ThreadObservation,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrativeContinuityReport {
    pub narrative_times: Vec<NarrativeTimePoint>,
    /// Indices into narrative_times ordered by explicit date, with narrative tie-breaks.
    pub dated_order: Vec<usize>,
    pub backward_steps: Vec<DateReversal>,
    pub threads: Vec<ThreadContinuity>,
}

/// Accepts only a full Gregorian day explicitly written at the start of a
/// time marker. Time zones, relative dates and fiction-specific calendars
/// are not inferred.
pub fn analyze_narrative_continuity(
    timeline: &[StoryMarker],
    threads: &[Foreshadowing],
) -> NarrativeContinuityReport {
    let narrative_times: Vec<_> = timeline
        .iter()
        .enumerate()
        .map(|(marker_index, marker)| NarrativeTimePoint {
            marker_index,
            anchor: marker.evidence.anchor.clone(),
            time: read_date(&marker.label),
        })
        .collect();
    let mut dates: Vec<(usize, CalendarDay)> = Vec::new();
    let mut backward_steps = Vec::new();
    for item in &narrative_times {
        if let DeclaredTime::Dated { date } = item.time {
            if let Some((previous_index, previous_date)) = dates.last() {
                if date < *previous_date {
                    backward_steps.push(DateReversal {
                        earlier_in_manuscript: *previous_index,
                        later_in_manuscript: item.marker_index,
                    });
                }
            }
            dates.push((item.marker_index, date));
        }
    }
    dates.sort_by_key(|(i, date)| (*date, *i));
    let dated_order = dates.into_iter().map(|(i, _)| i).collect();
    let threads = threads.iter().filter_map(thread_status).collect();
    NarrativeContinuityReport {
        narrative_times,
        dated_order,
        backward_steps,
        threads,
    }
}

fn thread_status(item: &Foreshadowing) -> Option<ThreadContinuity> {
    let first_setup = item
        .setups
        .iter()
        .map(|e| &e.anchor)
        .min_by_key(|a| position(a));
    let first_payoff = item
        .payoffs
        .iter()
        .map(|e| &e.anchor)
        .min_by_key(|a| position(a));
    let observation = match (first_setup, first_payoff) {
        (Some(setup), Some(payoff)) if position(payoff) < position(setup) => {
            ThreadObservation::PayoffBeforeFirstSetup
        }
        (Some(_), Some(_)) => ThreadObservation::SetupAndPayoffObserved,
        (Some(_), None) => ThreadObservation::NoPayoffObserved,
        (None, Some(_)) => ThreadObservation::NoSetupObserved,
        (None, None) => return None,
    };
    Some(ThreadContinuity {
        label: item.label.clone(),
        setup_count: item.setups.len(),
        payoff_count: item.payoffs.len(),
        first_setup: first_setup.cloned(),
        first_payoff: first_payoff.cloned(),
        observation,
    })
}

fn position(anchor: &SourceAnchor) -> (usize, usize) {
    (anchor.chapter_index, anchor.block_index.unwrap_or_default())
}

pub(crate) fn read_date(label: &str) -> DeclaredTime {
    let trimmed = label.trim();
    let Some(year) = trimmed
        .get(..4)
        .filter(|p| p.bytes().all(|b| b.is_ascii_digit()))
    else {
        return DeclaredTime::Undated;
    };
    let rest = &trimmed[4..];
    let year: u16 = year.parse().expect("four ASCII digits fit in u16");
    if let Some(iso) = rest.strip_prefix('-') {
        let token_len = iso
            .bytes()
            .take_while(|b| b.is_ascii_digit() || *b == b'-')
            .count();
        let token = &iso[..token_len];
        let rest = &iso[token_len..];
        let Some((month, day)) = token.split_once('-') else {
            return DeclaredTime::Undated;
        };
        if month.len() != 2
            || day.len() != 2
            || !month.bytes().all(|b| b.is_ascii_digit())
            || !day.bytes().all(|b| b.is_ascii_digit())
            || !date_tail(rest)
        {
            return DeclaredTime::Invalid {
                issue: DateIssue::MalformedDate,
            };
        }
        check_gregorian(year, month.parse().unwrap(), day.parse().unwrap())
    } else if let Some(after_year) = rest.strip_prefix('年') {
        let (month, tail) = date_digits(after_year.trim_start());
        let Some(tail) = tail.strip_prefix('月') else {
            return DeclaredTime::Undated;
        };
        let (day, tail) = date_digits(tail.trim_start());
        if !tail.starts_with('日') {
            return DeclaredTime::Undated;
        }
        if month.is_empty() || day.is_empty() || month.len() > 2 || day.len() > 2 {
            return DeclaredTime::Invalid {
                issue: DateIssue::MalformedDate,
            };
        }
        check_gregorian(year, month.parse().unwrap(), day.parse().unwrap())
    } else {
        DeclaredTime::Undated
    }
}

fn date_digits(text: &str) -> (&str, &str) {
    text.split_at(text.bytes().take_while(u8::is_ascii_digit).count())
}

fn date_tail(tail: &str) -> bool {
    tail.chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || "：:，,。；;·（(".contains(c))
}

fn check_gregorian(year: u16, month: u8, day: u8) -> DeclaredTime {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let maximum = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    if year == 0 || day == 0 || day > maximum {
        DeclaredTime::Invalid {
            issue: DateIssue::OutOfRange,
        }
    } else {
        DeclaredTime::Dated {
            date: CalendarDay { year, month, day },
        }
    }
}

pub(crate) fn render_continuity(continuity: &NarrativeContinuityReport, out: &mut String) {
    if !continuity.narrative_times.is_empty() {
        out.push_str("\n## 时间连续性（作者明示标记）\n\n");
        out.push_str("日期顺序只含完整公历日，与原文出现顺序分开。先后倒置可能是有意倒叙。\n\n");
        let count = continuity.dated_order.len();
        if count == 0 {
            out.push_str("- 暂无可按日期排序的标记。\n");
        }
        for &index in continuity.dated_order.iter().take(24) {
            if let Some(NarrativeTimePoint {
                time: DeclaredTime::Dated { date },
                anchor,
                ..
            }) = continuity.narrative_times.get(index)
            {
                out.push_str(&format!(
                    "- {:04}-{:02}-{:02} · {}\n",
                    date.year,
                    date.month,
                    date.day,
                    reference(anchor)
                ));
            }
        }
        if count > 24 {
            out.push_str(&format!(
                "- 另有 {} 条已注明日期的标记，见结构化报告。\n",
                count - 24
            ));
        }
        let undated = continuity
            .narrative_times
            .iter()
            .filter(|p| !matches!(p.time, DeclaredTime::Dated { .. }));
        for point in undated.clone().take(24) {
            let note = match point.time {
                DeclaredTime::Invalid {
                    issue: DateIssue::MalformedDate,
                } => "日期格式无法确认",
                DeclaredTime::Invalid {
                    issue: DateIssue::OutOfRange,
                } => "公历日期超出有效范围",
                _ => "未提供完整公历日",
            };
            out.push_str(&format!("- {note} · {}\n", reference(&point.anchor)));
        }
        if undated.count() > 24 {
            out.push_str("- 其余未排序时间标记见结构化报告。\n");
        }
        for step in continuity.backward_steps.iter().take(24) {
            if let (Some(a), Some(b)) = (
                continuity.narrative_times.get(step.earlier_in_manuscript),
                continuity.narrative_times.get(step.later_in_manuscript),
            ) {
                out.push_str(&format!(
                    "- 原文相邻已注明日期向过去跳转：{} → {}\n",
                    reference(&a.anchor),
                    reference(&b.anchor)
                ));
            }
        }
    }
    if !continuity.threads.is_empty() {
        out.push_str("\n## 伏笔连续性（仅按标记，不做一对一配对）\n\n");
        for thread in continuity.threads.iter().take(24) {
            let observation = match thread.observation {
                ThreadObservation::NoSetupObserved => "有回收、未见同名埋设",
                ThreadObservation::NoPayoffObserved => "有埋设、未见同名回收",
                ThreadObservation::PayoffBeforeFirstSetup => "原文先出现回收、后出现同名埋设",
                ThreadObservation::SetupAndPayoffObserved => "已记录同名埋设与回收",
            };
            let setup = thread
                .first_setup
                .as_ref()
                .map(reference)
                .unwrap_or_else(|| "无".into());
            let payoff = thread
                .first_payoff
                .as_ref()
                .map(reference)
                .unwrap_or_else(|| "无".into());
            out.push_str(&format!(
                "- {}：{observation}；首埋设 {setup}，首回收 {payoff}。\n",
                markdown_label(&thread.label)
            ));
        }
        if continuity.threads.len() > 24 {
            out.push_str("- 其余标记见完整结构化报告。\n");
        }
    }
}

fn reference(anchor: &SourceAnchor) -> String {
    let chapter = anchor.chapter_index.saturating_add(1);
    match anchor.block_index {
        Some(block) => format!("第 {chapter} 章，第 {} 块", block.saturating_add(1)),
        None => format!("第 {chapter} 章"),
    }
}

pub(crate) fn markdown_label(text: &str) -> String {
    let text = crate::truncate_chars(text, 80);
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\n' | '\r' | '\t' => out.push(' '),
            '\\' | '[' | ']' | '|' | '*' | '_' | '\u{60}' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}
