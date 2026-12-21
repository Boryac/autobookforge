#![cfg(windows)]
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for name in ["draft.md", "review.html", "tampered.html", "receipt.json", "reply.json", "modified.json"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn checks_exact_historical_feedback_after_manuscript_changes() {
    let root = std::env::temp_dir().join(format!("abf-detached-feedback-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    let root = &fixture.0;
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root).args(args).output().unwrap();
    fs::write(root.join("draft.md"), "# Harbor\n\n甲迫不急待地出发。乙也迫不急待地出发。\n\nPrivate fixture text.\n").unwrap();
    let output = run(&["review", "draft.md", "--out", "review.html", "--json"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(receipt["notes"].as_u64().unwrap() > 0);
    let package = receipt["blake3"].as_str().unwrap();
    let receipt_digest = abf_ir::content_fingerprint(&output.stdout);
    let receipt_file = root.join("receipt.json");
    let original_html = fs::read(root.join("review.html")).unwrap();
    fs::write(&receipt_file, &output.stdout).unwrap();
    let feedback = json!([1, package, [[1, "needs_discussion"]]]);
    let reply = root.join("reply.json");
    fs::write(&reply, serde_json::to_vec(&feedback).unwrap()).unwrap();

    fs::write(root.join("draft.md"), "# Updated\n\nCompletely changed.\n").unwrap();
    assert!(!run(&["review", "draft.md", "--feedback", "reply.json", "--package", "review.html", "--package-blake3", package]).status.success());
    fs::remove_file(root.join("draft.md")).unwrap();
    let check = |html: &str, receipt: &str, digest: &str| run(&[
        "review-feedback-check", "--package", html, "--receipt", receipt, "--receipt-blake3", digest, "--feedback", "reply.json"
    ]);
    let result = check("review.html","receipt.json",&receipt_digest);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let checked: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(checked["exact_historical_package_verified"], true);
    assert_eq!(checked["current_manuscript_verified"], false);
    assert_eq!(checked["reviewer_identity_verified"], false);
    assert_eq!(checked["changes_applied"], false);
    assert_eq!(checked["publication_approved"], false);
    assert_eq!(checked["counts"]["needs_discussion"], 1);
    assert!(!checked.to_string().contains("Private fixture"));
    assert!(!checked.to_string().contains("review.html"));

    let mut changed = original_html.clone();
    changed[15] ^= 1;
    fs::write(root.join("tampered.html"), changed).unwrap();
    assert!(!check("tampered.html", "receipt.json", &receipt_digest).status.success());
    let mut changed_receipt = output.stdout.clone(); changed_receipt.push(b' ');
    fs::write(root.join("modified.json"), changed_receipt).unwrap();
    assert!(!check("review.html", "modified.json", &receipt_digest).status.success());
    fs::write(&reply, serde_json::to_vec(&json!([1, package, [[4097, "request_change"]]])).unwrap()).unwrap();
    assert!(!check("review.html","receipt.json",&receipt_digest).status.success());
    assert_eq!(fs::read(root.join("review.html")).unwrap(), original_html);
    assert_eq!(fs::read(receipt_file).unwrap(), output.stdout);
    assert!(!root.join("draft.md").exists());
}
