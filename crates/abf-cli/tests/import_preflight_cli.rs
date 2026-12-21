use serde_json::Value;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn good(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn import_preflight_reports_metadata_and_observed_notes_without_extracting_assets() {
    use abf_export::EpubExporter;
    use abf_ir::{Block, Book, BookMeta, Chapter};
    use abf_layout::LayoutSettings;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("abf-import-cli-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let src = dir.join("sample.epub");
    let mut book = Book::new(BookMeta {
        title: "Synthetic import".into(),
        author: Some("Fixture author".into()),
        language: Some("en-GB".into()),
        rights: Some("Sample only".into()),
        ..Default::default()
    });
    let mut chapter = Chapter::new("intro", "Opening");
    chapter.push(Block::paragraph("Text with attached note[^1]."));
    chapter.push(Block::paragraph("[^1]: Synthetic definition."));
    book.push(chapter);
    EpubExporter::new("", "abf", LayoutSettings::default(), "en-GB")
        .export(&book, None, &src)
        .unwrap();
    let original = std::fs::read(&src).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&dir)
            .arg("import-preflight")
            .args(args)
            .output()
            .unwrap()
    };
    let report = good(run(&["sample.epub", "--out", "plan.json"]));
    assert_eq!(report["status"], "review_required");
    assert_eq!(report["source"]["kind"], "epub");
    assert_eq!(
        report["source"]["fingerprint_blake3"],
        abf_ir::content_fingerprint(&original)
    );
    assert_eq!(report["metadata"]["title"], "Synthetic import");
    assert_eq!(report["metadata"]["author"], "Fixture author");
    assert_eq!(report["metadata"]["language"], "en-GB");
    assert_eq!(report["metadata"]["rights"], "Sample only");
    let chapters = report["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 1);
    assert_eq!(chapters[0]["title"], "Opening");
    assert_eq!(
        chapters[0]["normalized_note_markers"],
        serde_json::json!({
            "definition_ids": [1],
            "reference_count": 1,
            "unresolved_reference_ids": [],
            "orphan_definition_ids": []
        })
    );
    assert!(chapters[0].get("canonical_note_review").is_none());
    assert_eq!(report["handoff"]["report_is_studio_draft"], false);
    assert_eq!(report["issues"][0]["code"], "epub_not_full_fidelity");
    let plan = dir.join("plan.json");
    let before = std::fs::read(&plan).unwrap();
    assert!(!String::from_utf8_lossy(&before).contains("Synthetic definition"));
    assert!(!run(&["sample.epub", "--out", "plan.json"]).status.success());
    assert!(!run(&["sample.epub", "--out", "sample.epub"])
        .status
        .success());
    assert_eq!(std::fs::read(&plan).unwrap(), before);
    assert_eq!(std::fs::read(&src).unwrap(), original);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::write(dir.join("invalid.epub"), b"not a ZIP").unwrap();
    assert!(!run(&["invalid.epub", "--out", "invalid-plan.json"])
        .status
        .success());
    assert!(!dir.join("invalid-plan.json").exists());
    let text = dir.join("notes.txt");
    let source = "# Chapter\r\n\r\nBody reference[^4] and missing[^9], again[^9].\r\n\r\n[^4] A legacy explicit definition.\r\n";
    std::fs::write(&text, source).unwrap();
    let canonical = good(run(&["notes.txt", "--canonical-note-review"]));
    let row = &canonical["chapters"][0]["canonical_note_review"];
    assert_eq!(row["definition_ids"], serde_json::json!([4]));
    assert_eq!(row["reference_count"], 3);
    assert_eq!(row["unresolved_reference_ids"], serde_json::json!([9]));
    assert_eq!(row["unresolved_locations"].as_array().unwrap().len(), 2);
    assert_eq!(row["coverage_limited"], false);
    assert!(!row.to_string().contains("A legacy explicit definition."));
    assert_eq!(std::fs::read_to_string(&text).unwrap(), source);
    let oversized = dir.join("oversized.epub");
    std::fs::File::create(&oversized)
        .unwrap()
        .set_len(32 * 1024 * 1024 + 1)
        .unwrap();
    let denied = run(&["oversized.epub", "--out", "oversized-plan.json"]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("exceeds size limit"));
    assert!(!dir.join("oversized-plan.json").exists());
    let expanded = dir.join("expanded.epub");
    let mut long_book = Book::new(BookMeta {
        title: "Synthetic expansion boundary".into(),
        ..Default::default()
    });
    let mut long_chapter = Chapter::new("long", "Long");
    long_chapter.push(Block::paragraph("synthetic ".repeat(900_000)));
    long_book.push(long_chapter);
    EpubExporter::new("", "abf", LayoutSettings::default(), "en-GB")
        .export(&long_book, None, &expanded)
        .unwrap();
    assert!(std::fs::metadata(&expanded).unwrap().len() < 1024 * 1024);
    let denied = run(&["expanded.epub", "--out", "expanded-plan.json"]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("EPUB 解压文本超过上限"));
    assert!(!dir.join("expanded-plan.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
