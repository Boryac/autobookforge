//! 端到端：用 abf-export 生成 EPUB，再用 abf-a11y 探针 + 规则引擎核验可达性。

use abf_a11y::{A11yInput, A11yReport, EpubProbe, RuleStatus};
use abf_export::{AccessibilityMetadata, EpubExporter};
use abf_ir::{Block, Book, BookMeta, Chapter};
use abf_layout::LayoutSettings;

fn sample_book() -> Book {
    let mut b = Book::new(BookMeta {
        title: "可达性样书".into(),
        author: Some("作者".into()),
        language: Some("zh-CN".into()),
        ..Default::default()
    });
    let mut ch = Chapter::new("ch0", "第一章");
    ch.blocks = vec![Block::heading(1, "第一章"), Block::paragraph("正文一。")];
    b.push(ch);
    let mut ch2 = Chapter::new("ch1", "第二章");
    ch2.blocks = vec![Block::heading(1, "第二章"), Block::paragraph("正文二。")];
    b.push(ch2);
    b
}

#[test]
fn exported_epub_is_probeable_and_conformant() {
    let book = sample_book();
    let mut out = std::env::temp_dir();
    out.push(format!("abf_a11y_e2e_{}.epub", std::process::id()));

    let exporter = EpubExporter::new("p{orphans:2;}", "abf-cjk", LayoutSettings::default(), "zh-CN")
        .with_accessibility(AccessibilityMetadata::for_book(&book.meta.title));
    exporter
        .export(&book, Some("<svg/>"), &out)
        .expect("EPUB 导出成功");

    let probe = EpubProbe::inspect(&out).expect("探针成功");
    assert_eq!(probe.language.as_deref(), Some("zh-CN"));
    assert_eq!(probe.spine_len, 2);
    assert!(probe.nav_present);
    assert!(probe.all_titles_present);
    assert_eq!(probe.images_without_alt, 0);
    assert!(probe.missing_meta.is_empty(), "missing={:?}", probe.missing_meta);

    let input = A11yInput::new(book, "simple").with_epub(probe);
    let report = A11yReport::build(&input);
    let meta = report
        .findings
        .iter()
        .find(|f| f.rule_id == "discovery-metadata")
        .unwrap();
    assert_eq!(meta.status, RuleStatus::Pass);
    assert!(report.conformant(), "verdicts={:?}", report.verdicts);

    let _ = std::fs::remove_file(&out);
}
