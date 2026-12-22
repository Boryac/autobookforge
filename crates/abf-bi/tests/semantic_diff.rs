use abf_bi::{compare_book_versions, ChangeKind};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};
fn chapter(id: &str, title: &str, paragraphs: &[&str]) -> Chapter {
    let mut c = Chapter::new(id, title);
    c.blocks = paragraphs.iter().map(|p| Block::paragraph(*p)).collect();
    c
}
#[test]
fn metadata_rename_reorder_and_isolated_content_changes_use_explicit_ids() {
    let mut a = Book::new(BookMeta {
        title: "旧书名".into(),
        author: Some("林舟".into()),
        ..Default::default()
    });
    a.push(chapter(
        "one",
        "到达",
        &["幕开始。", "他敲门。", "屋内亮灯。"],
    ));
    a.push(chapter("two", "告别", &["返回码头。"]));
    a.push(chapter("old-id", "同名章", &["不能靠标题猜测。"]));
    let mut b = Book::new(BookMeta {
        title: "新书名".into(),
        author: Some(" 林舟 ".into()),
        ..Default::default()
    });
    b.push(chapter("two", "别离", &["返回码头。"]));
    b.push(chapter(
        "one",
        "到达",
        &["幕开始。", "她按门铃。", "屋内亮灯。"],
    ));
    b.push(chapter("new-id", "同名章", &["不能靠标题猜测。"]));
    let d = compare_book_versions(&a, &b).unwrap();
    assert_eq!(
        d.metadata
            .iter()
            .map(|m| m.field.as_str())
            .collect::<Vec<_>>(),
        vec!["title"]
    );
    let one = d.chapters.iter().find(|c| c.id == "one").unwrap();
    assert!(one.reordered);
    assert_eq!(one.before.as_ref().unwrap().index, 0);
    assert_eq!(one.after.as_ref().unwrap().index, 1);
    let edit = &one.blocks[0];
    assert_eq!(edit.kind, ChangeKind::Modified);
    assert_eq!(edit.before.as_ref().unwrap().index, 1);
    assert_eq!(edit.changed_fields, vec!["text"]);
    let two = d.chapters.iter().find(|c| c.id == "two").unwrap();
    assert!(two.renamed);
    assert!(d
        .chapters
        .iter()
        .any(|c| c.id == "old-id" && c.kind == ChangeKind::Removed));
    assert!(d
        .chapters
        .iter()
        .any(|c| c.id == "new-id" && c.kind == ChangeKind::Added));
}
#[test]
fn duplicates_remain_ambiguous_and_exact_block_reorders_are_located() {
    let mut a = Book::default();
    a.push(chapter("same", "同名1", &["不同内容。"]));
    a.push(chapter("same", "同名2", &["再次出现。"]));
    a.push(chapter(
        "reorder",
        "重排",
        &["第一句。", "第二句。", "重复。", "重复。"],
    ));
    let mut b = Book::default();
    b.push(chapter("same", "同名1", &["再次出现。"]));
    b.push(chapter(
        "reorder",
        "重排",
        &["第二句。", "第一句。", "重复。"],
    ));
    let d = compare_book_versions(&a, &b).unwrap();
    assert_eq!(d.ambiguous_chapters[0].chapter_id, "same");
    assert_eq!(d.ambiguous_chapters[0].before_indices, vec![0, 1]);
    assert_eq!(d.ambiguous_chapters[0].after_indices, vec![0]);
    assert!(!d.chapters.iter().any(|c| c.id == "same"));
    let ch = &d.chapters[0];
    assert_eq!(ch.ambiguous_blocks.len(), 1);
    assert_eq!(ch.ambiguous_blocks[0].before_indices, vec![2, 3]);
    assert_eq!(ch.ambiguous_blocks[0].after_indices, vec![2]);
    assert_eq!(ch.blocks.iter().filter(|b| b.reordered).count(), 2);
}
#[test]
fn offsets_and_prose_spacing_ignored_but_verse_and_translation_changes_count() {
    let mut a = Book::default();
    let mut c = chapter("id", "标题", &[" Hello   world ", "尾声"]);
    c.blocks[0].span = Some(Span::new(10, 80));
    c.push(Block::verse(["上一行。", "下一行。"]));
    a.push(c);
    let mut b = a.clone();
    b.chapters[0].blocks[0].text = "Hello world".into();
    b.chapters[0].blocks[0].span = Some(Span::new(120, 200));
    assert!(compare_book_versions(&a, &b).unwrap().chapters.is_empty());
    b.chapters[0].blocks[2].text = "上一行。 下一行。".into();
    b.chapters[0].blocks[2].translation = Some("New translation".into());
    let d = compare_book_versions(&a, &b).unwrap();
    assert_eq!(
        d.chapters[0].blocks[0].changed_fields,
        vec!["text", "translation"]
    );
}
