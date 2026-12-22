use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

#[test]
fn publisher_cli_replays_project_bound_approvals_without_touching_exports() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("abf-publisher-cli-{}-{stamp}", std::process::id()));
    let project = root.join("book");
    std::fs::create_dir_all(project.join("output")).unwrap();
    let raw = "[book]\ntitle='Fixture'\n";
    std::fs::write(project.join("Bookfile.toml"), raw).unwrap();
    std::fs::write(project.join("output/finished.epub"), "retained export").unwrap();
    let roster = json!({
        "schema_version": 1, "project_id": "proof-book",
        "actors": {"writer":"author","editor":"editor","proof":"proofreader","artist":"designer","dist":"distributor"},
    });
    let write_roster = |name: &str, value: &Value| {
        std::fs::write(root.join(name), serde_json::to_vec(value).unwrap()).unwrap();
    };
    write_roster("trusted.json", &roster);
    let run_roster = |config: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args([
                "publisher",
                "book",
                "--project-id",
                "proof-book",
                "--roster",
                config,
            ])
            .args(args)
            .output()
            .unwrap()
    };
    let run = |args: &[&str]| run_roster("trusted.json", args);
    let json_out = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let act = |op: &str, actor: &str, rev: &str| {
        run(&["act", op, "--actor", actor, "--expected-revision", rev])
    };
    let state = project.join(".abf-publisher-workflow.json");
    let lock = project.join(".abf-publisher-workflow.cli-lock");
    assert!(!run(&["audit"]).status.success());
    assert!(!state.exists());
    let mut other = roster.clone();
    other["project_id"] = "other-book".into();
    write_roster("other.json", &other);
    assert!(!run_roster("other.json", &["init"]).status.success());
    std::fs::write(&lock, "").unwrap();
    assert!(!run(&["init"]).status.success());
    assert!(!state.exists());
    std::fs::remove_file(lock).unwrap();
    assert_eq!(json_out(run(&["init"]))["stage"], "draft");
    assert!(!run(&["init"]).status.success());
    assert!(!act("submit-draft", "editor", "0").status.success());
    assert!(!act("approve-archive", "editor", "0").status.success());
    assert_eq!(json_out(act("submit-draft", "writer", "0"))["revision"], 1);
    let before = std::fs::read(&state).unwrap();
    assert!(!act("approve-editorial", "editor", "0").status.success());
    assert!(!act("approve-editorial", "writer", "1").status.success());
    assert!(!act("unknown", "editor", "1").status.success());
    assert_eq!(std::fs::read(&state).unwrap(), before);
    let mut forged = roster.clone();
    forged["actors"]["writer"] = "editor".into();
    write_roster("reassigned.json", &forged);
    assert!(!run_roster("reassigned.json", &["audit"]).status.success());
    for (op, actor, rev) in [
        ("approve-editorial", "editor", "1"),
        ("approve-proofreading", "proof", "2"),
        ("submit-design", "artist", "3"),
        ("approve-archive", "editor", "4"),
        ("approve-distribution", "dist", "5"),
    ] {
        json_out(act(op, actor, rev));
    }
    let audit = json_out(run(&["audit"]));
    assert_eq!(audit["stage"], "distribution_approved");
    assert_eq!(audit["revision"], 6);
    assert_eq!(audit["record_only"], true);
    assert_eq!(audit["events"][0]["actor_id"], "writer");
    assert_eq!(audit["events"][5]["actor_id"], "dist");
    assert_eq!(
        std::fs::read_to_string(project.join("Bookfile.toml")).unwrap(),
        raw
    );
    assert_eq!(
        std::fs::read_to_string(project.join("output/finished.epub")).unwrap(),
        "retained export"
    );
    assert_eq!(
        std::fs::read_dir(project.join("output")).unwrap().count(),
        1
    );
    std::fs::remove_dir_all(root).unwrap();
}
