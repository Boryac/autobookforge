use abf_bi::analyze;
use abf_ir::{Block, Book, BookMeta, Chapter};

#[test]
fn sentence_metrics_count_content_not_individual_terminal_marks() {
    let cases = [
        ("等等？！别走……后来呢", 3),
        ("他说：“走吧！” 　", 1),
        ("上卷；下卷", 2),
        ("Really!? Yes!", 2),
        ("　……？！ ” 】", 0),
        ("正在途中", 1),
    ];
    let mut book = Book::new(BookMeta::default());
    for (i, (text, _)) in cases.iter().enumerate() {
        let mut chapter = Chapter::new(format!("chapter-{i}"), "本章");
        chapter.push(Block::paragraph(*text));
        book.push(chapter);
    }
    let original = book.clone();
    let report = analyze(&book);
    for (i, (text, sentences)) in cases.iter().enumerate() {
        let expected = if *sentences == 0 {
            0.0
        } else {
            (10.0 * text.chars().count() as f32 / *sentences as f32).round() / 10.0
        };
        assert_eq!(report.chapters[i].avg_sentence_len, expected, "{text:?}");
    }
    assert_eq!(book, original);
}

#[test]
fn a_long_sentence_does_not_get_a_shorter_score_from_emphasis() {
    let mut book = Book::new(BookMeta::default());
    let mut chapter = Chapter::new("chapter", "本章");
    chapter.push(Block::heading(2, "不应计入句长".repeat(20)));
    chapter.push(Block::paragraph(format!("{}？！", "甲".repeat(48))));
    book.push(chapter);
    let report = analyze(&book);
    assert_eq!(report.chapters[0].avg_sentence_len, 50.0);
    assert_eq!(report.readability, 0.0);
    assert!(report.suggestions.iter().any(|s| s.kind == "long_sentence"));
}
