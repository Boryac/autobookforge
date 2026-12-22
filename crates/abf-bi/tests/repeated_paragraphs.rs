use abf_bi::{analyze, render_markdown};
use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};

#[test]
fn repeated_text_preserves_authored_spacing_and_does_not_direct_edits() {
    const REPEAT: &str = "The editor keeps:\tformatting, not just words.";
    let mut book = Book::new(BookMeta::default());
    let mut a = Chapter::new("a", "一");
    a.push(Block::paragraph(
        "The editor writes: now here in the margin.",
    ));
    a.push(Block::paragraph(REPEAT));
    a.push(Block::paragraph(REPEAT));
    let mut quoted = Block::paragraph(REPEAT);
    quoted.kind = BlockKind::Quote;
    a.push(quoted);
    book.push(a);
    let mut b = Chapter::new("b", "二");
    b.push(Block::paragraph(
        "The editor writes: nowhere in the margin.",
    ));
    b.push(Block::paragraph(REPEAT));
    book.push(b);
    let original = book.clone();

    let report = analyze(&book);
    assert_eq!(report.repeated_paragraphs.len(), 1);
    let repeated = &report.repeated_paragraphs[0];
    assert_eq!(repeated.text, REPEAT);
    assert_eq!(repeated.count, 3);
    assert_eq!(repeated.chapters, [0, 1]);
    let recommendation = report
        .suggestions
        .iter()
        .find(|s| s.kind == "repeated")
        .unwrap();
    assert!(recommendation.message.contains("人工复核"));
    assert!(!recommendation.message.contains("去重或改写"));
    assert!(render_markdown(&report).contains("检测到 1 处完全相同的段落"));
    assert_eq!(book, original);
}
