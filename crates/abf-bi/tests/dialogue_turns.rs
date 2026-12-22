use abf_bi::{analyze, analyze_dialogue_turns, render_markdown, DialogueCoverage};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

#[test]
fn attributed_turns_do_not_count_prose_mentions_or_merge_literal_names() {
    let mut book = Book::new(BookMeta::default());
    let mut first = Chapter::new("a", "First");
    let mut line = Block::dialogue("林：unrecorded private prose");
    line.span = Some(Span::new(8, 40));
    first.push(line);
    first.push(Block::paragraph("林：this is not a dialogue block. 林"));
    first.push(Block::dialogue("林："));
    first.push(Block::dialogue("林老师：Another turn."));
    let mut second = Chapter::new("b", "Second");
    second.push(Block::dialogue("林: Visible source turn"));
    book.push(first);
    book.push(second);
    book.push(Chapter::new("c", "Third"));
    let before = format!("{book:?}");
    let result = analyze(&book);
    let r = &result.editorial.dialogue_turns;
    assert_eq!(r.coverage, DialogueCoverage::SomeAttributed);
    assert_eq!((r.dialogue_blocks, r.attributed), (4, 3));
    assert_eq!(r.speakers[0].label, "林");
    assert_eq!((r.speakers[0].turns, r.speakers[0].chapter_count), (2, 2));
    assert_eq!(
        r.speakers[0].first_anchors[0].source_span,
        Some(Span::new(8, 40))
    );
    assert_eq!(r.speakers[0].last_anchor.chapter_id, "b");
    assert_eq!(
        r.chapters[0]
            .first_unattributed
            .as_ref()
            .unwrap()
            .block_index,
        Some(2)
    );
    assert_eq!(r.chapters[2].coverage, DialogueCoverage::NoDialogue);
    assert!(!format!("{r:?}").contains("unrecorded private prose"));
    assert!(render_markdown(&result).contains("原文标明的对白轮次"));
    assert_eq!(format!("{book:?}"), before);
}

#[test]
fn missing_speaker_is_not_absent_dialogue_and_duplicate_chapters_hold() {
    let mut b = Book::new(BookMeta::default());
    assert_eq!(
        analyze_dialogue_turns(&b).coverage,
        DialogueCoverage::NoDialogue
    );
    let mut ch = Chapter::new("c", "Chapter");
    ch.push(Block::dialogue("「Anonymous」"));
    ch.push(Block::dialogue("123: Not a label"));
    b.push(ch.clone());
    assert_eq!(
        analyze_dialogue_turns(&b).coverage,
        DialogueCoverage::UnattributedOnly
    );
    b.push(ch);
    let r = analyze_dialogue_turns(&b);
    assert_eq!(r.coverage, DialogueCoverage::AmbiguousChapterIds);
    assert!(r.chapters.is_empty());
}

#[test]
fn anchors_are_bounded_and_speaker_cap_does_not_report_false_partial_totals() {
    let mut b = Book::new(BookMeta::default());
    let mut ch = Chapter::new("c", "Chapter");
    for _ in 0..9 {
        ch.push(Block::dialogue("Agent: Explicit turn"));
    }
    b.push(ch);
    let r = analyze_dialogue_turns(&b);
    assert_eq!(r.coverage, DialogueCoverage::AllAttributed);
    assert_eq!(r.speakers[0].turns, 9);
    assert_eq!(r.speakers[0].first_anchors.len(), 6);
    assert_eq!(r.speakers[0].last_anchor.block_index, Some(8));
    for i in 0..513 {
        b.chapters[0].push(Block::dialogue(format!("Speaker{i}: Explicit turn")));
    }
    let r = analyze_dialogue_turns(&b);
    assert_eq!(r.coverage, DialogueCoverage::LimitExceeded);
    assert!(r.speakers.is_empty() && r.chapters.is_empty());
}

#[test]
fn authored_ideographic_space_uses_the_same_literal_speaker_as_colon() {
    let mut book = Book::new(BookMeta::default());
    let mut first = Chapter::new("a", "一");
    first.push(Block::paragraph("书童　这不是舞台对白。"));
    first.push(
        Block::dialogue("书童　核对：不要将这句正文写进轮次摘要。").with_span(Span::new(10, 77)),
    );
    first.push(Block::dialogue("书童　　"));
    let mut second = Chapter::new("b", "二");
    second.push(Block::dialogue("书童：好。"));
    second.push(Block::dialogue("123　无角色名。"));
    book.push(first);
    book.push(second);
    let original = book.clone();

    let report = analyze(&book);
    let dialogue = &report.editorial.dialogue_turns;
    assert_eq!(dialogue.coverage, DialogueCoverage::SomeAttributed);
    assert_eq!((dialogue.dialogue_blocks, dialogue.attributed), (4, 2));
    assert_eq!(dialogue.speakers.len(), 1);
    let speaker = &dialogue.speakers[0];
    assert_eq!(speaker.label, "书童");
    assert_eq!((speaker.turns, speaker.chapter_count), (2, 2));
    assert_eq!(speaker.first_anchors[0].block_index, Some(1));
    assert_eq!(
        speaker.first_anchors[0].source_span,
        Some(Span::new(10, 77))
    );
    assert_eq!(speaker.last_anchor.chapter_id, "b");
    assert_eq!(
        dialogue.chapters[0]
            .first_unattributed
            .as_ref()
            .unwrap()
            .block_index,
        Some(2)
    );
    let md = render_markdown(&report);
    let (_, summary) = md.split_once("## 原文标明的对白轮次").unwrap();
    assert!(summary.contains("书童：2 轮，2 章"));
    assert!(!summary.contains("不要将这句正文写进轮次摘要"));
    assert_eq!(book, original);
}
