use abf_bi::{analyze, render_markdown};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

#[test]
fn recognized_single_date_declarations_are_visible_in_calendar_order() {
    let mut book = Book::new(BookMeta::default());
    let mut first = Chapter::new("first", "一");
    first.push(Block::paragraph("【事件日期】departure | 1901-05-08"));
    first.push(Block::paragraph("【事件日期】unsafe-route | 1901-05-04"));
    first.push(Block::paragraph("　【事件日期】arrival | 1901-05-02").with_span(Span::new(20, 70)));
    first.push(Block::paragraph("【事件日期】accident | 1901-05-02"));
    book.push(first);
    let mut second = Chapter::new("second", "二");
    second.push(Block::paragraph("【事件日期】arrival | 1901-05-02"));
    second.push(Block::paragraph("【事件日期】unsafe-route | 1901-05-05"));
    book.push(second);
    let original = book.clone();
    let report = analyze(&book);
    let editorial = report.editorial.event_dates.as_ref().unwrap();
    assert_eq!(editorial.valid_markers, 6);
    assert_eq!(editorial.conflicts[0].event_id, "unsafe-route");
    let arrivals = &editorial.single_date_events;
    assert_eq!(
        arrivals
            .iter()
            .map(|item| item.event_id.as_str())
            .collect::<Vec<_>>(),
        ["accident", "arrival", "departure"]
    );
    let arrival = &arrivals[1].claim;
    assert_eq!(arrival.anchor.chapter_id, "first");
    assert_eq!(arrival.anchor.source_span, Some(Span::new(20, 70)));
    let block =
        &book.chapters[arrival.anchor.chapter_index].blocks[arrival.anchor.block_index.unwrap()];
    assert_eq!(arrival.date_span.slice(&block.text), Some("1901-05-02"));
    let rendered = render_markdown(&report);
    let (_, timeline) = rendered.split_once("#### 单一有效日期的作者声明").unwrap();
    let (_, timeline) = timeline.split_once("不代表事实核验").unwrap();
    let (timeline, _) = timeline.split_once("#### 同一事件的多日期冲突").unwrap();
    assert!(timeline.find("accident").unwrap() < timeline.find("arrival").unwrap());
    assert!(timeline.find("arrival").unwrap() < timeline.find("departure").unwrap());
    assert_eq!(timeline.matches("arrival").count(), 1);
    assert!(!timeline.contains("unsafe-route"));
    assert!(timeline.contains("块内 UTF-8 字节"));
    assert_eq!(book, original);
}

#[test]
fn marker_limit_withholds_a_potentially_incomplete_single_date_timeline() {
    let mut book = Book::new(BookMeta::default());
    let mut chapter = Chapter::new("first", "一");
    for _ in 0..1024 {
        chapter.push(Block::paragraph("【事件日期】arrival | 1901-05-02"));
    }
    book.push(chapter);
    let complete_report = analyze(&book);
    assert!(render_markdown(&complete_report).contains("#### 单一有效日期的作者声明"));
    assert!(
        !complete_report
            .editorial
            .event_dates
            .as_ref()
            .unwrap()
            .truncated
    );
    book.chapters[0].push(Block::paragraph("【事件日期】arrival | 1901-05-03"));
    let partial_report = analyze(&book);
    assert!(
        partial_report
            .editorial
            .event_dates
            .as_ref()
            .unwrap()
            .truncated
    );
    let rendered = render_markdown(&partial_report);
    assert!(rendered.contains("暂不列出单一有效日期"));
    assert!(!rendered.contains("#### 单一有效日期的作者声明"));
}
