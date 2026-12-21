use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn native_channel_pack_round_trip_checks_exact_receipt_and_artifact_bytes_read_only() {
    let root = std::env::temp_dir().join(format!(
        "abf-channel-verification-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("meta.json"),r#"{"title":"Shore & catalog","author":"Synthetic author","language":"EN-gb","description":"An editorial sample."}"#).unwrap();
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
    // Emit a real archive from the exporter with known explicit OPF values,
    // rather than inferring expectations from convert's chosen filename/title.
    let exact_source = root.join("explicit.epub");
    let mut book = abf_ir::Book::new(abf_ir::BookMeta {
        title: "Shore & catalog".into(),
        language: Some("en-GB".into()),
        ..Default::default()
    });
    let mut chapter = abf_ir::Chapter::new("shore", "First harbor review");
    chapter.push(abf_ir::Block::paragraph(
        "Visible authored fixture content.",
    ));
    book.push(chapter);
    abf_export::EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en-GB")
        .export(&book, None, &exact_source)
        .unwrap();
    let source = exact_source;
    let source_bytes = fs::read(&source).unwrap();
    let created = json(run(&[
        "channel-pack",
        "--channel",
        "kdp",
        "--metadata",
        "meta.json",
        "--artifact",
        source.to_str().unwrap(),
        "--out",
        "package",
        "--json",
    ]));
    let manifest = root.join("package/manifest.json");
    let artifact = root.join("package/publication.epub");
    let original_manifest = fs::read(&manifest).unwrap();
    let digest = created["manifest_blake3"].as_str().unwrap();
    assert_eq!(
        abf_ir::fingerprint::content_fingerprint(&original_manifest),
        digest
    );
    assert_eq!(fs::read(&artifact).unwrap(), source_bytes);

    let verify = |channel: &str, digest: &str| {
        run(&[
            "channel-pack",
            "--channel",
            channel,
            "--verify-dir",
            "package",
            "--manifest-blake3",
            digest,
        ])
    };
    let result = json(verify("kdp", digest));
    assert_eq!(result["verified"], true);
    assert_eq!(result["read_only"], true);
    assert_eq!(result["publication_approved"], false);
    assert_eq!(result["platform_acceptance_checked"], false);
    assert_eq!(result["artifacts"][0]["structure"], "local_epub_text_parse");
    assert_eq!(result["artifacts"][0]["bytes"], source_bytes.len());
    assert_eq!(result["metadata_relation_verified"], false);
    let observed = &result["artifacts"][0]["metadata_comparison"];
    assert_eq!(observed["status"], "observed");
    assert_eq!(observed["title"], "exact_match");
    assert_eq!(observed["language"], "normalized_match");
    assert_eq!(observed.as_object().unwrap().len(), 4);
    let redacted = serde_json::to_string(&result).unwrap();
    for secret in ["Shore & catalog", "en-GB", "EN-gb", "Synthetic author"] {
        assert!(!redacted.contains(secret));
    }

    let inventory = || run(&["channel-pack","--channel","kdp","--verify-dir","package",
        "--manifest-blake3",digest,"--check-handoff-files"]);
    let clean = json(inventory());
    assert_eq!(clean["verified"],true);
    assert_eq!(clean["extra_files_checked"],true);
    assert_eq!(clean["handoff_inventory"]["matches_expected_files"],true);
    assert_eq!(clean["handoff_inventory"]["instruction_contents_verified"],false);
    assert_eq!(clean["handoff_inventory"]["expected_files"],serde_json::json!(["README.txt","manifest.json","publication.epub"]));
    assert_eq!(clean["publication_approved"],false);

    let package=root.join("package");
    let sidecar=package.join("private-draft-name-873125.txt");
    let nested=package.join("private-audit-folder-536714");
    let marker=package.join("INCOMPLETE");
    fs::write(&sidecar,b"this private marker content must not be read or emitted").unwrap();
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("private-proof"),b"kept").unwrap();
    fs::write(&marker,b"test producer marker").unwrap();
    let instructions = fs::read(package.join("README.txt")).unwrap();
    fs::remove_file(package.join("README.txt")).unwrap();

    let ordinary = json(verify("kdp",digest));
    assert_eq!(ordinary["extra_files_checked"],false);
    assert!(ordinary.get("handoff_inventory").is_none());
    let held = inventory();
    assert!(!held.status.success());
    let evidence: Value=serde_json::from_slice(&held.stdout).unwrap();
    assert_eq!(evidence["verified"],true);
    assert_eq!(evidence["handoff_inventory"]["matches_expected_files"],false);
    assert_eq!(evidence["handoff_inventory"]["incomplete_marker_present"],true);
    assert_eq!(evidence["handoff_inventory"]["unexpected_entries_at_least"],2);
    assert_eq!(evidence["handoff_inventory"]["missing_expected_files"],serde_json::json!(["README.txt"]));
    assert_eq!(evidence["publication_approved"],false);
    let observed = String::from_utf8_lossy(&held.stdout).to_string()+&String::from_utf8_lossy(&held.stderr);
    for unshared in ["private-draft-name-873125","private-audit-folder-536714","private-proof","this private marker content"] {
        assert!(!observed.contains(unshared));
    }
    assert_eq!(fs::read(&sidecar).unwrap(),b"this private marker content must not be read or emitted");
    assert_eq!(fs::read(nested.join("private-proof")).unwrap(),b"kept");
    assert_eq!(fs::read(&marker).unwrap(),b"test producer marker");
    assert_eq!(fs::read(&manifest).unwrap(),original_manifest);
    assert_eq!(fs::read(&artifact).unwrap(),source_bytes);

    // An expected name is not enough: an ordinary directory called README is blocked.
    fs::create_dir(package.join("README.txt")).unwrap();
    let wrong_kind=inventory();
    assert!(!wrong_kind.status.success());
    let evidence:Value=serde_json::from_slice(&wrong_kind.stdout).unwrap();
    assert_eq!(evidence["handoff_inventory"]["nonordinary_expected_files"],serde_json::json!(["README.txt"]));
    assert!(package.join("README.txt").is_dir());
    fs::remove_dir(package.join("README.txt")).unwrap();
    fs::remove_file(&sidecar).unwrap();
    fs::remove_file(&marker).unwrap();
    fs::remove_file(nested.join("private-proof")).unwrap();
    fs::remove_dir(&nested).unwrap();
    fs::write(package.join("README.txt"),&instructions).unwrap();

    // Overflow detection is fail-closed but does not read private leaf contents.
    for index in 0..35 { fs::write(package.join(format!("extra-{index:02}")),b"").unwrap(); }
    let overflow=inventory();
    assert!(!overflow.status.success());
    let evidence:Value=serde_json::from_slice(&overflow.stdout).unwrap();
    assert_eq!(evidence["handoff_inventory"]["scan_complete"],false);
    assert_eq!(evidence["handoff_inventory"]["matches_expected_files"],false);
    for index in 0..35 { fs::remove_file(package.join(format!("extra-{index:02}"))).unwrap(); }
    assert_eq!(json(inventory())["handoff_inventory"]["matches_expected_files"],true);

    let check_navigation = |expected: &str| run(&[
        "channel-pack", "--channel", "kdp", "--verify-dir", "package",
        "--manifest-blake3", expected, "--check-epub-navigation",
    ]);
    let ready = json(check_navigation(digest));
    assert_eq!(ready["verified"], true);
    assert_eq!(ready["epub_navigation_review"]["ready"], true);
    assert_eq!(ready["artifacts"][0]["epub_navigation"]["toc_links_checked"], 1);
    assert_eq!(ready["artifacts"][0]["epub_navigation"]["broken_local_targets"], 0);
    assert_eq!(ready["publication_approved"], false);
    assert_eq!(ready["epub_navigation_review"]["conformance_checked"], false);
    assert!(!check_navigation(&"0".repeat(64)).status.success());

    // This minimal packaged EPUB has a valid ZIP and readable OPF/spine,
    // but its sole TOC entry points to a nonexistent fragment in one.xhtml.
    let broken_toc = include_bytes!("fixtures/unresolved-channel-toc.epub");
    fs::write(&artifact, broken_toc).unwrap();
    let mut current: Value = serde_json::from_slice(&original_manifest).unwrap();
    current["artifacts"][0]["bytes"] = serde_json::json!(broken_toc.len());
    current["artifacts"][0]["blake3"] = serde_json::json!(abf_ir::content_fingerprint(broken_toc));
    let current = serde_json::to_vec(&current).unwrap();
    fs::write(&manifest, &current).unwrap();
    let receipt = abf_ir::content_fingerprint(&current);
    assert_eq!(json(verify("kdp", &receipt))["verified"], true);
    let blocked = check_navigation(&receipt);
    assert!(!blocked.status.success());
    let report: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(report["verified"], true);
    assert_eq!(report["epub_navigation_review"]["ready"], false);
    let nav = &report["artifacts"][0]["epub_navigation"];
    assert_eq!(nav["broken_local_targets"], 1);
    assert_eq!(nav["blocking_codes"], serde_json::json!(["broken_local_navigation_targets"]));
    assert!(nav["findings"].as_array().unwrap().iter().any(|detail| detail["code"] == "broken_toc_target"));
    assert_eq!(report["publication_approved"], false);
    let private_output = serde_json::to_string(&report).unwrap();
    for private in ["secret-missing-anchor", "Private chapter title", "Hidden observation test prose", "one.xhtml"] {
        assert!(!private_output.contains(private));
    }
    assert_eq!(fs::read(&manifest).unwrap(), current);
    assert_eq!(fs::read(&artifact).unwrap(), broken_toc);
    assert_eq!(fs::read_dir(root.join("package")).unwrap().count(), 3);
    fs::write(&manifest, &original_manifest).unwrap();
    fs::write(&artifact, &source_bytes).unwrap();

    // A valid freshly supplied manifest receipt can describe a different
    // edition. File integrity is true, but the comparator must disclose it.
    let mut changed: Value = serde_json::from_slice(&original_manifest).unwrap();
    changed["metadata"]["title"] = "Different local title".into();
    let changed = serde_json::to_vec(&changed).unwrap();
    fs::write(&manifest, &changed).unwrap();
    let changed_result = json(verify(
        "kdp",
        &abf_ir::fingerprint::content_fingerprint(&changed),
    ));
    assert_eq!(changed_result["verified"], true);
    assert_eq!(
        changed_result["artifacts"][0]["metadata_comparison"]["title"],
        "different"
    );
    assert_eq!(changed_result["metadata_relation_verified"], false);
    assert_eq!(changed_result["publication_approved"], false);
    assert_eq!(fs::read(&manifest).unwrap(), changed);
    fs::write(&manifest, &original_manifest).unwrap();
    assert!(!verify("apple-books", digest).status.success());
    assert!(!verify("kdp", &"0".repeat(64)).status.success());
    assert!(
        !run(&[
            "channel-pack",
            "--channel",
            "kdp",
            "--verify-dir",
            "package",
            "--manifest-blake3",
            digest,
            "--out",
            "forbidden"
        ])
        .status
        .success()
    );
    assert!(!root.join("forbidden").exists());

    let mut damaged = source_bytes.clone();
    let at = damaged.len() - 1;
    damaged[at] ^= 1;
    fs::write(&artifact, &damaged).unwrap();
    assert!(!verify("kdp", digest).status.success());
    assert_eq!(fs::read(&artifact).unwrap(), damaged);
    fs::remove_file(&artifact).unwrap();
    assert!(!verify("kdp", digest).status.success());
    assert!(!artifact.exists());
    fs::write(&artifact, &source_bytes).unwrap();
    // A matching digest is not a substitute for structural readability: the
    // full first stored mimetype member with no central directory is not EPUB.
    let mime_only = &source_bytes[..58];
    assert_eq!(&mime_only[38..], b"application/epub+zip");
    let mut hollow: Value = serde_json::from_slice(&original_manifest).unwrap();
    hollow["artifacts"][0]["bytes"] = mime_only.len().into();
    hollow["artifacts"][0]["blake3"] = abf_ir::fingerprint::content_fingerprint(mime_only).into();
    let hollow_manifest = serde_json::to_vec(&hollow).unwrap();
    fs::write(&artifact, mime_only).unwrap();
    fs::write(&manifest, &hollow_manifest).unwrap();
    let structural = verify(
        "kdp",
        &abf_ir::fingerprint::content_fingerprint(&hollow_manifest),
    );
    assert!(!structural.status.success());
    assert!(String::from_utf8_lossy(&structural.stderr).contains("could not be parsed"));
    assert_eq!(fs::read(&artifact).unwrap(), mime_only);
    fs::write(&artifact, &source_bytes).unwrap();
    let mut bogus: Value = serde_json::from_slice(&original_manifest).unwrap();
    bogus["artifacts"][0]["file"] = "../actual/article.epub".into();
    let counterfeit = serde_json::to_vec(&bogus).unwrap();
    let forged_digest = abf_ir::fingerprint::content_fingerprint(&counterfeit);
    fs::write(&manifest, &counterfeit).unwrap();
    assert!(!verify("kdp", &forged_digest).status.success());
    assert_eq!(fs::read(&manifest).unwrap(), counterfeit);
    fs::write(&manifest, &original_manifest).unwrap();
    json(verify("kdp", digest));
    assert_eq!(fs::read(&manifest).unwrap(), original_manifest);
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(fs::read(&artifact).unwrap(), source_bytes);
    assert_eq!(fs::read_dir(root.join("package")).unwrap().count(), 3);
}
