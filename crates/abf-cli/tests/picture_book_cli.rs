#[test]
fn picture_book_cli_builds_the_bundled_example_without_overwriting() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/picture-book/book.json");
    let out = std::env::temp_dir().join(format!("abf-fxl-cli-{}.epub", std::process::id()));
    let run = || std::process::Command::new(env!("CARGO_BIN_EXE_abf"))
        .arg("picture-book").arg(&manifest).arg("--out").arg(&out)
        .output().unwrap();
    let first = run();
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let contents = std::fs::read(&out).unwrap();
    assert!(contents.starts_with(b"PK\x03\x04"));
    assert!(contents.windows(b"application/epub+zip".len()).any(|x| x == b"application/epub+zip"));
    assert!(!run().status.success());
    assert_eq!(std::fs::read(&out).unwrap(), contents);
    std::fs::remove_file(out).unwrap();
}
