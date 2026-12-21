use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

#[test]
fn translation_cli_reviews_and_exports_current_drafts_and_rejects_stale_batches() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "abf-translation-cli-{}-{stamp}",
        std::process::id()
    ));
    let project = root.join("book");
    std::fs::create_dir_all(&project).unwrap();
    let bookfile = "[book]\ntitle='Fixture'\n";
    let source = "Original manuscript must never change.\n";
    std::fs::write(project.join("Bookfile.toml"), bookfile).unwrap();
    std::fs::write(project.join("manuscript.md"), source).unwrap();
    let write = |path: &str, data: Value| {
        std::fs::write(root.join(path), serde_json::to_vec(&data).unwrap()).unwrap()
    };
    write(
        "import.json",
        json!({
            "schema_version": 1,
            "sources": [{"id": "ch1:p1", "language": "en", "revision": 1, "text": "FINGERPRINT_ONLY_SOURCE"}],
            "drafts": [{"id": "ch1:p1", "target": "fr", "revision": 1, "text": "Bonjour"}],
        }),
    );
    write(
        "pairs.json",
        json!({"schema_version": 1, "pairs": [{"id": "ch1:p1", "target": "fr"}]}),
    );
    std::fs::write(root.join("confirmed.txt"), "Bonjour").unwrap();
    std::fs::write(root.join("other.txt"), "Changed").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["translation", "book"])
            .args(args)
            .output()
            .unwrap()
    };
    let success = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let memory = project.join(".abf-translation-memory.json");
    let export = project.join("reviewed-fr.json");
    let lock = project.join(".abf-translation-memory.cli-lock");
    std::fs::write(&lock, "").unwrap();
    assert!(!run(&["import", "import.json"]).status.success());
    assert!(!memory.exists());
    std::fs::remove_file(lock).unwrap();
    success(run(&["import", "import.json"]));
    assert!(!std::fs::read_to_string(&memory)
        .unwrap()
        .contains("FINGERPRINT_ONLY_SOURCE"));
    assert_eq!(
        success(run(&["status", "pairs.json"]))["translations"][0]["status"],
        "draft"
    );
    assert!(!run(&["export", "pairs.json", "--out", "reviewed-fr.json"])
        .status
        .success());
    assert!(!export.exists());
    assert!(!run(&[
        "review",
        "ch1:p1",
        "--target",
        "fr",
        "--revision",
        "1",
        "--expected-text",
        "other.txt"
    ])
    .status
    .success());
    success(run(&[
        "review",
        "ch1:p1",
        "--target",
        "fr",
        "--revision",
        "1",
        "--expected-text",
        "confirmed.txt",
    ]));
    assert!(!run(&["export", "pairs.json", "--out", "../other.json"])
        .status
        .success());
    assert!(!root.join("other.json").exists());
    success(run(&["export", "pairs.json", "--out", "reviewed-fr.json"]));
    let original = std::fs::read(&export).unwrap();
    let shipped: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(shipped["translations"][0]["text"], "Bonjour");
    assert!(!run(&["export", "pairs.json", "--out", "reviewed-fr.json"])
        .status
        .success());
    assert_eq!(std::fs::read(&export).unwrap(), original);

    let before = std::fs::read(&memory).unwrap();
    write(
        "stale-batch.json",
        json!({
            "schema_version": 1,
            "sources": [{"id": "ch1:p1", "language": "en", "revision": 2, "text": "New source"}],
            "drafts": [{"id": "ch1:p1", "target": "fr", "revision": 1, "text": "Old revision"}],
        }),
    );
    assert!(!run(&["import", "stale-batch.json"]).status.success());
    assert_eq!(std::fs::read(&memory).unwrap(), before);
    write(
        "revision.json",
        json!({
            "schema_version": 1,
            "sources": [{"id": "ch1:p1", "language": "en", "revision": 2, "text": "New source"}],
            "drafts": [],
        }),
    );
    success(run(&["import", "revision.json"]));
    assert_eq!(
        success(run(&["status", "pairs.json"]))["translations"][0]["status"],
        "stale"
    );
    assert!(!run(&["export", "pairs.json", "--out", "stale.json"])
        .status
        .success());
    assert!(!project.join("stale.json").exists());
    assert_eq!(
        std::fs::read_to_string(project.join("Bookfile.toml")).unwrap(),
        bookfile
    );
    assert_eq!(
        std::fs::read_to_string(project.join("manuscript.md")).unwrap(),
        source
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn exchange_cli_requires_exact_checked_preview_and_applies_only_local_drafts() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("abf-exchange-cli-{}-{stamp}", std::process::id()));
    let project = root.join("book");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("Bookfile.toml"), "[book]\ntitle='Fixture'\n").unwrap();
    std::fs::write(project.join("manuscript.md"), "unchanged").unwrap();
    let write = |path: &str, data: Value| {
        std::fs::write(root.join(path), serde_json::to_vec(&data).unwrap()).unwrap()
    };
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["translation", "book"])
            .args(args)
            .output()
            .unwrap()
    };
    let success = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let memory = project.join(".abf-translation-memory.json");
    let inputs = ["--handoff", "original.json", "--returned", "returned.json"];
    let command = |action: &str, flag: &str, name: &str| {
        let mut args = vec![action];
        args.extend(inputs);
        args.extend([flag, name]);
        run(&args)
    };

    write(
        "import.json",
        json!({
            "schema_version":1, "sources":[
                {"id":"p1","language":"en","revision":1,"text":"DO NOT EXPOSE"},
                {"id":"p2","language":"en","revision":1,"text":"optional text"}
            ], "drafts":[{"id":"p2","target":"fr","revision":1,"text":"Bonjour"}]
        }),
    );
    write(
        "pairs.json",
        json!({"schema_version":1,"pairs":[{"id":"p1","target":"fr"}]}),
    );
    write(
        "selection.json",
        json!([
            {"key":{"id":"p1","target":"FR"}},
            {"key":{"id":"p2","target":"fr"},"source_text":"optional text"}
        ]),
    );
    success(run(&["import", "import.json"]));
    let baseline = std::fs::read(&memory).unwrap();
    let handoff = [
        "handoff",
        "selection.json",
        "--handoff-id",
        "issue-1",
        "--out",
        "original.json",
    ];
    success(run(&handoff));
    let original = std::fs::read_to_string(project.join("original.json")).unwrap();
    assert!(!original.contains("DO NOT EXPOSE"));
    assert!(original.contains("optional text"));
    assert!(!run(&handoff).status.success());
    assert_eq!(
        std::fs::read_to_string(project.join("original.json")).unwrap(),
        original
    );

    let reply = |first: &str| {
        json!({"version":1,"handoff_id":"issue-1","edits":[
            {"key":{"id":"p1","target":"fr"},"text":first},
            {"key":{"id":"p2","target":"fr"},"text":"Salut"}
        ]})
    };
    write("returned.json", reply("Proposed"));
    success(command("preview-return", "--out", "checked.json"));
    let preview_bytes = std::fs::read(project.join("checked.json")).unwrap();
    let preview: Value = serde_json::from_slice(&preview_bytes).unwrap();
    assert_eq!(preview["reconciliation"]["entries"][1]["before"], "Bonjour");
    assert_eq!(preview["reconciliation"]["entries"][1]["after"], "Salut");
    assert_eq!(std::fs::read(&memory).unwrap(), baseline);
    assert!(!command("preview-return", "--out", "checked.json")
        .status
        .success());
    assert_eq!(
        std::fs::read(project.join("checked.json")).unwrap(),
        preview_bytes
    );
    assert!(
        !command("apply-return", "--checked-preview", "missing.json")
            .status
            .success()
    );

    let lock = project.join(".abf-translation-memory.cli-lock");
    std::fs::write(&lock, "").unwrap();
    assert!(
        !command("apply-return", "--checked-preview", "checked.json")
            .status
            .success()
    );
    std::fs::remove_file(lock).unwrap();
    write("returned.json", reply("Different since preview"));
    assert!(
        !command("apply-return", "--checked-preview", "checked.json")
            .status
            .success()
    );
    assert_eq!(std::fs::read(&memory).unwrap(), baseline);
    write("returned.json", reply("Proposed"));
    let applied = success(command("apply-return", "--checked-preview", "checked.json"));
    assert_eq!(applied["drafts_written"], 2);
    assert_eq!(applied["reviewed_written"], 0);
    let applied_memory = std::fs::read(&memory).unwrap();
    assert!(
        !command("apply-return", "--checked-preview", "checked.json")
            .status
            .success()
    );
    assert_eq!(std::fs::read(&memory).unwrap(), applied_memory);
    assert_eq!(
        success(run(&["status", "pairs.json"]))["translations"][0]["status"],
        "draft"
    );
    assert!(!run(&["export", "pairs.json", "--out", "reviewed.json"])
        .status
        .success());

    success(run(&[
        "handoff",
        "selection.json",
        "--handoff-id",
        "issue-1",
        "--out",
        "next.json",
    ]));
    let next = |action: &str, flag: &str| {
        run(&[
            action,
            "--handoff",
            "next.json",
            "--returned",
            "returned.json",
            flag,
            "next-preview.json",
        ])
    };
    success(next("preview-return", "--out"));
    assert_eq!(
        success(next("apply-return", "--checked-preview"))["drafts_written"],
        0
    );
    assert_eq!(std::fs::read(&memory).unwrap(), applied_memory);

    write("returned.json", reply("Something else"));
    success(run(&[
        "preview-return",
        "--handoff",
        "next.json",
        "--returned",
        "returned.json",
        "--out",
        "change-preview.json",
    ]));
    write(
        "local.json",
        json!({"schema_version":1,"sources":[],"drafts":[
            {"id":"p2","target":"fr","revision":1,"text":"new local draft"}
        ]}),
    );
    success(run(&["import", "local.json"]));
    let local = std::fs::read(&memory).unwrap();
    assert!(!run(&[
        "apply-return",
        "--handoff",
        "next.json",
        "--returned",
        "returned.json",
        "--checked-preview",
        "change-preview.json"
    ])
    .status
    .success());
    assert_eq!(std::fs::read(&memory).unwrap(), local);
    assert_eq!(
        std::fs::read_to_string(project.join("manuscript.md")).unwrap(),
        "unchanged"
    );
    std::fs::remove_dir_all(root).unwrap();
}
