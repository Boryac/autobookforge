#![cfg(windows)]

use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn recovery_copies_only_exact_sealed_bytes_without_clobber_or_partial_file() {
    let root = std::env::temp_dir().join(format!(
        "abf-recover-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("destination")).unwrap();
    let bookfile = "[book]\ntitle = \"Recovery Harbor\"\n[layout]\nnormalize_spaces=true\n[export]\nformats=[\"epub\"]\n[[chapters]]\nsource=\"chapter.txt\"\n";
    let source = "# Harbor\n\nA ledger rested beside the winter window.\n";
    fs::write(root.join("Bookfile.toml"), bookfile).unwrap();
    fs::write(root.join("chapter.txt"), source).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["batch", "."])
            .args(args)
            .output()
            .unwrap()
    };
    let json = |out: Output| -> Value {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let failed = |out: Output, code: &str| {
        assert_eq!(out.status.code(), Some(2));
        let row: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(row["error_code"], code);
        assert_eq!(row["verified"], false);
    };
    let built = json(run(&["--content-gate", "--json"]));
    let seal = &built["jobs"][0]["attempt_receipt"];
    let id = seal["receipt"]["run_id"].as_str().unwrap();
    let digest = seal["receipt_blake3"].as_str().unwrap();
    let base = root.join("output/batch-content").join(id);
    let sealed = base.join(seal["receipt"]["artifact"]["filename"].as_str().unwrap());
    let exact = fs::read(&sealed).unwrap();
    let receipt = fs::read(base.join("batch-receipt.json")).unwrap();
    let recover = |to: &str, expected: &str| {
        run(&[
            "--recover-run",
            id,
            "--receipt-blake3",
            expected,
            "--recover-to",
            to,
            "--json",
        ])
    };
    let copy = root.join("destination/review-copy.epub");
    let copied = json(recover("destination/review-copy.epub", digest));
    assert_eq!(copied["publication_approved"], false);
    assert_eq!(
        copied["artifact"]["blake3"],
        seal["receipt"]["artifact"]["blake3"]
    );
    assert_eq!(fs::read(&copy).unwrap(), exact);
    failed(
        recover("destination/review-copy.epub", digest),
        "output_unavailable",
    );
    assert_eq!(fs::read(&copy).unwrap(), exact);
    failed(
        recover("destination/wrong-digest.epub", &"0".repeat(64)),
        "receipt_changed",
    );
    let mut tampered = exact.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    fs::write(&sealed, &tampered).unwrap();
    failed(
        recover("destination/tampered.epub", digest),
        "artifact_changed",
    );
    assert_eq!(fs::read(&sealed).unwrap(), tampered);
    fs::write(&sealed, &exact).unwrap();
    fs::write(base.join("INCOMPLETE"), "fixture").unwrap();
    failed(
        recover("destination/incomplete.epub", digest),
        "incomplete_attempt",
    );
    fs::remove_file(base.join("INCOMPLETE")).unwrap();
    let escaping = base.join("NEW.epub");
    assert!(!recover(escaping.to_str().unwrap(), digest).status.success());
    assert!(!escaping.exists());
    assert_eq!(fs::read_dir(root.join("destination")).unwrap().count(), 1);
    assert_eq!(fs::read(&sealed).unwrap(), exact);
    assert_eq!(fs::read(base.join("batch-receipt.json")).unwrap(), receipt);
    assert_eq!(
        fs::read_to_string(root.join("chapter.txt")).unwrap(),
        source
    );
    assert_eq!(
        fs::read_to_string(root.join("Bookfile.toml")).unwrap(),
        bookfile
    );
}
