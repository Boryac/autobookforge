use std::path::Path;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use abf_project::history::{load_history, HISTORY_FILE, SNAPSHOT_DIR};

#[test]
fn editions_cli_binds_two_existing_exports_and_preserves_manuscript_and_artifacts() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("abf-editions-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let raw = "[book]\ntitle='Lineage'\n[[chapters]]\nsource='body.md'\n";
    let bookfile = root.join("Bookfile.toml");
    let body = root.join("body.md");
    std::fs::write(&bookfile, raw).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let assert_ok = |out: &Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        )
    };
    let json_from = |out: Output| {
        assert_ok(&out);
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let build = |source: &str| {
        std::fs::write(&body, source).unwrap();
        let out = run(&["build", "--bookfile", "Bookfile.toml"]);
        assert_ok(&out);
        load_history(&root.join("output")).entries[0]
            .snapshot
            .clone()
    };
    let first = build("# Start\n\nFirst edition source text.\n");
    let second_body = "# Start\n\nRevised source with new text.\n";
    let second = build(second_body);
    assert_ne!(first, second);
    let output = root.join("output");
    let book_bytes = |p: &Path| std::fs::read(p.join("Lineage.epub")).unwrap();
    let before = book_bytes(&output);
    let v1 = output.join(SNAPSHOT_DIR).join(&first);
    let v2 = output.join(SNAPSHOT_DIR).join(&second);
    let first_before = book_bytes(&v1);
    let second_before = book_bytes(&v2);
    let history_before = std::fs::read(output.join(HISTORY_FILE)).unwrap();
    let state = output.join(".abf-editions.json");
    assert_eq!(json_from(run(&["editions", "output"]))["count"], 0);
    assert!(!state.exists());
    let add = |id: &str, kind: &str, snapshot: &str, rev: &str, parent: Option<&str>| {
        let mut args = vec![
            "editions",
            "output",
            "add",
            id,
            "--title",
            "Lineage",
            "--kind",
            kind,
            "--snapshot",
            snapshot,
            "--expected-count",
            rev,
            "--change",
            "Editorial note",
        ];
        if let Some(parent) = parent {
            args.extend(["--parent", parent]);
        }
        run(&args)
    };
    assert!(!add("v1", "first", "../unsafe", "0", None).status.success());
    std::fs::create_dir(output.join(SNAPSHOT_DIR).join("unregistered")).unwrap();
    assert!(!add("v1", "first", "unregistered", "0", None)
        .status
        .success());
    let lock = output.join(".abf-editions.cli-lock");
    std::fs::write(&lock, "").unwrap();
    assert!(!add("v1", "first", &first, "0", None).status.success());
    assert!(!state.exists());
    std::fs::remove_file(lock).unwrap();
    assert_eq!(json_from(add("v1", "first", &first, "0", None))["count"], 1);
    let one = std::fs::read(&state).unwrap();
    assert!(!add("v2", "revised", &second, "0", Some("v1"))
        .status
        .success());
    assert!(!add("v2", "revised", &second, "1", Some("unknown"))
        .status
        .success());
    assert_eq!(std::fs::read(&state).unwrap(), one);
    assert_eq!(
        json_from(add("v2", "revised", &second, "1", Some("v1")))["count"],
        2
    );
    let inspected = json_from(run(&["editions", "output", "inspect", "v2"]));
    assert_eq!(inspected["comparison"]["parent_snapshot"], first);
    assert_eq!(inspected["comparison"]["current_snapshot"], second);
    assert_eq!(
        json_from(run(&["editions", "output", "inspect", "v1"]))["children"][0],
        "v2"
    );
    assert_eq!(std::fs::read_to_string(&bookfile).unwrap(), raw);
    assert_eq!(std::fs::read_to_string(&body).unwrap(), second_body);
    assert_eq!(
        std::fs::read(output.join(HISTORY_FILE)).unwrap(),
        history_before
    );
    assert_eq!(book_bytes(&output), before);
    assert_eq!(book_bytes(&v1), first_before);
    assert_eq!(book_bytes(&v2), second_before);
    std::fs::remove_dir_all(root).unwrap();
}
