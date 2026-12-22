#![cfg(windows)]
use serde_json::Value;
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn art_bundle_publishes_portable_verified_assets_without_clobber() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let parent = std::env::temp_dir().join(format!("abf-art-cli-{}-{nonce}", std::process::id()));
    fs::create_dir(&parent).unwrap();
    let original = include_bytes!("fixtures/local-raster-fixture.epub");
    fs::write(parent.join("sample.epub"), original).unwrap();
    let run = |input: &str, out: &str| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&parent)
            .args(["epub-art-bundle", input, "--out", out])
            .output()
            .unwrap()
    };
    let empty = parent.join("existing");
    fs::create_dir(&empty).unwrap();
    assert!(!run("sample.epub", "existing").status.success());
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);

    let built = run("sample.epub", "bundle");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let receipt: Value = serde_json::from_slice(&built.stdout).unwrap();
    let bundle = parent.join("bundle");
    let report_bytes = fs::read(bundle.join("epub-art.json")).unwrap();
    let manifest: Value = serde_json::from_slice(&report_bytes).unwrap();
    let book: Value = serde_json::from_slice(&fs::read(bundle.join("book.json")).unwrap()).unwrap();
    assert_eq!(book["meta"]["title"], "Local raster fixture");
    assert_eq!(manifest["version"], 1);
    assert!(manifest.get("captions").is_none());
    assert_eq!(manifest["cover"], "image-0001.png");
    let artifact = fs::read(bundle.join("assets/epub/image-0001.png")).unwrap();
    assert!(artifact.starts_with(b"\x89PNG\r\n\x1a\n"));
    let entry = &manifest["images"][0];
    assert_eq!(entry["filename"], "image-0001.png");
    assert_eq!(entry["media_type"], "image/png");
    assert_eq!(entry["source_member"], "OEBPS/images/cover.png");
    assert_eq!(entry["bytes"], artifact.len());
    assert_eq!(entry["blake3"], abf_ir::content_fingerprint(&artifact));
    assert_eq!(receipt["images"], 1);
    assert_eq!(receipt["assets"], "assets/epub");
    assert_eq!(
        receipt["source_fingerprint_blake3"],
        abf_ir::content_fingerprint(original)
    );
    let placements = manifest["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 2);
    assert_eq!(placements[0]["spine_index"], 0);
    assert_eq!(placements[0]["source_member"], "OEBPS/text/ch1.xhtml");
    assert_eq!(placements[0]["image_index"], 0);
    assert_eq!(placements[0]["alt"], "Fixture art");
    assert_eq!(placements[1]["image_index"], 3);
    assert_eq!(placements[1]["filename"], "image-0001.png");
    assert_eq!(manifest["omitted"]["non_local_or_invalid_reference"], 2);
    assert_eq!(fs::read_dir(bundle.join("assets/epub")).unwrap().count(), 1);

    assert!(!run("sample.epub", "bundle").status.success());
    assert_eq!(
        fs::read(bundle.join("epub-art.json")).unwrap(),
        report_bytes
    );
    assert_eq!(fs::read(parent.join("sample.epub")).unwrap(), original);
    fs::write(parent.join("broken.epub"), b"not a ZIP").unwrap();
    assert!(!run("broken.epub", "invalid-output").status.success());
    assert!(!parent.join("invalid-output").exists());
    assert!(!fs::read_dir(&parent).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".abf-epub-art-stage-")));
    fs::remove_dir_all(parent).unwrap();
}
