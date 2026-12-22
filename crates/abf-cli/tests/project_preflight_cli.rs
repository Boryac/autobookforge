#![cfg(windows)]
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn project_preflight_checks_configured_epub_pdf_and_only_simulates_repairs_in_memory() {
    let root = std::env::temp_dir().join(format!(
        "abf-configured-preflight-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let valid = r#"[book]
title="Harbor Notes"
author="An Author"
language="zh-CN"
publisher="Fixture Press"
rights="Rights declaration"
isbn="9780306406157"
[export]
formats=["epub","pdf"]
channel="publisher"
[[chapters]]
source="draft.md"
"#;
    let clean_text = "# Harbor\n\n中文,半角!正文。\n";
    let cfg = root.join("Bookfile.toml");
    let src = root.join("draft.md");
    fs::write(&cfg, valid).unwrap();
    fs::write(&src, clean_text).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["preflight"])
            .args(args)
            .output()
            .unwrap()
    };
    let parse = |out: Output, success: bool| -> Value {
        assert_eq!(
            out.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let ready = parse(run(&["--bookfile", "Bookfile.toml", "--fix"]), true);
    assert_eq!(ready["ready_for_export_review"], true);
    assert_eq!(ready["read_only"], true);
    assert_eq!(ready["publication_approved"], false);
    assert_eq!(ready["renderers_run"], false);
    assert_eq!(ready["channel"]["id"], "publisher");
    assert_eq!(
        ready["formats"],
        json!([{"format":"epub","channel_compatible":true,"renderer":"not_checked"},{"format":"pdf","channel_compatible":true,"renderer":"not_checked"}])
    );
    assert_eq!(ready["fix_preview"]["applied"], 1);
    assert_eq!(ready["fix_preview"]["committed"], false);
    assert_eq!(ready["original_content_gate"]["infos"]["HalfwidthPunct"], 1);
    assert!(ready["fix_preview"]["recheck"]["infos"]["HalfwidthPunct"].is_null());
    assert_eq!(fs::read_to_string(&cfg).unwrap(), valid);
    assert_eq!(fs::read_to_string(&src).unwrap(), clean_text);

    let bad = valid.replace("channel=\"publisher\"", "channel=\"kdp\"");
    let corrupted = "# Harbor\n\nDo not disclose private draft text \u{fffd}.\n";
    fs::write(&cfg, &bad).unwrap();
    fs::write(&src, corrupted).unwrap();
    let rejected = parse(run(&["--bookfile", "Bookfile.toml"]), false);
    assert_eq!(rejected["ready_for_export_review"], false);
    assert_eq!(rejected["formats"][1]["channel_compatible"], false);
    assert_eq!(
        rejected["original_content_gate"]["errors"]["EncodingReplacement"],
        1
    );
    assert!(
        rejected["channel"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["severity"] == "error" && row["field"] == "description")
    );
    assert!(
        !serde_json::to_string(&rejected)
            .unwrap()
            .contains("private draft text")
    );
    assert!(!rejected["inputs_blake3"].as_str().unwrap().is_empty());
    assert_ne!(ready["inputs_blake3"], rejected["inputs_blake3"]);
    assert!(
        !run(&["draft.md", "--bookfile", "Bookfile.toml"])
            .status
            .success()
    );
    let outside = bad.replace("draft.md", "../missing.md");
    fs::write(&cfg, &outside).unwrap();
    let rejected_path = run(&["--bookfile", "Bookfile.toml"]);
    assert!(!rejected_path.status.success());
    assert!(!root.join("output").exists());
    assert_eq!(fs::read_to_string(&cfg).unwrap(), outside);
    assert_eq!(fs::read_to_string(&src).unwrap(), corrupted);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
}

#[test]
fn configured_preflight_orders_bounded_redacted_actions_with_real_normalized_ordinals() {
    let root = std::env::temp_dir().join(format!(
        "abf-preflight-actions-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let config = r#"[book]
title="Repair worksheet"
[visual]
commercial=true
[[chapters]]
source="confidential-first.md"
[[chapters]]
source="confidential-second.md"
"#;
    let first = format!(
        "# First entry\n\n{}",
        (0..70)
            .map(|n| format!("正文,第{n}段! 私密段落。\n"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let blocked_text =
        "# Second entry\n\nDo not expose this deliberate private replacement \u{fffd}.\n";
    fs::write(root.join("Bookfile.toml"), config).unwrap();
    fs::write(root.join("confidential-first.md"), &first).unwrap();
    let second = root.join("confidential-second.md");
    fs::write(&second, blocked_text).unwrap();
    let native = abf_ingest::ingest(&second).unwrap().book;
    let expected_block = native.chapters[0]
        .blocks
        .iter()
        .position(|block| block.text.contains('\u{fffd}'))
        .unwrap()
        + 1;
    let out = Command::new(env!("CARGO_BIN_EXE_abf"))
        .current_dir(&root)
        .args(["preflight", "--bookfile", "Bookfile.toml"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ready_for_export_review"], false);
    let actions = &report["action_items"];
    assert_eq!(actions["location_basis"], "normalized_book_ordinals");
    assert_eq!(actions["total"], 72);
    assert_eq!(actions["truncated"], true);
    let rows = actions["items"].as_array().unwrap();
    assert_eq!(rows.len(), 64);
    assert_eq!(
        rows[0],
        json!({
          "code":"EncodingReplacement","severity":"error","repair_hint":"reimport_source_encoding",
          "location":{"chapter_ordinal":2,"block_ordinal":expected_block}
        })
    );
    let global = rows
        .iter()
        .find(|row| row["code"] == "LicenseTier")
        .unwrap();
    assert!(
        global["location"].is_null(),
        "document-wide issues have no fabricated ordinal"
    );
    assert!(rows.iter().any(|row| row["code"] == "HalfwidthPunct"
        && row["severity"] == "info"
        && row["repair_hint"] == "preview_low_risk_punctuation"
        && row["location"]["chapter_ordinal"] == 1));
    let output = String::from_utf8(out.stdout).unwrap();
    for hidden in [
        "confidential-",
        "Do not expose",
        "私密段落",
        "\"span\"",
        "\"node\"",
        "\"message\"",
        "\"params\"",
    ] {
        assert!(
            !output.contains(hidden),
            "private report fragment: {hidden}"
        );
    }
    assert_eq!(
        fs::read_to_string(root.join("Bookfile.toml")).unwrap(),
        config
    );
    assert_eq!(
        fs::read_to_string(root.join("confidential-first.md")).unwrap(),
        first
    );
    assert_eq!(fs::read_to_string(&second).unwrap(), blocked_text);
    assert!(!root.join("output").exists());
}
