use abf_bi::{analyze, build_entity_index, EntityDefinition, EntityIndexOptions, EntityKind};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

#[test]
fn configured_names_disambiguate_by_chapter_and_keep_shared_homonyms_unresolved() {
    let mut book = Book::new(BookMeta::default());
    for id in ["north", "south", "meeting"] {
        let mut chapter = Chapter::new(id, id);
        let mut line = Block::paragraph("灯暗了；林舟拿起蓝钥匙，林舟转身。");
        line.span = Some(Span::new(42, 160));
        chapter.push(line);
        chapter.push(Block::dialogue("林舟：今夜见。"));
        book.push(chapter);
    }
    book.chapters[0].push(Block::paragraph("【术语】罗盘：用来指路"));
    book.chapters[1].push(Block::paragraph("罗盘在这里。"));
    let options = EntityIndexOptions {
        definitions: vec![
            EntityDefinition {
                id: "north-lin".into(),
                kind: EntityKind::Character,
                label: "林舟".into(),
                aliases: vec![],
                chapter_ids: vec!["north".into(), "meeting".into()],
            },
            EntityDefinition {
                id: "south-lin".into(),
                kind: EntityKind::Character,
                label: "林舟".into(),
                aliases: vec![],
                chapter_ids: vec!["south".into(), "meeting".into()],
            },
            EntityDefinition {
                id: "blue-key".into(),
                kind: EntityKind::Term,
                label: "蓝钥匙".into(),
                aliases: vec!["旧钥匙".into()],
                chapter_ids: vec![],
            },
            EntityDefinition {
                id: "any-key".into(),
                kind: EntityKind::Term,
                label: "钥匙".into(),
                aliases: vec![],
                chapter_ids: vec![],
            },
        ],
        ..Default::default()
    };
    let result = build_entity_index(&book, &options).unwrap();
    let north = result.mentions_at(0, 0);
    assert_eq!(north.len(), 3);
    assert_eq!(north[0].candidate_ids, vec!["north-lin"]);
    assert_eq!(north[1].candidate_ids, vec!["blue-key"]);
    assert_eq!(north[2].candidate_ids, vec!["north-lin"]);
    assert_eq!(north[0].anchor.chapter_id, "north");
    assert_eq!(north[0].anchor.source_span, Some(Span::new(42, 160)));
    let range = north[0].start_byte..north[0].end_byte;
    assert_eq!(&book.chapters[0].blocks[0].text[range], "林舟");
    assert_eq!(north[0].start_utf16, 4);
    assert_eq!(north[0].end_utf16, 6);
    let south = result.mentions_at(1, 0);
    assert_eq!(south[0].candidate_ids, vec!["south-lin"]);
    let meeting = result.mentions_at(2, 0);
    assert_eq!(meeting[0].candidate_ids, vec!["north-lin", "south-lin"]);
    assert!(meeting[0].is_ambiguous());
    assert_eq!(result.mentions_for("north-lin").count(), 6);
    assert_eq!(result.mentions_for("any-key").count(), 0);
    assert_eq!(result.mentions_at(0, 2)[0].surface, "罗盘");
    assert_eq!(
        result.mentions_at(1, 2)[0].candidate_ids,
        result.mentions_at(0, 2)[0].candidate_ids
    );
}

#[test]
fn ids_do_not_depend_on_insert_order_and_duplicate_ids_are_rejected() {
    let mut book = Book::new(BookMeta::default());
    let mut a = Chapter::new("same", "甲");
    a.push(Block::dialogue("Alex：Hello"));
    a.push(Block::paragraph("Alexandra met Alex."));
    book.push(a);
    let mut b = Chapter::new("same", "乙");
    b.push(Block::dialogue("李溪：早"));
    book.push(b);
    let report = analyze(&book);
    let index = &report.entity_index;
    assert_eq!(index.mentions_at(0, 1).len(), 1);
    assert_eq!(index.mentions_at(0, 1)[0].surface, "Alex");
    assert_ne!(
        index.mentions_at(0, 0)[0].candidate_ids,
        index.mentions_at(1, 0)[0].candidate_ids
    );
    let mut reordered = book.clone();
    reordered.chapters.reverse();
    let reordered_index = build_entity_index(&reordered, &Default::default()).unwrap();
    assert_eq!(
        index.mentions_at(0, 0)[0].candidate_ids,
        reordered_index.mentions_at(1, 0)[0].candidate_ids
    );
    let base = EntityDefinition {
        id: "duplicate".into(),
        kind: EntityKind::Character,
        label: "Alex".into(),
        aliases: vec![],
        chapter_ids: vec![],
    };
    assert!(build_entity_index(
        &book,
        &EntityIndexOptions {
            definitions: vec![base.clone(), base],
            ..Default::default()
        }
    )
    .is_err());
    let truncated = build_entity_index(
        &book,
        &EntityIndexOptions {
            max_mentions: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(truncated.truncated);
    assert_eq!(truncated.mentions.len(), 1);
}
