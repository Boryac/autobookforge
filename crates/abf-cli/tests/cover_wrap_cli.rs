use std::path::Path;
use std::process::{Command, Output};

fn run(manifest: &Path, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf"))
        .arg("cover-wrap").arg(manifest).arg("--out").arg(output)
        .output().unwrap()
}

#[test]
fn cover_wrap_cli_emits_real_proof_and_rejects_overwrite_and_traversal() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/cover-wrap/cover.json");
    let dir = std::env::temp_dir().join(format!("abf-cover-wrap-cli-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let output = dir.join("proof.svg");
    let first = run(&example, &output);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let proof = std::fs::read_to_string(&output).unwrap();
    assert!(proof.contains("width=\"314.500mm\" height=\"216.000mm\""));
    for token in ["back-art", "spine-art", "front-art", "trim-guide", "front-safe-guide"] {
        assert!(proof.contains(token));
    }
    assert!(!proof.contains("isbn-panel"));
    assert!(!run(&example, &output).status.success());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), proof);

    let mut broken: serde_json::Value = serde_json::from_slice(&std::fs::read(example).unwrap()).unwrap();
    broken["front"]["image"] = serde_json::json!("../private.png");
    let invalid = dir.join("invalid.json");
    let rejected = dir.join("rejected.svg");
    std::fs::write(&invalid, serde_json::to_vec(&broken).unwrap()).unwrap();
    let rejected_run = run(&invalid, &rejected);
    assert!(!rejected_run.status.success());
    assert!(!rejected.exists());

    std::fs::remove_file(output).unwrap();
    std::fs::remove_file(invalid).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn cover_wrap_cli_reserves_isbn_quiet_zone_and_rejects_invalid_and_undersized_input() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/cover-wrap/cover.json");
    let dir = std::env::temp_dir().join(format!("abf-cover-wrap-isbn-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let output = dir.join("proof.svg");
    let with_isbn = |manifest: &Path, out: &Path, isbn: &str| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .arg("cover-wrap").arg(manifest).arg("--out").arg(out).arg("--isbn").arg(isbn)
            .output().unwrap()
    };
    let first = with_isbn(&example, &output, "978-0-306-40615-7");
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let svg = std::fs::read_to_string(&output).unwrap();
    assert!(svg.contains(r#"id="isbn-panel" role="img" aria-label="ISBN 9780306406157""#));
    assert!(svg.contains(r#"id="isbn-label""#));
    assert!(svg.contains(r#"width="37290" height="26400" viewBox="0 0 113 80""#));
    assert!(svg.contains(r#"<rect width="113" height="80" fill="white"/>"#));
    assert!(svg.contains(r#"<rect x="11" y="0" width="1" height="74"/>"#));
    assert!(svg.contains(r#"<rect x="105" y="0" width="1" height="74"/>"#));
    assert!(!with_isbn(&example, &output, "9780306406157").status.success());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), svg);

    let rejected = dir.join("rejected.svg");
    assert!(!with_isbn(&example, &rejected, "9780306406158").status.success());
    assert!(!with_isbn(&example, &rejected, &"9".repeat(65)).status.success());
    assert!(!rejected.exists());
    let mut undersized: serde_json::Value = serde_json::from_slice(&std::fs::read(&example).unwrap()).unwrap();
    undersized["spec"]["trim_width_um"] = 45_000.into();
    let narrow = dir.join("narrow.json");
    std::fs::write(&narrow, serde_json::to_vec(&undersized).unwrap()).unwrap();
    let base = dir.join("narrow-base.svg");
    assert!(run(&narrow, &base).status.success());
    assert!(!with_isbn(&narrow, &rejected, "9780306406157").status.success());
    assert!(!rejected.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
