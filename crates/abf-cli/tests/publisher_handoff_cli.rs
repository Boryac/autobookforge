use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn publisher_handoff_is_exact_and_never_changes_input_packages() {
    let root = std::env::temp_dir().join(format!(
        "abf-handoff-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let book = root.join("book");
    fs::create_dir_all(book.join("output")).unwrap();
    let bookfile = b"[book]\ntitle='Synthetic Handoff'\n";
    fs::write(book.join("Bookfile.toml"), bookfile).unwrap();
    fs::write(root.join("roster.json"), serde_json::to_vec(&json!({
        "schema_version":1, "project_id":"synthetic", "actors":{"writer":"author","editor":"editor"}
    })).unwrap()).unwrap();
    let first = b"<html>Initial note.</html>";
    let revised = b"<html>Revised note.</html>";
    let package = book.join("output/review.html");
    let changed = book.join("output/review-revised.html");
    fs::write(&package, first).unwrap();
    fs::write(&changed, revised).unwrap();
    fs::write(root.join("outside.html"), first).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args([
                "publisher",
                "book",
                "--project-id",
                "synthetic",
                "--roster",
                "roster.json",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    let json_out = |out: Output| -> Value {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let step = |action: &str, actor: &str, rev: &str, path: &str, digest: &str| {
        run(&[
            "act",
            action,
            "--actor",
            actor,
            "--expected-revision",
            rev,
            "--note",
            "Synthetic review",
            "--edition-id",
            "edition-1",
            "--package",
            path,
            "--handoff-blake3",
            digest,
        ])
    };
    let current = "output/review.html";
    let next = "output/review-revised.html";
    let plan = |selected: &str| {
        run(&[
            "handoff",
            "--edition-id",
            "edition-1",
            "--package",
            selected,
        ])
    };
    let state = book.join(".abf-publisher-workflow.json");
    assert!(!plan("../outside.html").status.success());
    let receipt = json_out(plan(current));
    assert!(!state.exists());
    assert_eq!(receipt["bytes"], first.len());
    assert_eq!(receipt["publication_approved"], false);
    let digest = receipt["blake3"].as_str().unwrap();
    let new_receipt = json_out(plan(next));
    let next_digest = new_receipt["blake3"].as_str().unwrap();
    assert_ne!(digest, next_digest);
    json_out(run(&["init"]));
    assert_eq!(
        json_out(step("submit-draft", "writer", "0", current, digest))["events"][0]["handoff"]["blake3"],
        digest
    );
    let before = fs::read(&state).unwrap();
    assert!(
        !step("approve-editorial", "editor", "1", next, digest)
            .status
            .success()
    );
    assert!(
        !step("approve-editorial", "editor", "1", next, next_digest)
            .status
            .success()
    );
    assert!(
        !step("approve-editorial", "editor", "0", current, digest)
            .status
            .success()
    );
    assert!(
        !run(&[
            "act",
            "approve-editorial",
            "--actor",
            "editor",
            "--expected-revision",
            "1"
        ])
        .status
        .success()
    );
    assert!(
        !run(&[
            "act",
            "approve-editorial",
            "--actor",
            "editor",
            "--expected-revision",
            "1",
            "--edition-id",
            "edition-1"
        ])
        .status
        .success()
    );
    assert_eq!(fs::read(&state).unwrap(), before);
    json_out(step("request-revision", "editor", "1", current, digest));
    assert!(
        !step("submit-draft", "writer", "2", current, digest)
            .status
            .success()
    );
    json_out(step("submit-draft", "writer", "2", next, next_digest));
    assert!(
        !step("approve-editorial", "editor", "3", current, digest)
            .status
            .success()
    );
    let approved = json_out(step("approve-editorial", "editor", "3", next, next_digest));
    assert_eq!(approved["stage"], "proofreading");
    assert_eq!(approved["record_only"], true);
    assert_eq!(approved["events"][0]["handoff"]["blake3"], digest);
    assert_eq!(approved["events"][3]["handoff"]["blake3"], next_digest);
    assert_eq!(json_out(run(&["audit"])), approved);
    assert_eq!(fs::read(&package).unwrap(), first);
    assert_eq!(fs::read(&changed).unwrap(), revised);
    assert_eq!(fs::read(book.join("Bookfile.toml")).unwrap(), bookfile);
    assert_eq!(fs::read_dir(book.join("output")).unwrap().count(), 2);
}

#[test]
fn publisher_two_projects_roles_revisions_and_content_identity_stay_distinct() {
    const HISTORY: &str = ".abf-publisher-workflow.json";
    const LOCK: &str = ".abf-publisher-workflow.cli-lock";
    const BOOKFILE: &[u8] = b"[book]\ntitle='Independent fixture'\n";
    const SHARED: &[u8] = b"<html>Identical local copy.</html>";
    const BETA_ONLY: &[u8] = b"<html>Different Beta package.</html>";
    let root = std::env::temp_dir().join(format!(
        "abf-handoff-two-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            for project in ["alpha", "beta", "shadow"] {
                let dir = self.0.join(project);
                for file in [HISTORY, "Bookfile.toml", "review.html", "different.html"] {
                    let _ = fs::remove_file(dir.join(file));
                }
                let _ = fs::remove_dir(dir);
            }
            for roster in ["alpha-roster.json", "beta-roster.json"] {
                let _ = fs::remove_file(self.0.join(roster));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
    fs::create_dir(&root).unwrap();
    let _fixture = Fixture(root.clone());
    for project in ["alpha", "beta", "shadow"] {
        let folder = root.join(project);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("Bookfile.toml"), BOOKFILE).unwrap();
        fs::write(folder.join("review.html"), SHARED).unwrap();
    }
    fs::write(root.join("beta/different.html"), BETA_ONLY).unwrap();
    for (name, source) in [
        ("alpha-roster.json", json!({"schema_version":1,"project_id":"alpha-p",
            "actors":{"writer":"author","reviewer":"editor","cross":"proofreader"}})),
        ("beta-roster.json", json!({"schema_version":1,"project_id":"beta-p",
            "actors":{"writer":"author","reviewer":"proofreader","cross":"editor"}})),
    ] {
        fs::write(root.join(name), serde_json::to_vec(&source).unwrap()).unwrap();
    }
    let run = |folder: &str, project: &str, roster: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["publisher", folder, "--project-id", project, "--roster", roster])
            .args(args).output().unwrap()
    };
    let alpha = |args: &[&str]| run("alpha", "alpha-p", "alpha-roster.json", args);
    let beta = |args: &[&str]| run("beta", "beta-p", "beta-roster.json", args);
    let ok = |out: Output| -> Value {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let denied = |out: Output, reason: &str| {
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason), "{}", String::from_utf8_lossy(&out.stderr));
    };
    let alpha_receipt = ok(alpha(&["handoff", "--edition-id", "proof-1", "--package", "review.html"]));
    let beta_copy_receipt = ok(beta(&["handoff", "--edition-id", "proof-1", "--package", "review.html"]));
    let beta_other = ok(beta(&["handoff", "--edition-id", "proof-1", "--package", "different.html"]));
    assert_eq!(alpha_receipt["project_id"], "alpha-p");
    assert_eq!(beta_copy_receipt["project_id"], "beta-p");
    assert_eq!(alpha_receipt["blake3"], beta_copy_receipt["blake3"]);
    assert_ne!(alpha_receipt["blake3"], beta_other["blake3"]);
    assert_eq!(alpha_receipt["record_only"], true);
    assert_eq!(beta_copy_receipt["publication_approved"], false);
    assert!(!root.join("alpha").join(HISTORY).exists());
    assert!(!root.join("beta").join(HISTORY).exists());
    let digest = alpha_receipt["blake3"].as_str().unwrap();
    let wrong = beta_other["blake3"].as_str().unwrap();
    ok(alpha(&["init"]));
    ok(beta(&["init"]));
    let args = |action, actor, rev, expected| [
        "act", action, "--actor", actor, "--expected-revision", rev, "--edition-id", "proof-1",
        "--package", "review.html", "--handoff-blake3", expected,
    ];
    ok(alpha(&args("submit-draft", "writer", "0", digest)));
    // A bare content digest is not a project-scoped grant. The same bytes in a
    // different ordinary local package can be recorded under its own project and actor.
    let beta_submitted = ok(beta(&args("submit-draft", "writer", "0", digest)));
    assert_eq!(beta_submitted["project_id"], "beta-p");
    let alpha_path = root.join("alpha").join(HISTORY);
    let beta_path = root.join("beta").join(HISTORY);
    let before_alpha = fs::read(&alpha_path).unwrap();
    let before_beta = fs::read(&beta_path).unwrap();

    denied(alpha(&args("approve-editorial", "reviewer", "1", wrong)), "retained handoff digest");
    denied(beta(&args("approve-editorial", "reviewer", "1", digest)), "not permitted");
    denied(alpha(&args("approve-editorial", "cross", "1", digest)), "not permitted");
    denied(alpha(&args("approve-editorial", "reviewer", "0", digest)), "revision changed");
    denied(run("alpha", "alpha-p", "beta-roster.json", &["audit"]), "selected project_id");
    let shadow = root.join("shadow").join(HISTORY);
    fs::write(&shadow, &before_beta).unwrap();
    denied(run("shadow", "alpha-p", "alpha-roster.json", &["audit"]), "history belongs to a different project");
    assert_eq!(fs::read(&shadow).unwrap(), before_beta);
    assert_eq!(fs::read(&alpha_path).unwrap(), before_alpha);
    assert_eq!(fs::read(&beta_path).unwrap(), before_beta);

    let alpha_approved = ok(alpha(&args("approve-editorial", "reviewer", "1", digest)));
    assert_eq!(alpha_approved["stage"], "proofreading");
    assert_eq!(alpha_approved["events"][1]["actor_id"], "reviewer");
    assert_eq!(alpha_approved["events"][1]["handoff"]["blake3"], digest);
    assert_eq!(fs::read(&beta_path).unwrap(), before_beta);
    let beta_approved = ok(beta(&args("approve-editorial", "cross", "1", digest)));
    assert_eq!(beta_approved["events"][1]["actor_id"], "cross");
    assert_eq!(ok(alpha(&["audit"])), alpha_approved);
    assert_eq!(ok(beta(&["audit"])), beta_approved);
    for project in ["alpha", "beta", "shadow"] {
        let folder = root.join(project);
        assert_eq!(fs::read(folder.join("review.html")).unwrap(), SHARED);
        assert_eq!(fs::read(folder.join("Bookfile.toml")).unwrap(), BOOKFILE);
        assert!(!folder.join(LOCK).exists());
        assert!(!fs::read_dir(&folder).unwrap().any(|entry| entry.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    }
    assert_eq!(fs::read(root.join("beta/different.html")).unwrap(), BETA_ONLY);
}
