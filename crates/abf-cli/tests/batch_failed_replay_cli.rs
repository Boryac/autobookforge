#![cfg(windows)]

use serde_json::Value;
use std::{fs, path::PathBuf, process::{Command, Output}, sync::atomic::{AtomicU64, Ordering}, time::{SystemTime, UNIX_EPOCH}};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct LocalFixture {
    parent: PathBuf,
    root: PathBuf,
}

impl LocalFixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        // Parallel tests can see the same clock tick on Windows.
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = parent.join(format!("abf-failed-replay-{}-{nonce}-{serial}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { parent, root }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&self.root).args(args).output().unwrap()
    }
}

impl Drop for LocalFixture {
    fn drop(&mut self) {
        if self.root.parent() == Some(self.parent.as_path())
            && self.root.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("abf-failed-replay-"))
            && self.root.canonicalize().as_ref().ok() == Some(&self.root)
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn parse(output: Output, ok: bool) -> Value {
    assert_eq!(output.status.success(), ok, "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn exact_failed_subset_replay_rejects_stale_inputs_before_any_build_and_keeps_success() {
    let fixture = LocalFixture::new();
    for id in ["alpha", "beta", "gamma", "other-root"] {
        fs::create_dir(fixture.root.join(id)).unwrap();
    }
    for id in ["alpha", "beta", "gamma"] {
        fs::write(fixture.root.join(id).join("Bookfile.toml"), format!(
            "[book]\ntitle='{id} offline replay'\n[[chapters]]\nsource='draft.md'\n"
        )).unwrap();
    }
    fs::write(fixture.root.join("alpha/draft.md"), "# Volume\n\nExisting completed source stays untouched.").unwrap();
    let output = fixture.run(&["batch", ".", "--content-gate", "--json"]);
    assert_eq!(output.status.code(), Some(2), "{}", String::from_utf8_lossy(&output.stderr));
    let previous: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(previous["retry_projects"], serde_json::json!(["beta", "gamma"]));
    assert!(previous["retry_root_blake3"].as_str().is_some_and(|x| x.len() == 64));
    let success = previous["jobs"].as_array().unwrap().iter().find(|x| x["project_id"] == "alpha").unwrap();
    assert_eq!(success["outcome"], "built");
    let alpha_epub = PathBuf::from(success["artifacts"][0].as_str().unwrap());
    let alpha_bytes = fs::read(&alpha_epub).unwrap();
    let alpha_mtime = fs::metadata(&alpha_epub).unwrap().modified().unwrap();
    fs::write(fixture.root.join("prior.json"), &output.stdout).unwrap();
    let hash = abf_ir::content_fingerprint(&output.stdout);
    let replay = |extra: &[&str]| {
        let mut args = vec!["batch", ".", "--content-gate", "--json", "--retry-report", "prior.json", "--retry-report-blake3", hash.as_str()];
        args.extend_from_slice(extra);
        fixture.run(&args)
    };
    fs::write(fixture.root.join("beta/draft.md"), "# Volume\n\nReviewed source for beta is ready.").unwrap();
    fs::write(fixture.root.join("gamma/draft.md"), "# Volume\n\nReviewed source for gamma revision A.").unwrap();

    let bad_id = replay(&["--dry-run", "--retry-project", "alpha"]);
    assert!(!bad_id.status.success() && bad_id.stdout.is_empty());
    let bad_root = fixture.run(&["batch","other-root","--content-gate","--json","--retry-report","prior.json","--retry-report-blake3",&hash,"--dry-run"]);
    assert!(!bad_root.status.success() && String::from_utf8_lossy(&bad_root.stderr).contains("not bound"));
    let bad_digest = fixture.run(&["batch",".","--content-gate","--json","--retry-report","prior.json","--retry-report-blake3",&"0".repeat(64),"--dry-run"]);
    assert!(!bad_digest.status.success() && String::from_utf8_lossy(&bad_digest.stderr).contains("BLAKE3 mismatch"));

    let preview = parse(replay(&["--dry-run"]), true);
    assert_eq!(preview["operation"], "failed_batch_replay");
    assert_eq!(preview["jobs"].as_array().unwrap().len(), 2);
    let beta = &preview["jobs"][0];
    let gamma = &preview["jobs"][1];
    assert_eq!((beta["project_id"].as_str(), gamma["project_id"].as_str()), (Some("beta"), Some("gamma")));
    for row in [beta,gamma] {
        assert_eq!(row["outcome"], "ready");
        assert_eq!(row["artifacts"], serde_json::json!([]));
        assert!(row["attempt_receipt"].is_null());
    }
    let beta_auth = format!("beta={}", beta["inputs_blake3"].as_str().unwrap());
    let gamma_auth = format!("gamma={}", gamma["inputs_blake3"].as_str().unwrap());
    let missing = replay(&["--retry-input", &beta_auth]);
    assert!(!missing.status.success() && String::from_utf8_lossy(&missing.stderr).contains("every selected failed ID"));

    fs::write(fixture.root.join("gamma/draft.md"), "# Volume\n\nChanged source for gamma revision B.").unwrap();
    let stale = replay(&["--retry-input", &beta_auth, "--retry-input", &gamma_auth]);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("rerun the failed-only dry-run"));
    assert!(!fixture.root.join("beta/output").exists() && !fixture.root.join("gamma/output").exists());

    let built = parse(replay(&["--retry-project","beta","--retry-input",&beta_auth]), true);
    assert_eq!(built["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(built["jobs"][0]["project_id"], "beta");
    assert_eq!(built["jobs"][0]["outcome"], "built");
    assert!(built["jobs"][0]["attempt_receipt"].is_object());
    assert!(PathBuf::from(built["jobs"][0]["artifacts"][0].as_str().unwrap()).is_file());
    assert!(!fixture.root.join("gamma/output").exists());
    assert_eq!(fs::read(&alpha_epub).unwrap(), alpha_bytes);
    assert_eq!(fs::metadata(&alpha_epub).unwrap().modified().unwrap(), alpha_mtime);
}


#[test]
fn chained_replay_uses_only_its_exact_still_failed_rows_and_never_rebuilds_success() {
    let fixture = LocalFixture::new();
    for id in ["alpha", "beta", "gamma", "omitted", "other-root"] {
        fs::create_dir(fixture.root.join(id)).unwrap();
        if id != "other-root" {
            fs::write(fixture.root.join(id).join("Bookfile.toml"), format!(
                "[book]\ntitle='{id} chained replay'\n[[chapters]]\nsource='draft.md'\n"
            )).unwrap();
        }
    }
    fs::write(fixture.root.join("alpha/draft.md"), "# Start\n\nPrior successful delivery.").unwrap();
    let original = fixture.run(&["batch", ".", "--content-gate", "--json"]);
    let initial: Value = serde_json::from_slice(&original.stdout).unwrap();
    assert!(!original.status.success());
    assert_eq!(initial["retry_projects"], serde_json::json!(["beta", "gamma", "omitted"]));
    let alpha = initial["jobs"].as_array().unwrap().iter().find(|row| row["project_id"] == "alpha").unwrap();
    let delivered = PathBuf::from(alpha["artifacts"][0].as_str().unwrap());
    let before = (fs::read(&delivered).unwrap(), fs::metadata(&delivered).unwrap().modified().unwrap());
    fs::write(fixture.root.join("initial.json"), &original.stdout).unwrap();
    let original_digest = abf_ir::content_fingerprint(&original.stdout);

    fs::write(fixture.root.join("beta/draft.md"), "# Start\n\nReady in the first replay.").unwrap();
    let gamma_config = fixture.root.join("gamma/Bookfile.toml");
    let gamma_config_bytes = fs::read(&gamma_config).unwrap();
    fs::remove_file(&gamma_config).unwrap();
    let replay = fixture.run(&["batch", ".", "--content-gate", "--json", "--retry-report", "initial.json",
        "--retry-report-blake3", &original_digest, "--retry-project", "beta", "--retry-project", "gamma", "--dry-run"]);
    let first: Value = serde_json::from_slice(&replay.stdout).unwrap();
    assert!(!replay.status.success());
    assert_eq!(first["operation"], "failed_batch_replay");
    assert_eq!(first["content_gate"], true);
    assert_eq!(first["retry_projects"], serde_json::json!(["gamma"]));
    assert_eq!(first["jobs"][0]["outcome"], "ready");
    assert_eq!(first["jobs"][1]["outcome"], "failed");
    assert_eq!(first["jobs"][1]["project_id"], "gamma");
    assert_eq!(first["jobs"][1]["reason"], "project_resolution_failed");
    assert!(first["jobs"][1]["attempt_receipt"].is_null());
    assert_eq!(first["jobs"][1]["artifacts"], serde_json::json!([]));
    assert!(!fixture.root.join("beta/output").exists());
    assert!(!fixture.root.join("gamma/output").exists());
    let guidance = first["build_review_guidance"].as_str().expect("ready rows have handoff instructions");
    assert!(guidance.contains("reuse the exact prior report"));
    assert!(guidance.contains("prior_report_blake3"));
    assert!(guidance.contains("--retry-input"));
    assert!(guidance.contains("still failed"));
    let beta_binding = format!("beta={}", first["jobs"][0]["inputs_blake3"].as_str().unwrap());
    fs::write(fixture.root.join("replay.json"), &replay.stdout).unwrap();
    let replay_digest = abf_ir::content_fingerprint(&replay.stdout);
    let chained = |root: &str, report: &str, hash: &str, extra: &[&str]| {
        let mut args = vec!["batch", root, "--content-gate", "--json", "--retry-report", report, "--retry-report-blake3", hash];
        args.extend_from_slice(extra);
        fixture.run(&args)
    };

    let wrong_root = chained("other-root", "replay.json", &replay_digest, &["--dry-run"]);
    assert!(!wrong_root.status.success() && String::from_utf8_lossy(&wrong_root.stderr).contains("not bound"));
    let wrong_digest = chained(".", "replay.json", &original_digest, &["--dry-run"]);
    assert!(!wrong_digest.status.success() && String::from_utf8_lossy(&wrong_digest.stderr).contains("BLAKE3 mismatch"));
    for id in ["alpha", "beta", "omitted"] {
        let denied = chained(".", "replay.json", &replay_digest, &["--dry-run", "--retry-project", id]);
        assert!(!denied.status.success() && denied.stdout.is_empty(), "ineligible project {id}");
    }
    let wrong_receipt_for_ready = chained(".", "replay.json", &replay_digest,
        &["--retry-project", "beta", "--retry-input", &beta_binding]);
    assert!(!wrong_receipt_for_ready.status.success() && wrong_receipt_for_ready.stdout.is_empty());
    assert!(!fixture.root.join("beta/output").exists());
    let mut tampered = first;
    tampered["retry_projects"] = serde_json::json!(["beta", "gamma"]);
    let modified = serde_json::to_vec(&tampered).unwrap();
    fs::write(fixture.root.join("modified.json"), &modified).unwrap();
    let denied = chained(".", "modified.json", &abf_ir::content_fingerprint(&modified), &["--dry-run"]);
    assert!(!denied.status.success() && String::from_utf8_lossy(&denied.stderr).contains("exactly match"));

    fs::write(&gamma_config, gamma_config_bytes).unwrap();
    fs::write(fixture.root.join("gamma/draft.md"), "# Start\n\nReviewed content for the second attempt.").unwrap();
    let no_input_binding = chained(".", "replay.json", &replay_digest, &[]);
    assert!(!no_input_binding.status.success());
    assert!(!fixture.root.join("gamma/output").exists());
    let preview = parse(chained(".", "replay.json", &replay_digest, &["--dry-run"]), true);
    assert_eq!(preview["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(preview["jobs"][0]["project_id"], "gamma");
    assert_eq!(preview["jobs"][0]["outcome"], "ready");
    let approved = format!("gamma={}", preview["jobs"][0]["inputs_blake3"].as_str().unwrap());
    let built = parse(chained(".", "replay.json", &replay_digest, &["--retry-input", &approved]), true);
    assert_eq!(built["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(built["jobs"][0]["project_id"], "gamma");
    assert_eq!(built["jobs"][0]["outcome"], "built");
    assert_eq!(built["retry_projects"], serde_json::json!([]));
    assert!(PathBuf::from(built["jobs"][0]["artifacts"][0].as_str().unwrap()).is_file());
    assert!(!fixture.root.join("beta/output").exists());
    assert!(!fixture.root.join("omitted/output").exists());
    assert_eq!((fs::read(&delivered).unwrap(), fs::metadata(&delivered).unwrap().modified().unwrap()), before);
}
