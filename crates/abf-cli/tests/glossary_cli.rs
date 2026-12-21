#![cfg(windows)]

use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("abf-glossary-{}-{n}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .args(["glossary", "book.md"])
            .args(flags)
            .output()
            .unwrap()
    }
    fn dictionary(&self, value: Value) {
        fs::write(
            self.0.join("terms.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for n in ["book.md", "terms.json"] {
            let _ = fs::remove_file(self.0.join(n));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn report(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
fn actual_glossary_cli_resolves_only_explicit_dictionary_anchors_without_writing() {
    let f = Fixture::new();
    let source = "# Opening\n\n😀 星桥与桥。 KEEP_PRIVATE_PROSE\n\n# Ending\n\n桥至。\n";
    let file = f.0.join("book.md");
    fs::write(&file, source).unwrap();
    let chapters = report(f.run(&[]));
    let a = chapters["chapters"][0]["chapter_id"].as_str().unwrap();
    let b = chapters["chapters"][1]["chapter_id"].as_str().unwrap();
    f.dictionary(json!({"schema_version":1,"terms":[
      {"id":"star","preferred":"星桥","aliases":["桥"],"chapter_ids":[]},
      {"id":"other","preferred":"南桥","aliases":["桥"],"chapter_ids":[a]}
    ]}));
    let r = report(f.run(&["--dictionary", "terms.json"]));
    let hits = r["matches"].as_array().unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0]["form"], "preferred");
    assert_eq!(hits[0]["block_utf8"], json!([5, 11]));
    assert_eq!(hits[0]["block_utf16"], json!([3, 5]));
    assert_eq!(hits[1]["form"], "unresolved");
    assert_eq!(hits[1]["candidate_ids"].as_array().unwrap().len(), 2);
    assert_eq!(hits[2]["form"], "alias");
    assert_eq!(hits[2]["anchor"]["chapter_id"], b);
    assert!(!r.to_string().contains("KEEP_PRIVATE_PROSE"));
    assert_eq!(fs::read_to_string(file).unwrap(), source);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 2);
}

#[test]
fn strict_dictionary_schema_and_unknown_scope_never_echo_prose() {
    let f = Fixture::new();
    fs::write(f.0.join("book.md"), "# Only\n\nPRIVATE_BODY").unwrap();
    for val in [
        json!({"schema_version":1,"terms":[{"id":"safe","preferred":"Term","aliases":[],"chapter_ids":["no-such-chapter"]}]}),
        json!({"schema_version":1,"terms":[{"id":"safe","preferred":"Term","aliases":[],"chapter_ids":[],"rewrite":true}]}),
        json!({"schema_version":1,"terms":[{"id":"safe","preferred":"Term","aliases":["Alias","Alias"],"chapter_ids":[]}]}),
    ] {
        f.dictionary(val);
        let out = f.run(&["--dictionary", "terms.json"]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_BODY"));
    }
}
