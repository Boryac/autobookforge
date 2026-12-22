use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn compare(a: &PathBuf, b: &PathBuf) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf"))
        .arg("compare-bookfiles")
        .arg(a)
        .arg(b)
        .output()
        .unwrap()
}

#[test]
fn comparing_two_manifests_reports_only_declared_changes_without_following_or_disclosing_references(
) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("abf-manifest-diff-{}-{nonce}", std::process::id()));
    fs::create_dir(&d).unwrap();
    let a = d.join("old.toml");
    let b = d.join("new.toml");
    let old = r#"[book]
title = "PRIVATE_TITLE_ABC"
[assets]
cover = "../../PRIVATE_COVER_ABC"
[[chapters]]
source = "../../PRIVATE_SOURCE_ABC"
title = "PRIVATE_CHAPTER_ABC"
[[chapters]]
source = "missing.md"
[[chapters]]
source = "repeated.txt"
[[chapters]]
source = "repeated.txt"
"#;
    let new = r#"[book]
title = "PRIVATE_TITLE_NEW"
[style]
base_font_size = 20
[assets]
cover = "../../PRIVATE_COVER_NEW"
[[chapters]]
source = "missing.md"
[[chapters]]
source = "../../PRIVATE_SOURCE_ABC"
title = "PRIVATE_CHAPTER_NEW"
[[chapters]]
source = "repeated.txt"
[[chapters]]
source = "inserted.md"
"#;
    fs::write(&a, old).unwrap();
    fs::write(&b, new).unwrap();
    let actual = compare(&a, &b);
    assert!(
        actual.status.success(),
        "{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let stdout = String::from_utf8(actual.stdout).unwrap();
    let out: Value = serde_json::from_str(&stdout).unwrap();
    assert!(
        !stdout.contains("PRIVATE_")
            && !stdout.contains("missing.md")
            && !stdout.contains("repeated.txt")
    );
    assert_eq!(out["scope"], "known_manifest_fields_only");
    assert_eq!(out["compared_referenced_content"], false);
    let fields = out["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        fields,
        ["assets.cover", "book.title", "style.base_font_size"]
    );
    let chapters = out["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 3);
    assert!(chapters.iter().any(|r| r["before_index"] == 0
        && r["after_index"] == 1
        && r["title_changed"] == true
        && r["reordered"] == true));
    assert!(chapters
        .iter()
        .any(|r| r["before_index"] == 1 && r["after_index"] == 0 && r["reordered"] == true));
    assert!(chapters
        .iter()
        .any(|r| r["before_index"].is_null() && r["after_index"] == 3 && r["reordered"] == false));
    assert_eq!(
        out["ambiguous_chapters"][0]["before_indices"],
        serde_json::json!([2, 3])
    );
    assert_eq!(
        out["ambiguous_chapters"][0]["after_indices"],
        serde_json::json!([2])
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), old);
    assert_eq!(fs::read_to_string(&b).unwrap(), new);
    assert_eq!(fs::read_dir(&d).unwrap().count(), 2);

    fs::write(&b, "[book]\ntitle = PRIVATE_MALFORMED_SECRET\n").unwrap();
    let bad = compare(&a, &b);
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&bad.stderr).contains("PRIVATE_MALFORMED_SECRET"));
    fs::write(&b, vec![b' '; 512 * 1024 + 1]).unwrap();
    let big = compare(&a, &b);
    assert!(!big.status.success() && big.stdout.is_empty());
    fs::remove_file(&a).unwrap();
    fs::remove_file(&b).unwrap();
    fs::remove_dir(&d).unwrap();
}
