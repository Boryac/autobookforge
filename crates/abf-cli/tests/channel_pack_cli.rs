use std::path::Path;
use std::process::{Command, Output};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn channel_pack_copies_artifact_and_emits_manifest_but_blockers_write_nothing() {
    let root = std::env::temp_dir().join(format!("abf-channel-pack-cli-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("manuscript.txt"), "第一章 出发\n\n书稿正文。").unwrap();
    let build = run(&root, &["convert", "manuscript.txt", "--out", "built"]);
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let epub = std::fs::read_dir(root.join("built"))
        .unwrap()
        .flatten()
        .map(|ent| ent.path())
        .find(|p| p.extension().and_then(|x| x.to_str()) == Some("epub"))
        .unwrap();
    let metadata = root.join("meta.json");
    std::fs::write(&metadata, r#"{"title":"样书","author":"示例","language":"zh-CN","description":"一份供离线测试的电子书简介"}"#).unwrap();
    let args = |dir| {
        [
            "channel-pack",
            "--channel",
            "kdp",
            "--metadata",
            "meta.json",
            "--artifact",
            epub.to_str().unwrap(),
            "--out",
            dir,
        ]
    };
    let ok = run(&root, &args("bundle"));
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let packaged = std::fs::read(root.join("bundle/publication.epub")).unwrap();
    assert_eq!(packaged, std::fs::read(&epub).unwrap());
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("bundle/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["mode"], "manual-handoff");
    assert_eq!(manifest["channel"]["id"], "kdp");
    assert_eq!(manifest["artifacts"][0]["bytes"], packaged.len());
    assert_eq!(
        manifest["artifacts"][0]["blake3"],
        abf_ir::fingerprint::content_fingerprint(&packaged)
    );
    assert!(!run(&root, &args("bundle")).status.success());
    std::fs::write(&metadata, r#"{"title":"简介缺失"}"#).unwrap();
    assert!(!run(&root, &args("rejected")).status.success());
    assert!(!root.join("rejected").exists());
    std::fs::write(
        &metadata,
        r#"{"title":"样书","author":"示例","language":"zh-CN","description":"说明"}"#,
    )
    .unwrap();
    std::fs::write(root.join("fake.epub"), b"not epub").unwrap();
    assert!(
        !run(
            &root,
            &[
                "channel-pack",
                "--channel",
                "kdp",
                "--metadata",
                "meta.json",
                "--artifact",
                "fake.epub",
                "--out",
                "bad"
            ]
        )
        .status
        .success()
    );
    assert!(!root.join("bad").exists());
    // A well-formed first stored mimetype entry alone passes the old envelope
    // check, but it does not make an archive with a readable book.
    let mime_only = &packaged[..58];
    assert_eq!(&mime_only[38..], b"application/epub+zip");
    let deceptive_source = root.join("valid-looking-title.epub");
    std::fs::write(&deceptive_source, mime_only).unwrap();
    let hollow = run(
        &root,
        &[
            "channel-pack",
            "--channel",
            "kdp",
            "--metadata",
            "meta.json",
            "--artifact",
            "valid-looking-title.epub",
            "--out",
            "hollow",
        ],
    );
    assert!(!hollow.status.success());
    assert!(String::from_utf8_lossy(&hollow.stderr).contains("could not be parsed"));
    assert!(!root.join("hollow").exists());
    assert_eq!(std::fs::read(deceptive_source).unwrap(), mime_only);
    assert_eq!(std::fs::read(epub).unwrap(), packaged);
    // This directory was freshly created for this test; only its synthetic files are removed.
    std::fs::remove_dir_all(root).unwrap();
}
