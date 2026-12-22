use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn next_step_shows_only_the_local_roles_applicable_actions_without_writes() {
    let root = std::env::temp_dir().join(format!(
        "abf-queue-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("Bookfile.toml"),
        "[book]\ntitle='Synthetic queue'\n",
    )
    .unwrap();
    fs::write(root.join("roster.json"), r#"{"schema_version":1,"project_id":"queue","actors":{"author":"author","editor":"editor","proof":"proofreader"}}"#).unwrap();
    fs::write(root.join("review.html"), "<h1>Queue fixture</h1>").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args([
                "publisher",
                ".",
                "--project-id",
                "queue",
                "--roster",
                "roster.json",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let next = |actor: &str| ok(&["next", "--actor", actor]);
    ok(&["init"]);
    assert_eq!(
        next("author")["actions"],
        json!([{"action":"submit_draft","requires_reason":false}])
    );
    assert_eq!(next("editor")["actions"], json!([]));
    assert!(!run(&["next", "--actor", "unknown"]).status.success());
    let receipt = ok(&["handoff", "--edition-id", "v1", "--package", "review.html"]);
    let digest = receipt["blake3"].as_str().unwrap();
    let bound = |actor: &str, action: &str, rev: &str, note: &str| {
        ok(&[
            "act",
            action,
            "--actor",
            actor,
            "--expected-revision",
            rev,
            "--note",
            note,
            "--edition-id",
            "v1",
            "--package",
            "review.html",
            "--handoff-blake3",
            digest,
        ])
    };
    bound("author", "submit-draft", "0", "");
    let path = root.join(".abf-publisher-workflow.json");
    let before = fs::read(&path).unwrap();
    let view = next("editor");
    assert_eq!(view["expected_revision"], 1);
    assert_eq!(view["handoff_requirement"], "match_active_package");
    assert_eq!(view["prior_handoff"]["blake3"], digest);
    assert_eq!(
        view["actions"],
        json!([{"action":"approve_editorial","requires_reason":false},{"action":"request_revision","requires_reason":true}])
    );
    assert_eq!(next("proof")["actions"], json!([]));
    assert_eq!(view["record_only"], true);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!root.join(".abf-publisher-workflow.cli-lock").exists());
    bound("editor", "request-revision", "1", "Check the chapter list");
    let reopened = next("author");
    assert_eq!(reopened["expected_revision"], 2);
    assert_eq!(reopened["handoff_requirement"], "submit_revised_package");
    assert_eq!(reopened["prior_handoff"]["blake3"], digest);
    assert_eq!(
        reopened["actions"],
        json!([{"action":"submit_draft","requires_reason":false}])
    );
    assert_eq!(next("editor")["actions"], json!([]));
    assert_eq!(
        fs::read_to_string(root.join("review.html")).unwrap(),
        "<h1>Queue fixture</h1>"
    );
}
