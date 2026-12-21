#![cfg(windows)]
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn exact_review_bound_batch_build_refuses_stale_inputs_and_builds_only_reapproved_book() {
    let root = std::env::temp_dir().join(format!(
        "abf-bound-batch-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("chosen")).unwrap();
    fs::create_dir_all(root.join("not-selected/output")).unwrap();
    let book = "[book]\ntitle='Harbor approval'\n[[chapters]]\nsource='draft.md'\n";
    let sibling = "[book]\ntitle='Not selected'\n[[chapters]]\nsource='absent.md'\n";
    fs::write(root.join("chosen/Bookfile.toml"), book).unwrap();
    fs::write(root.join("not-selected/Bookfile.toml"), sibling).unwrap();
    fs::write(
        root.join("not-selected/output/retain.epub"),
        "retain archived payload",
    )
    .unwrap();
    let source = root.join("chosen/draft.md");
    let a = "# Volume\n\nOriginal source belongs to revision A.";
    let b = "# Volume\n\nUpdated source belongs to revision B.";
    fs::write(&source, a).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let parsed = |out: Output, success: bool| -> Value {
        assert_eq!(
            out.status.success(),
            success,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let review = || {
        parsed(
            run(&["preflight", "--bookfile", "chosen/Bookfile.toml"]),
            true,
        )
    };
    let verify_build = |digest: &str| {
        run(&[
            "batch",
            ".",
            "--content-gate",
            "--only-project",
            "chosen",
            "--expect-inputs-blake3",
            digest,
            "--json",
        ])
    };
    let verify_only = |digest: &str| {
        run(&[
            "batch",
            ".",
            "--content-gate",
            "--only-project",
            "chosen",
            "--expect-inputs-blake3",
            digest,
            "--dry-run",
            "--json",
        ])
    };
    let before = review();
    let old = before["inputs_blake3"].as_str().unwrap();
    let preview = parsed(verify_only(old), true);
    assert_eq!(preview["dry_run"], true);
    assert_eq!(preview["jobs"][0]["outcome"], "ready");
    assert_eq!(preview["jobs"][0]["input_review_status"], "match");
    assert_eq!(preview["jobs"][0]["input_binding_verified"], true);
    assert!(preview["jobs"][0]["attempt_receipt"].is_null());
    assert!(
        preview["jobs"][0]["artifacts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let ordinary = parsed(
        run(&[
            "batch",
            ".",
            "--content-gate",
            "--only-project",
            "chosen",
            "--dry-run",
            "--json",
        ]),
        true,
    );
    assert!(ordinary["jobs"][0].get("input_review_status").is_none());
    assert!(ordinary["jobs"][0].get("input_binding_verified").is_none());
    assert!(!root.join("chosen/output").exists());
    fs::write(&source, b).unwrap();
    let denied = parsed(verify_build(old), false);
    assert_eq!(denied["jobs"][0]["outcome"], "failed");
    assert_eq!(denied["jobs"][0]["phase"], "input_binding");
    assert_eq!(denied["jobs"][0]["input_binding_verified"], false);
    assert!(denied["jobs"][0]["attempt_receipt"].is_null());
    assert_eq!(denied["jobs"][0]["artifacts"].as_array().unwrap().len(), 0);
    assert!(!root.join("chosen/output").exists());
    assert!(!verify_build("not-a-digest").status.success());
    assert!(
        !run(&[
            "batch",
            ".",
            "--content-gate",
            "--expect-inputs-blake3",
            old
        ])
        .status
        .success()
    );
    let stale_preview = parsed(verify_only(old), false);
    assert_eq!(stale_preview["jobs"][0]["input_review_status"], "mismatch");
    assert_eq!(stale_preview["jobs"][0]["input_binding_verified"], false);
    assert!(stale_preview["jobs"][0]["attempt_receipt"].is_null());
    assert!(!root.join("chosen/output").exists());

    let blocked_config = format!("{book}\n[export]\nchannel='kdp'\n");
    fs::write(root.join("chosen/Bookfile.toml"), &blocked_config).unwrap();
    let blocked_report = parsed(
        run(&["preflight", "--bookfile", "chosen/Bookfile.toml"]),
        false,
    );
    let blocked_digest = blocked_report["inputs_blake3"].as_str().unwrap();
    assert_eq!(blocked_report["ready_for_export_review"], false);
    let denied = parsed(verify_build(blocked_digest), false);
    assert_eq!(denied["jobs"][0]["phase"], "review_blockers");
    let held = parsed(verify_only(blocked_digest), false);
    assert_eq!(held["jobs"][0]["input_review_status"], "review_blockers");
    assert_eq!(held["jobs"][0]["input_binding_verified"], false);
    assert!(held["jobs"][0]["attempt_receipt"].is_null());
    assert!(denied["jobs"][0]["attempt_receipt"].is_null());
    assert!(!root.join("chosen/output").exists());
    fs::write(root.join("chosen/Bookfile.toml"), book).unwrap();

    let approved = review();
    let fresh = approved["inputs_blake3"].as_str().unwrap();
    assert_ne!(old, fresh);
    let built = parsed(verify_build(fresh), true);
    assert_eq!(built["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(built["jobs"][0]["project_id"], "chosen");
    assert_eq!(built["jobs"][0]["input_binding_verified"], true);
    assert_eq!(
        built["jobs"][0]["attempt_receipt"]["receipt"]["inputs_blake3"],
        fresh
    );
    assert_eq!(built["publication_approved"], false);
    let artifacts = built["jobs"][0]["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 1);
    let restored = abf_ingest::ingest(artifacts[0].as_str().unwrap())
        .unwrap()
        .book;
    let text: Vec<_> = restored
        .chapters
        .iter()
        .flat_map(|ch| ch.blocks.iter().map(|block| block.text.as_str()))
        .collect();
    assert!(
        text.iter()
            .any(|line| line.contains("belongs to revision B"))
    );
    assert!(
        !text
            .iter()
            .any(|line| line.contains("belongs to revision A"))
    );
    assert_eq!(fs::read_to_string(&source).unwrap(), b);
    assert_eq!(
        fs::read_to_string(root.join("chosen/Bookfile.toml")).unwrap(),
        book
    );
    assert_eq!(
        fs::read_to_string(root.join("not-selected/Bookfile.toml")).unwrap(),
        sibling
    );
    assert_eq!(
        fs::read_to_string(root.join("not-selected/output/retain.epub")).unwrap(),
        "retain archived payload"
    );
    assert_eq!(
        fs::read_dir(root.join("not-selected/output"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        fs::read_dir(root.join("chosen/output/batch-content"))
            .unwrap()
            .count(),
        1
    );
}
