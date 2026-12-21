use abf_project::history::{HISTORY_FILE, SNAPSHOT_DIR, load_history};
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn history_snapshot_preview_observes_exact_rollback_targets_without_writing() {
    let root = std::env::temp_dir().join(format!(
        "abf-snapshot-preview-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    let json = |out: Output| -> Value { serde_json::from_slice(&ok(out)).unwrap() };
    let export = root.join("output");
    let source = root.join("Harbor.md");
    let build = |text: &str| {
        fs::write(&source, text).unwrap();
        ok(run(&["convert", "Harbor.md", "--out", "output"]));
        load_history(&export).entries[0].snapshot.clone()
    };
    let old = build("# Harbor\n\nAn early draft of a coastal report.\n");
    let second_source = "# Harbor\n\nA revised coastal report with new observations.\n";
    let second = build(second_source);
    assert_ne!(old, second);
    let history = export.join(HISTORY_FILE);
    let history_before = fs::read(&history).unwrap();
    let archived = export.join(SNAPSHOT_DIR).join(&old).join("Harbor.epub");
    let existing = export.join("Harbor.epub");
    let archive_bytes = fs::read(&archived).unwrap();
    let current_bytes = fs::read(&existing).unwrap();
    assert_ne!(archive_bytes, current_bytes);
    let preview = |id: &str, expected: Option<&str>| {
        let mut args = vec!["history", "output", "--inspect-snapshot", id];
        if let Some(digest) = expected {
            args.extend(["--snapshot-blake3", digest]);
        }
        run(&args)
    };
    let data = json(preview(&old, None));
    assert_eq!(data["snapshot"], old);
    assert_eq!(data["read_only"], true);
    assert_eq!(data["legacy_snapshot_authenticity_verified"], false);
    assert_eq!(data["retained_digest_verified"], false);
    let digest = data["snapshot_blake3"].as_str().unwrap();
    let row = data["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["file"] == "Harbor.epub")
        .unwrap();
    assert_eq!(row["current_status"], "different");
    assert_eq!(row["archived"]["bytes"], archive_bytes.len());
    assert_eq!(
        row["archived"]["blake3"],
        abf_ir::content_fingerprint(&archive_bytes)
    );
    assert_eq!(
        row["current"]["blake3"],
        abf_ir::content_fingerprint(&current_bytes)
    );
    assert_eq!(
        json(preview(&old, Some(digest)))["retained_digest_verified"],
        true
    );
    assert!(!preview(&old, Some(&"0".repeat(64))).status.success());
    assert!(!preview("../escape", None).status.success());
    assert!(!preview(&"1".repeat(64), None).status.success());
    let now = json(preview(&second, None));
    assert!(
        now["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["file"] == "Harbor.epub" && a["current_status"] == "identical")
    );
    assert_eq!(fs::read(&history).unwrap(), history_before);
    assert_eq!(fs::read(&existing).unwrap(), current_bytes);
    assert_eq!(fs::read(&archived).unwrap(), archive_bytes);

    #[cfg(windows)]
    {
        let recover = |destination: &str, retained: &str| {
            run(&[
                "history",
                "output",
                "--inspect-snapshot",
                &old,
                "--snapshot-blake3",
                retained,
                "--recover-to",
                destination,
            ])
        };
        assert!(!recover("wrong-digest", &"0".repeat(64)).status.success());
        assert!(!root.join("wrong-digest").exists());
        assert!(!recover("output/unsafe-child", digest).status.success());
        assert!(!export.join("unsafe-child").exists());
        let mut tampered = archive_bytes.clone();
        *tampered.last_mut().unwrap() ^= 1;
        fs::write(&archived, &tampered).unwrap();
        assert!(!recover("tampered", digest).status.success());
        assert!(!root.join("tampered").exists());
        assert_eq!(fs::read(&archived).unwrap(), tampered);
        fs::write(&archived, &archive_bytes).unwrap();

        let report = json(recover("restored-older", digest));
        assert_eq!(report["snapshot"], old);
        assert_eq!(report["snapshot_blake3"], digest);
        assert_eq!(report["current_output_replaced"], false);
        assert_eq!(report["historical_authenticity_verified"], false);
        assert_eq!(report["publication_approved"], false);
        let rows = report["files"].as_array().unwrap();
        assert_eq!(rows.len(), data["artifacts"].as_array().unwrap().len());
        assert_eq!(
            fs::read_dir(root.join("restored-older")).unwrap().count(),
            rows.len()
        );
        for item in rows {
            let name = item["file"].as_str().unwrap();
            let original = fs::read(export.join(SNAPSHOT_DIR).join(&old).join(name)).unwrap();
            assert_eq!(
                fs::read(root.join("restored-older").join(name)).unwrap(),
                original
            );
            assert_eq!(item["blake3"], abf_ir::content_fingerprint(&original));
        }
        assert_eq!(
            fs::read(root.join("restored-older/Harbor.epub")).unwrap(),
            archive_bytes
        );
        assert!(!recover("restored-older", digest).status.success());
        assert!(fs::read_dir(&root).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".abf-snapshot-stage-")
        }));
        assert_eq!(fs::read(&history).unwrap(), history_before);
        assert_eq!(fs::read(&existing).unwrap(), current_bytes);
        assert_eq!(fs::read(&archived).unwrap(), archive_bytes);
    }

    let extra = archived.with_file_name("unregistered.epub");
    fs::write(&extra, "orphan content").unwrap();
    assert!(!preview(&old, None).status.success());
    assert_eq!(fs::read_to_string(&extra).unwrap(), "orphan content");
    fs::remove_file(extra).unwrap();
    fs::remove_file(&existing).unwrap();
    let missing = json(preview(&old, Some(digest)));
    assert!(
        missing["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["file"] == "Harbor.epub" && a["current_status"] == "current_missing")
    );
    assert!(!existing.exists());
    fs::write(&existing, &current_bytes).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), second_source);
    assert_eq!(fs::read(&history).unwrap(), history_before);
    assert_eq!(fs::read(&archived).unwrap(), archive_bytes);
    assert_eq!(fs::read(&existing).unwrap(), current_bytes);
}
