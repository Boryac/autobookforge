#![cfg(windows)]

use abf_export::EpubExporter;
use abf_ir::{Block, Book, BookMeta, Chapter};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::{Command, Output}};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for name in ["first.epub", "changed.epub", "invalid.epub", "plain.md", "witness.json"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn verifies_exact_epub_bytes_not_claimed_reader_behaviour() {
    let dir = std::env::temp_dir().join(format!("abf-reader-witness-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let root = &fixture.0;
    let export = |name, text| {
        let mut book = Book::new(BookMeta { title: "Synthetic local title".into(), language: Some("en-GB".into()), ..Default::default() });
        let mut chapter = Chapter::new("one", "One");
        chapter.push(Block::paragraph(text));
        book.push(chapter);
        EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en-GB")
            .export(&book, None, &root.join(name)).unwrap();
    };
    export("first.epub", "Local author paragraph.");
    export("changed.epub", "Changed author paragraph.");
    fs::write(root.join("invalid.epub"), b"Plain text with an EPUB extension").unwrap();
    fs::write(root.join("plain.md"), b"# Basic compatibility\n\nA paragraph.").unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).args(args).current_dir(root).output().unwrap();
    let decode = |out: Output| -> Value {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let before = fs::read(root.join("first.epub")).unwrap();
    let receipt = decode(run(&["compat", "first.epub", "--artifact-receipt"]));
    assert_eq!(receipt["artifact"]["epub_blake3"], abf_ir::content_fingerprint(&before));
    assert_eq!(receipt["artifact"]["epub_bytes"], before.len() as u64);
    assert_eq!(receipt["reader_outcomes_verified"], false);
    assert_eq!(receipt["publication_approved"], false);
    assert!(!receipt.to_string().contains("first.epub"));
    assert!(!receipt.to_string().contains("Synthetic local title"));

    let witness = json!({
        "schema_version": 1,
        "artifact": receipt["artifact"],
        "target": {"reader_id":"thorium","version":"3.1 synthetic","platform":"Windows 11 x64","workflow":"native_epub"},
        "method": "reported_reader_app",
        "observations": [{"feature":"epub3","status":"pass"},{"feature":"footnotes","status":"warn"}]
    });
    let card_path = root.join("witness.json");
    let write = |data: &Value| { fs::write(&card_path, serde_json::to_vec(data).unwrap()).unwrap(); };
    write(&witness);
    let card_before = fs::read(&card_path).unwrap();
    let inspected = decode(run(&["compat", "first.epub", "--reported-witness", "witness.json"]));
    assert_eq!(inspected["artifact_identity_verified"], true);
    assert_eq!(inspected["reader_outcomes_verified"], false);
    assert_eq!(inspected["evidence_kind"], "reported_only");
    assert_eq!(inspected["observations"], witness["observations"]);
    assert_eq!(inspected["publication_approved"], false);
    assert!(!inspected.to_string().contains("witness.json"));
    assert!(!inspected.to_string().contains("Local author paragraph"));
    assert_eq!(fs::read(&card_path).unwrap(), card_before);
    assert_eq!(fs::read(root.join("first.epub")).unwrap(), before);
    assert!(!run(&["compat", "changed.epub", "--reported-witness", "witness.json"]).status.success());

    let mut wrong = witness.clone();
    wrong["target"]["workflow"] = json!("converted_epub");
    write(&wrong);
    assert!(!run(&["compat", "first.epub", "--reported-witness", "witness.json"]).status.success());
    wrong = witness.clone();
    wrong["target"]["version"] = Value::Null;
    write(&wrong);
    assert!(!run(&["compat", "first.epub", "--reported-witness", "witness.json"]).status.success());
    wrong = witness.clone();
    wrong["observations"][1]["feature"] = json!("epub3");
    write(&wrong);
    assert!(!run(&["compat", "first.epub", "--reported-witness", "witness.json"]).status.success());
    assert!(!run(&["compat", "plain.md", "--artifact-receipt"]).status.success());
    assert!(!run(&["compat", "invalid.epub", "--artifact-receipt"]).status.success());
    let static_mode = run(&["compat", "plain.md"]);
    assert!(static_mode.status.success());
    let output = String::from_utf8_lossy(&static_mode.stdout);
    assert!(output.contains("epub3"));
    assert!(!output.contains("artifact_identity_verified"));
}
