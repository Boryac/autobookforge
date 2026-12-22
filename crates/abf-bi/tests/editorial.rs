use abf_bi::{analyze, analyze_with_options, render_markdown, BiOptions, TermRule};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

#[test]
fn indexes_real_mentions_instead_of_inventing_relationships() {
    let mut book = Book::new(BookMeta {
        title: "归海".into(),
        subject: Some("小说".into()),
        ..Default::default()
    });
    let mut first = Chapter::new("arrive", "抵达");
    first.push(Block::dialogue("小林：你好。"));
    first.push(Block::dialogue("阿澄：你好。"));
    first.push(Block::paragraph("小林和阿澄见面。小林微笑。"));
    first.blocks[2].span = Some(Span::new(50, 90));
    first.push(Block::paragraph("【时间】清晨"));
    first.push(Block::paragraph("【场景】灯塔"));
    first.push(Block::paragraph("【伏笔】蓝钥匙"));
    first.push(Block::paragraph("雨伞和雨傘。警戒。"));
    book.push(first);
    let mut second = Chapter::new("depart", "告别");
    second.push(Block::paragraph("【回收】蓝钥匙"));
    second.push(Block::paragraph("阿澄忧伤，戴上围巾。"));
    book.push(second);

    let options = BiOptions {
        terms: vec![TermRule {
            preferred: "雨伞".into(),
            variants: vec!["雨傘".into()],
        }],
        watch_terms: vec!["警戒".into()],
        ..Default::default()
    };
    let report = analyze_with_options(&book, &options);
    let editor = &report.editorial;
    let character = editor.characters.iter().find(|c| c.name == "小林").unwrap();
    assert_eq!(character.count, 3);
    assert_eq!(character.evidence[1].anchor.chapter_id, "arrive");
    assert_eq!(character.evidence[1].anchor.block_index, Some(2));
    assert_eq!(
        character.evidence[1].anchor.source_span,
        Some(Span::new(50, 90))
    );
    assert_eq!(editor.cooccurrences[0].count, 1);
    assert_eq!(editor.timeline[0].label, "清晨");
    assert_eq!(editor.scenes[0].label, "灯塔");
    assert_eq!(
        editor.foreshadowing[0].payoffs[0].anchor.chapter_id,
        "depart"
    );
    assert_eq!(editor.terms[0].variants[0].value, "雨傘");
    assert_eq!(editor.watch_hits[0].evidence[0].anchor.block_index, Some(6));
    assert!(editor.mood[0].positive > 0 && editor.mood[1].negative > 0);
    assert!(report.marketing.title_candidates.contains(&"归海".into()));
    assert_eq!(
        report.marketing.audience_profile,
        "喜欢人物与情节叙事的读者"
    );
    assert!(render_markdown(&report).contains("灯塔"));
    assert!(analyze(&book).editorial.watch_hits.is_empty());
}

#[test]
fn suggestions_point_to_blocks_and_boundaries_without_altering_manuscript() {
    let mut book = Book::new(BookMeta::default());
    for i in 0..4 {
        let mut ch = Chapter::new(format!("c{i}"), format!("章节{i}"));
        ch.push(Block::paragraph("有风。".repeat(800)));
        if i == 2 {
            ch.push(Block::paragraph("【场景】码头"));
        }
        book.push(ch);
    }
    let original = book.clone();
    let report = analyze(&book);
    let cut = report
        .editorial
        .structure
        .iter()
        .find(|s| s.kind == "volume_break")
        .unwrap();
    assert_eq!(cut.anchor.chapter_id, "c2");
    assert!(cut.rationale.contains("平衡"));
    assert_eq!(book, original);
}


#[test]
fn marketing_draft_uses_metadata_without_promoting_private_opening() {
    let mut book = Book::new(BookMeta {
        title: "归海".into(),
        subtitle: Some("航线笔记".into()),
        description: Some("从已记录的航线整理成册。".into()),
        subject: Some("nonfiction".into()),
        ..Default::default()
    });
    let mut ch = Chapter::new("opening", "开端");
    ch.push(Block::paragraph("仅供编辑审阅的开篇原文。"));
    book.push(ch);
    let original = book.clone();

    let report = analyze(&book);
    assert_eq!(report.marketing.title_candidates, ["归海", "归海：航线笔记"]);
    assert_eq!(report.marketing.description_candidates, ["从已记录的航线整理成册。"]);
    assert_eq!(report.marketing.audience_profile, "根据主题和样章再确认目标读者");
    assert_eq!(report.marketing.channel_suggestions, ["先核对对应体裁的出版社投稿须知"]);
    let rendered = render_markdown(&report);
    let (_, marketing) = rendered.split_once("## 宣发草稿与投稿方向").unwrap();
    assert!(marketing.contains("从已记录的航线整理成册。"));
    assert!(!marketing.contains("仅供编辑审阅的开篇原文。"));
    assert_eq!(book, original);
}

#[test]
fn marketing_subject_guidance_is_exact_and_neutral_for_ambiguous_values() {
    let cases = [
        ("小说", "喜欢人物与情节叙事的读者"),
        (" Fiction ", "喜欢人物与情节叙事的读者"),
        ("教材", "希望系统学习相关主题的读者"),
        ("学术", "相关领域的研究与专业读者"),
        ("小说与学术研究", "根据主题和样章再确认目标读者"),
        ("非小说", "根据主题和样章再确认目标读者"),
        ("non-fiction", "根据主题和样章再确认目标读者"),
        ("", "根据主题和样章再确认目标读者"),
    ];
    for (subject, expected) in cases {
        let book = Book::new(BookMeta {
            subject: Some(subject.into()),
            ..Default::default()
        });
        assert_eq!(analyze(&book).marketing.audience_profile, expected, "{subject:?}");
    }
}
