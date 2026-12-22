use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

use abf_ir::content_fingerprint;
use abf_project::series::{SERIES_FILENAME, SERIES_SCHEMA};
use serde_json::Value;

const ONE: &str = "[book]\ntitle='PRIVATE FIRST'\n[style]\npreset='classic'\n[proofread]\nterms=[]\n[[chapters]]\nsource='DO-NOT-READ-first.md'\n";
const TWO: &str = "[book]\ntitle='PRIVATE SECOND'\n[style]\nbase_font_size=22\n[[chapters]]\nsource='DO-NOT-READ-second.md'\n";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("abf_series_batch_{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (dir, raw) in [("A", ONE), ("B", TWO)] {
            fs::create_dir(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("Bookfile.toml"), raw).unwrap();
        }
        Self(root)
    }

    fn pin_manifest(&self, second_pin: &str) -> (String, String) {
        let manifest = format!(
            concat!(
            "schema='{schema}'\nseries_id='book-series'\n",
            "[style]\npreset='classic'\nbase_font_size=18\n[proofread]\nterms=['PRIVATE TERM']\n",
            "[[books]]\nid='first'\nbookfile='A/Bookfile.toml'\nbookfile_blake3='{first}'\n",
            "[[books]]\nid='absent'\nbookfile='Never/Bookfile.toml'\nbookfile_blake3='{absent}'\n",
            "[[books]]\nid='second'\nbookfile='B/Bookfile.toml'\nbookfile_blake3='{second}'\n"
        ),
            schema = SERIES_SCHEMA,
            first = content_fingerprint(ONE.as_bytes()),
            absent = "0".repeat(64),
            second = second_pin
        );
        fs::write(self.0.join(SERIES_FILENAME), &manifest).unwrap();
        (content_fingerprint(manifest.as_bytes()), manifest)
    }

    fn cli(&self, pin: &str, ids: &[&str], batch: bool) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_abf-series-resolve"));
        if batch {
            command.arg("--batch");
        }
        command.arg(&self.0).arg(pin).args(ids).output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for dir in ["A", "B"] {
            let _ = fs::remove_file(self.0.join(dir).join("Bookfile.toml"));
            let _ = fs::remove_dir(self.0.join(dir));
        }
        let _ = fs::remove_file(self.0.join(SERIES_FILENAME));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn exact_native_cli_batch_keeps_child_defaults_and_never_opens_other_branches_or_prose() {
    let fixture = Fixture::new();
    let (pin, manifest) = fixture.pin_manifest(&content_fingerprint(TWO.as_bytes()));
    let response = fixture.cli(&pin, &["second", "first"], true);
    assert!(response.status.success(), "{:?}", response);
    let stdout = String::from_utf8(response.stdout).unwrap();
    for secret in ["PRIVATE", "Bookfile.toml", "DO-NOT-READ", "Never/"] {
        assert!(!stdout.contains(secret));
    }
    let batch: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(batch["series_id"], "book-series");
    assert_eq!(batch["manifest_blake3"], pin);
    assert_eq!(batch["unselected_book_count"], 1);
    assert_eq!(batch["export_started"], false);
    assert_eq!(batch["publication_approved"], false);
    let books = batch["books"].as_array().unwrap();
    assert_eq!(
        [books[0]["book_id"].as_str(), books[1]["book_id"].as_str()],
        [Some("first"), Some("second")]
    );
    assert_eq!(
        books[0]["inherited_fields"],
        serde_json::json!(["style.base_font_size"])
    );
    assert_eq!(
        books[0]["kept_child_fields"],
        serde_json::json!(["style.preset", "proofread.terms"])
    );
    assert_eq!(
        books[1]["inherited_fields"],
        serde_json::json!(["style.preset", "proofread.terms"])
    );
    assert_eq!(
        books[1]["kept_child_fields"],
        serde_json::json!(["style.base_font_size"])
    );
    for (book, id) in books.iter().zip(["first", "second"]) {
        let legacy = fixture.cli(&pin, &[id], false);
        assert!(legacy.status.success());
        assert_eq!(
            book["effective_bookfile_blake3"],
            content_fingerprint(&legacy.stdout)
        );
    }
    for ids in [
        vec![],
        vec!["first", "first"],
        vec!["first", "unknown"],
        vec!["first", "absent"],
    ] {
        let failed = fixture.cli(&pin, &ids, true);
        assert!(!failed.status.success());
        assert!(failed.stdout.is_empty());
    }
    let wrong_pin = fixture.cli(&"0".repeat(64), &["first"], true);
    assert!(!wrong_pin.status.success() && wrong_pin.stdout.is_empty());
    let selected_child = fixture.0.join("B/Bookfile.toml");
    fs::write(&selected_child, "Stale content").unwrap();
    let stale = fixture.cli(&pin, &["first", "second"], true);
    assert!(!stale.status.success() && stale.stdout.is_empty());
    assert!(fixture.cli(&pin, &["first"], true).status.success());
    fs::write(selected_child, TWO).unwrap();
    assert_eq!(
        fs::read_to_string(fixture.0.join(SERIES_FILENAME)).unwrap(),
        manifest
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("A/Bookfile.toml")).unwrap(),
        ONE
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("B/Bookfile.toml")).unwrap(),
        TWO
    );
    assert!(!fixture.0.join("Never").exists());
}
