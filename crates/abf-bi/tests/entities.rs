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

#[test]
fn protected_technical_literals_are_not_entity_mentions_but_prose_and_quoted_names_are() {
    use abf_ir::BlockKind;

    let mut book = Book::new(BookMeta::default());
    let mut main = Chapter::new("north", "Main");
    let prose = "🙂 林舟从外面走来，\x60林舟\x60 与「林舟」是原话。";
    main.push(Block::paragraph(prose).with_span(Span::new(20, 20 + prose.len())));
    main.push(Block::paragraph("~~~text\r\n林舟\r\n~~~"));
    main.push(Block::paragraph(
        "| 林舟 | 名称 |\n| --- | --- |\n| 林舟 | 示例 |",
    ));
    main.push(Block {
        kind: BlockKind::Quote,
        ..Block::paragraph("【术语】误作新条：这是引文。")
    });
    main.push(Block::paragraph("【术语】公开词：作者确实登记。"));
    main.push(Block::dialogue("林舟：我到了。"));
    book.push(main);
    let mut other = Chapter::new("south", "Other");
    other.push(Block::paragraph("林舟是另一个人的名字。"));
    book.push(other);

    let options = EntityIndexOptions {
        definitions: vec![EntityDefinition {
            id: "lin".into(),
            kind: EntityKind::Character,
            label: "林舟".into(),
            aliases: Vec::new(),
            chapter_ids: vec!["north".into()],
        }],
        ..EntityIndexOptions::default()
    };
    let before = book.clone();
    let report = build_entity_index(&book, &options).unwrap();
    let hits = report.mentions_at(0, 0);
    assert_eq!(hits.len(), 2);
    for (mention, expected) in hits
        .iter()
        .zip([prose.find("林舟").unwrap(), prose.rfind("林舟").unwrap()])
    {
        assert_eq!(mention.start_byte, expected);
        assert_eq!(mention.end_byte, expected + "林舟".len());
        assert_eq!(
            mention.start_utf16,
            prose[..expected].encode_utf16().count()
        );
        assert_eq!(mention.end_utf16, mention.start_utf16 + 2);
        assert_eq!(
            mention.anchor.source_span,
            Some(Span::new(20, 20 + prose.len()))
        );
        assert_eq!(mention.candidate_ids, vec!["lin"]);
    }
    assert!(report.mentions_at(0, 1).is_empty() && report.mentions_at(0, 2).is_empty());
    assert!(report.mentions_at(1, 0).is_empty());
    assert_eq!(report.mentions_at(0, 5)[0].surface, "林舟");
    assert!(report.entries.iter().all(|entry| entry.label != "误作新条"));
    assert!(report.entries.iter().any(|entry| entry.label == "公开词"));

    let default = analyze(&book).entity_index;
    assert_eq!(default.mentions_at(0, 0).len(), 2);
    assert!(default.mentions_at(0, 1).is_empty());
    assert!(default
        .entries
        .iter()
        .all(|entry| entry.label != "误作新条"));
    assert_eq!(book, before);
}
