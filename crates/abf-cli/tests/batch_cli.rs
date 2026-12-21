use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn dry_run_is_read_only_and_json_identifies_only_failed_books_for_retry() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("abf-batch-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for name in ["a-ready", "z-invalid"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    let sample_book = root.join("a-ready/Bookfile.toml");
    let good = "[book]\ntitle='ReadyBook'\n[[chapters]]\nsource='body.md'\n";
    std::fs::write(&sample_book, good).unwrap();
    std::fs::write(
        root.join("a-ready/body.md"),
        "# Body\n\nA local publication fixture.\n",
    )
    .unwrap();
    let bad_book = root.join("z-invalid/Bookfile.toml");
    std::fs::write(
        &bad_book,
        "[book]\ntitle='BadBook'\n[[chapters]]\nsource='../a-ready/body.md'\n",
    )
    .unwrap();
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(arguments)
            .output()
            .unwrap()
    };
    let dry = run(&[
        "batch",
        ".",
        "a-ready/Bookfile.toml",
        "not-present",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(report["dry_run"], true);
    assert!(report.get("retry_projects").is_none());
    assert!(report["jobs"][0].get("project_id").is_none());
    let jobs = report["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    assert_eq!(jobs[0]["outcome"], "failed");
    assert!(jobs[0]["bookfile"].is_null());
    assert_eq!(jobs[1]["outcome"], "ready");
    assert_eq!(jobs[2]["outcome"], "failed");
    assert_eq!(report["retry_bookfiles"].as_array().unwrap().len(), 1);
    assert!(report["retry_bookfiles"][0]
        .as_str()
        .unwrap()
        .contains("z-invalid"));
    assert!(!root.join("a-ready/output").exists());
    assert!(!root.join("z-invalid/output").exists());
    let built = run(&["batch", ".", "--json"]);
    assert_eq!(built.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_slice(&built.stdout).unwrap();
    assert_eq!(report["jobs"][0]["outcome"], "built");
    assert_eq!(report["jobs"][1]["outcome"], "failed");
    assert!(root.join("a-ready/output/ReadyBook.epub").is_file());
    assert!(!root.join("z-invalid/output").exists());
    assert_eq!(std::fs::read_to_string(sample_book).unwrap(), good);

    // A second config sharing a project root would share output and history.
    std::fs::write(root.join("a-ready/Other.toml"), good).unwrap();
    let collision = run(&[
        "batch",
        "a-ready/Bookfile.toml",
        "a-ready/Other.toml",
        "--dry-run",
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_slice(&collision.stdout).unwrap();
    assert_eq!(collision.status.code(), Some(2));
    assert_eq!(report["retry_bookfiles"].as_array().unwrap().len(), 2);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn opt_in_content_gate_builds_only_good_books_and_never_replaces_older_artifacts() {
    use std::{
        fs,
        path::{Path, PathBuf},
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = temp.join(format!("abf-gated-batch-{}-{stamp}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for (name, title, text) in [
        (
            "first",
            "CheckedBook",
            "# First\n\nA complete local lesson for the batch.\n\n中文,保持原样。\n",
        ),
        (
            "second",
            "NeedsFix",
            "# Second\n\nPRIVATE_BAD_MANUSCRIPT_TEXT \u{FFFD}.\n",
        ),
    ] {
        let base = root.join(name);
        fs::create_dir(&base).unwrap();
        fs::write(base.join("Bookfile.toml"),
            format!("[book]\ntitle='{title}'\n[[chapters]]\nsource='body.md'\n[visual]\nemit_artwork=false\n")).unwrap();
        fs::write(base.join("body.md"), text).unwrap();
    }
    let command = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(2),
            "stdout: {}; stderr: {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(!text.contains("PRIVATE_BAD_MANUSCRIPT_TEXT"));
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    let dry = command(&["batch", ".", "--content-gate", "--dry-run", "--json"]);
    assert_eq!(dry["jobs"][0]["outcome"], "ready");
    assert_eq!(dry["jobs"][0]["content_gate"]["infos"]["HalfwidthPunct"], 1);
    assert_eq!(dry["publication_approved"], false);
    assert_eq!(dry["jobs"][1]["outcome"], "failed");
    assert_eq!(
        dry["jobs"][1]["content_gate"]["errors"]["EncodingReplacement"],
        1
    );
    assert!(dry["retry_bookfiles"][0]
        .as_str()
        .unwrap()
        .contains("second"));
    assert!(!root.join("first/output").exists());
    assert!(!root.join("second/output").exists());
    let out = root.join("first/output");
    fs::create_dir(&out).unwrap();
    let previous = out.join("CheckedBook.epub");
    let old = b"old authorized local artifact";
    fs::write(&previous, old).unwrap();
    let built = command(&["batch", ".", "--content-gate", "--json"]);
    assert_eq!(built["jobs"][0]["outcome"], "built");
    assert_eq!(built["jobs"][1]["outcome"], "failed");
    assert_eq!(built["retry_bookfiles"].as_array().unwrap().len(), 1);
    let epub = PathBuf::from(built["jobs"][0]["artifacts"][0].as_str().unwrap());
    assert!(epub.starts_with(out.join("batch-content")));
    let output = fs::read(&epub).unwrap();
    assert!(output.starts_with(b"PK"));
    let sealed = &built["jobs"][0]["attempt_receipt"];
    let receipt_file = fs::read(epub.parent().unwrap().join("batch-receipt.json")).unwrap();
    assert_eq!(
        sealed["receipt_blake3"],
        abf_ir::content_fingerprint(&receipt_file)
    );
    assert_eq!(
        sealed["receipt"]["artifact"]["blake3"],
        abf_ir::content_fingerprint(&output)
    );
    assert_eq!(sealed["receipt"]["artifact"]["bytes"], output.len() as u64);
    assert_eq!(sealed["receipt"]["publication_approved"], false);
    assert!(built["jobs"][1]["attempt_receipt"].is_null());

    assert_eq!(fs::read(&previous).unwrap(), old);
    assert!(!root.join("second/output").exists());
    assert!(!epub.parent().unwrap().join("INCOMPLETE").exists());
    let again = command(&["batch", ".", "--content-gate", "--json"]);
    let other = Path::new(again["jobs"][0]["artifacts"][0].as_str().unwrap());
    assert_ne!(epub, other);
    assert_eq!(fs::read(&epub).unwrap(), output);
    assert_eq!(fs::read(&previous).unwrap(), old);
    assert!(root
        .canonicalize()
        .unwrap()
        .parent()
        .is_some_and(|p| p == temp));
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("abf-gated-batch-"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn exact_retry_repairs_only_the_selected_relative_project() {
    use std::{fs, path::Path};
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = temp.join(format!("abf-gated-retry-{}-{stamp}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let before = [
        (
            "a-good",
            "FirstClean",
            "# Good\n\nOne already-built book.\n",
        ),
        (
            "z-retry",
            "SecondCorrected",
            "# Broken\n\nInvalid UTF-8 replacement \u{fffd} in fixture.\n",
        ),
    ];
    for (id, title, source) in before {
        let base = root.join(id);
        fs::create_dir(&base).unwrap();
        fs::write(base.join("Bookfile.toml"),
            format!("[book]\ntitle='{title}'\n[[chapters]]\nsource='body.md'\n[visual]\nemit_artwork=false\n")).unwrap();
        fs::write(base.join("body.md"), source).unwrap();
    }
    let call = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let first = call(&["batch", ".", "--content-gate", "--json"]);
    assert_eq!(first.status.code(), Some(2));
    let first: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(first["jobs"][0]["project_id"], "a-good");
    assert_eq!(first["jobs"][1]["project_id"], "z-retry");
    assert_eq!(first["retry_projects"], serde_json::json!(["z-retry"]));
    assert_eq!(first["jobs"][1]["outcome"], "failed");
    let prior = Path::new(first["jobs"][0]["artifacts"][0].as_str().unwrap());
    let original = fs::read(prior).unwrap();
    let good_runs = root.join("a-good/output/batch-content");
    assert_eq!(fs::read_dir(&good_runs).unwrap().count(), 1);
    assert!(!root.join("z-retry/output").exists());

    let corrected = "# Recovered\n\nOnly the second proof is newly generated.\n";
    fs::write(root.join("z-retry/body.md"), corrected).unwrap();
    for args in [
        vec![
            "batch",
            ".",
            "--content-gate",
            "--only-project",
            "../z-retry",
        ],
        vec!["batch", ".", "--content-gate", "--only-project", "Z-retry"],
        vec![
            "batch",
            ".",
            "--content-gate",
            "--only-project",
            r"z-retry\Bookfile.toml",
        ],
        vec![
            "batch",
            ".",
            "z-retry",
            "--content-gate",
            "--only-project",
            "z-retry",
        ],
        vec!["batch", ".", "--only-project", "z-retry"],
    ] {
        assert!(
            !call(&args).status.success(),
            "unaccepted selector unexpectedly succeeded"
        );
        assert!(!root.join("z-retry/output").exists());
        assert_eq!(fs::read_dir(&good_runs).unwrap().count(), 1);
    }

    let retry = call(&[
        "batch",
        ".",
        "--content-gate",
        "--only-project",
        "z-retry",
        "--json",
    ]);
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    let retry: serde_json::Value = serde_json::from_slice(&retry.stdout).unwrap();
    assert_eq!(retry["selected_project"], "z-retry");
    assert_eq!(retry["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(retry["jobs"][0]["project_id"], "z-retry");
    assert_eq!(retry["jobs"][0]["outcome"], "built");
    assert_eq!(retry["retry_projects"], serde_json::json!([]));
    assert_eq!(retry["publication_approved"], false);
    let self_check = call(&[
        "batch",
        "z-retry",
        "--content-gate",
        "--only-project",
        ".",
        "--dry-run",
        "--json",
    ]);
    assert!(self_check.status.success());
    let self_check: serde_json::Value = serde_json::from_slice(&self_check.stdout).unwrap();
    assert_eq!(self_check["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(self_check["jobs"][0]["project_id"], ".");
    assert_eq!(self_check["jobs"][0]["outcome"], "ready");
    assert_eq!(
        fs::read_dir(root.join("z-retry/output/batch-content"))
            .unwrap()
            .count(),
        1
    );

    let new = Path::new(retry["jobs"][0]["artifacts"][0].as_str().unwrap());
    assert!(new.starts_with(root.join("z-retry/output/batch-content")));
    assert!(fs::read(new).unwrap().starts_with(b"PK"));
    assert_eq!(fs::read(prior).unwrap(), original);
    assert_eq!(fs::read_dir(good_runs).unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(root.join("a-good/body.md")).unwrap(),
        before[0].2
    );
    assert_eq!(
        fs::read_to_string(root.join("z-retry/body.md")).unwrap(),
        corrected
    );
    assert!(root
        .canonicalize()
        .unwrap()
        .parent()
        .is_some_and(|parent| parent == temp));
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("abf-gated-retry-"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn sealed_attempt_cli_checks_one_explicit_run_without_rebuilding_or_touching_it() {
    use std::{fs, path::Path};
    let parent = std::env::temp_dir().canonicalize().unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = parent.join(format!("abf-inspect-cli-{}-{stamp}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Bookfile.toml"),
        "[book]\ntitle='LocalReceipt'\n[[chapters]]\nsource='body.md'\n[visual]\nemit_artwork=false\n").unwrap();
    fs::write(
        root.join("body.md"),
        "# Journal\n\nSynthetic sealed artifact.\n",
    )
    .unwrap();
    let command = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let build = command(&["batch", ".", "--content-gate", "--json"]);
    assert!(build.status.success());
    let json: serde_json::Value = serde_json::from_slice(&build.stdout).unwrap();
    let job = &json["jobs"][0];
    let recorded = &job["attempt_receipt"];
    let run = recorded["receipt"]["run_id"].as_str().unwrap();
    let retained = recorded["receipt_blake3"].as_str().unwrap();
    let epub = Path::new(job["artifacts"][0].as_str().unwrap());
    let path = epub.parent().unwrap().join("batch-receipt.json");
    let original_epub = fs::read(epub).unwrap();
    let original_receipt = fs::read(&path).unwrap();
    let inspection = command(&[
        "batch",
        ".",
        "--inspect-run",
        run,
        "--receipt-blake3",
        retained,
        "--json",
    ]);
    assert!(
        inspection.status.success(),
        "{}",
        String::from_utf8_lossy(&inspection.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&inspection.stdout).unwrap();
    assert_eq!(result["operation"], "inspect_run");
    assert_eq!(result["verified"], true);
    assert_eq!(result["read_only"], true);
    assert_eq!(result["publication_approved"], false);
    assert_eq!(result["run_id"], run);
    assert_eq!(result["receipt_blake3"], retained);
    assert_eq!(
        result["artifact"]["blake3"],
        abf_ir::content_fingerprint(&original_epub)
    );
    assert_eq!(
        result["artifact_label"],
        format!("output/batch-content/{run}/LocalReceipt.epub")
    );
    assert_eq!(result["content_gate"]["errors"], serde_json::json!({}));
    assert_eq!(fs::read(epub).unwrap(), original_epub);
    assert_eq!(fs::read(&path).unwrap(), original_receipt);
    assert_eq!(
        fs::read_dir(root.join("output/batch-content"))
            .unwrap()
            .count(),
        1
    );

    for invalid in [
        vec![
            "batch",
            ".",
            "--inspect-run",
            run,
            "--receipt-blake3",
            retained,
            "--content-gate",
            "--json",
        ],
        vec![
            "batch",
            ".",
            "--inspect-run",
            run,
            "--receipt-blake3",
            retained,
            "--dry-run",
            "--json",
        ],
        vec![
            "batch",
            ".",
            "--inspect-run",
            run,
            "--receipt-blake3",
            retained,
            "--only-project",
            ".",
            "--json",
        ],
        vec![
            "batch",
            ".",
            ".",
            "--inspect-run",
            run,
            "--receipt-blake3",
            retained,
            "--json",
        ],
        vec!["batch", ".", "--inspect-run", run, "--json"],
        vec!["batch", ".", "--receipt-blake3", retained, "--json"],
    ] {
        assert!(!command(&invalid).status.success());
    }

    let mut modified = original_epub.clone();
    *modified.last_mut().unwrap() ^= 1;
    fs::write(epub, &modified).unwrap();
    let rejected = command(&[
        "batch",
        ".",
        "--inspect-run",
        run,
        "--receipt-blake3",
        retained,
        "--json",
    ]);
    assert_eq!(rejected.status.code(), Some(2));
    let result: serde_json::Value = serde_json::from_slice(&rejected.stdout).unwrap();
    assert_eq!(result["verified"], false);
    assert_eq!(result["error_code"], "artifact_changed");
    assert!(result.get("artifact_label").is_none());
    assert_eq!(fs::read(epub).unwrap(), modified);
    assert_eq!(fs::read(&path).unwrap(), original_receipt);
    assert_eq!(
        fs::read_dir(root.join("output/batch-content"))
            .unwrap()
            .count(),
        1
    );
    assert!(root
        .canonicalize()
        .unwrap()
        .parent()
        .is_some_and(|path| path == parent));
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("abf-inspect-cli-"));
    fs::remove_dir_all(root).unwrap();
}
