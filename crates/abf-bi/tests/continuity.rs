use abf_bi::{
    analyze, render_markdown, CalendarDay, DateIssue, DeclaredTime, EditorialReport,
    ThreadObservation,
};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

fn story() -> Book {
    let mut book = Book::new(BookMeta {
        title: "样稿".into(),
        ..Default::default()
    });
    let mut first = Chapter::new("first", "回到现在");
    first.push(Block::paragraph("【时间】2024-03-01 港口").with_span(Span::new(100, 131)));
    first.push(Block::paragraph("【时间】第二天"));
    first.push(Block::paragraph("【回收】钥匙"));
    first.push(Block::paragraph("【伏笔】灯塔"));
    first.push(Block::paragraph("【回收】书信"));
    first.push(Block::paragraph("【时间】2023-02-29"));
    first.push(Block::paragraph("【时间】2024-2-09"));
    first.push(Block::paragraph(
        "窗边有一张 1988-03-02 的剪报，不是作者时间标记。",
    ));
    let mut second = Chapter::new("second", "倒叙");
    second.push(Block::paragraph("【时间】2024年2月29日下午").with_span(Span::new(400, 432)));
    second.push(Block::paragraph("【伏笔】钥匙"));
    second.push(Block::paragraph("【时间】2024-02-29 · 同日另一场"));
    second.push(Block::paragraph("【回收】灯塔"));
    second.push(Block::paragraph("【伏笔】地图"));
    second.push(Block::paragraph("【伏笔】地图"));
    book.push(first);
    book.push(second);
    book
}

#[test]
fn actual_bi_preserves_narrative_order_and_sorts_only_valid_declared_dates() {
    let source = story();
    let original = source.clone();
    let report = analyze(&source);
    let marks = &report.editorial.timeline;
    let continuity = &report.editorial.continuity;
    assert_eq!(source, original);
    assert_eq!(marks.len(), 6);
    assert_eq!(
        continuity
            .narrative_times
            .iter()
            .map(|p| p.marker_index)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5]
    );
    assert_eq!(continuity.dated_order, [4, 5, 0]);
    assert_eq!(continuity.narrative_times[1].time, DeclaredTime::Undated);
    assert_eq!(
        continuity.narrative_times[2].time,
        DeclaredTime::Invalid {
            issue: DateIssue::OutOfRange
        }
    );
    assert_eq!(
        continuity.narrative_times[3].time,
        DeclaredTime::Invalid {
            issue: DateIssue::MalformedDate
        }
    );
    assert_eq!(
        continuity.narrative_times[4].time,
        DeclaredTime::Dated {
            date: CalendarDay {
                year: 2024,
                month: 2,
                day: 29
            }
        }
    );
    assert_eq!(
        continuity.narrative_times[4].anchor.source_span,
        Some(Span::new(400, 432))
    );
    assert_eq!(continuity.narrative_times[4].anchor.chapter_id, "second");
    assert_eq!(continuity.backward_steps.len(), 1);
    assert_eq!(continuity.backward_steps[0].earlier_in_manuscript, 0);
    assert_eq!(continuity.backward_steps[0].later_in_manuscript, 4);
    let markdown = render_markdown(&report);
    assert!(markdown.contains("2024-02-29 · 第 2 章，第 1 块"));
    assert!(markdown.contains("公历日期超出有效范围"));
    assert!(markdown.contains("先后倒置可能是有意倒叙"));
}

#[test]
fn threads_report_first_anchor_and_counts_without_inventing_pairings() {
    let report = analyze(&story());
    let threads = &report.editorial.continuity.threads;
    let get = |name| threads.iter().find(|thread| thread.label == name).unwrap();
    assert_eq!(
        get("钥匙").observation,
        ThreadObservation::PayoffBeforeFirstSetup
    );
    assert_eq!(
        get("钥匙").first_payoff.as_ref().unwrap().block_index,
        Some(2)
    );
    assert_eq!(
        get("钥匙").first_setup.as_ref().unwrap().chapter_id,
        "second"
    );
    assert_eq!(
        get("灯塔").observation,
        ThreadObservation::SetupAndPayoffObserved
    );
    assert_eq!(get("书信").observation, ThreadObservation::NoSetupObserved);
    assert_eq!(get("地图").observation, ThreadObservation::NoPayoffObserved);
    assert_eq!(get("地图").setup_count, 2);
    assert!(render_markdown(&report).contains("有埋设、未见同名回收"));
}

#[test]
fn strict_calendar_keeps_partial_labels_undated_and_older_reports_decode() {
    let mut book = Book::new(BookMeta::default());
    let mut chapter = Chapter::new("historic", "历史");
    for label in [
        "1900-02-29",
        "2000-02-29",
        "1999年冬",
        "1999-11",
        "0000年1月1日",
        "礼历·第三纪元",
    ] {
        chapter.push(Block::paragraph(format!("【时间】{label}")));
    }
    book.push(chapter);
    let report = analyze(&book);
    let continuity = &report.editorial.continuity;
    assert_eq!(continuity.dated_order, [1]);
    assert_eq!(
        continuity.narrative_times[0].time,
        DeclaredTime::Invalid {
            issue: DateIssue::OutOfRange
        }
    );
    assert_eq!(
        continuity.narrative_times[4].time,
        DeclaredTime::Invalid {
            issue: DateIssue::OutOfRange
        }
    );
    for index in [2, 3, 5] {
        assert_eq!(
            continuity.narrative_times[index].time,
            DeclaredTime::Undated
        );
    }
    // Simulate a legacy serde payload containing only the prior fields,
    // without adding a JSON dependency to the BI crate.
    use serde::de::value::{Error, MapDeserializer, SeqDeserializer};
    use serde::Deserialize;
    let names = [
        "characters",
        "cooccurrences",
        "timeline",
        "scenes",
        "foreshadowing",
        "mood",
        "terms",
        "watch_hits",
        "structure",
    ];
    let legacy = MapDeserializer::<_, Error>::new(names.into_iter().map(|key| {
        (
            key,
            SeqDeserializer::<_, Error>::new(std::iter::empty::<u8>()),
        )
    }));
    let decoded = EditorialReport::deserialize(legacy).unwrap();
    assert!(decoded.timeline.is_empty());
    assert!(decoded.continuity.narrative_times.is_empty());
}
