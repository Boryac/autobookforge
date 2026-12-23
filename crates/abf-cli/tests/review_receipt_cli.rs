use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn review_over_l1_capacity_leaves_no_output_or_receipt() {
    assert_review_capacity_refuses(
        "L1",
        &format!("# Harbor\n\nSafe line {}.\n", "\u{200B}".repeat(4097)),
    );
}

#[test]
fn review_over_l2_capacity_leaves_no_output_or_receipt() {
    assert_review_capacity_refuses("L2", &format!("# Harbor\n\n{}\n", "甲！！乙。".repeat(4097)));
}

#[test]
fn review_over_shared_capacity_leaves_no_output_or_receipt() {
    assert_review_capacity_refuses(
        "L1,L2",
        &format!("# Harbor\n\nSafe line \u{200B}.\n\n{}\n", "甲！！乙。".repeat(4096)),
    );
}

fn assert_review_capacity_refuses(levels: &str, source: &str) {
    let root = std::env::temp_dir().join(format!(
        "abf-review-capacity-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let input = root.join("chapter.md");
    let output = root.join("output");
    fs::create_dir(&output).unwrap();
    fs::write(&input, source).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_abf"))
        .current_dir(&root)
        .args(["review", "chapter.md", "--levels", levels, "--out", "output/review.html", "--json"])
        .output()
        .unwrap();
    let input_after = fs::read(&input).unwrap();
    let output_empty = fs::read_dir(&output).unwrap().next().is_none();
    fs::remove_file(&input).unwrap();
    fs::remove_dir(&output).unwrap();
    fs::remove_dir(&root).unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(stderr.contains("review annotation output exceeds capacity"), "{stderr}");
    assert!(result.stdout.is_empty());
    assert!(output_empty);
    assert_eq!(input_after, source.as_bytes());
}

#[test]
fn review_is_no_clobber_and_its_exact_receipt_matches_real_publisher_handoff() {
    let root = std::env::temp_dir().join(format!(
        "abf-review-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("output")).unwrap();
    let draft =
        "# Harbor\n\nA visitor saw <handwritten> text.\n\n甲迫不急待地出发。乙也迫不急待地出发。\n";
    fs::write(root.join("chapter.md"), draft).unwrap();
    fs::write(
        root.join("Bookfile.toml"),
        "[book]\ntitle='Synthetic Handoff'\n",
    )
    .unwrap();
    fs::write(
        root.join("roster.json"),
        r#"{"schema_version":1,"project_id":"review","actors":{"author":"author"}}"#,
    )
    .unwrap();
    let old = root.join("output/already.html");
    fs::write(&old, "Existing unrelated review").unwrap();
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
    let existing = run(&["review", "chapter.md", "--out", "output/already.html"]);
    assert!(
        !existing.status.success(),
        "pre-existing package was replaced"
    );
    assert_eq!(
        fs::read_to_string(&old).unwrap(),
        "Existing unrelated review"
    );
    assert!(
        !run(&["review", "chapter.md", "--out", "chapter.md"])
            .status
            .success()
    );
    assert!(
        !run(&["review", "chapter.md", "--out", "absent/fresh.html"])
            .status
            .success()
    );
    assert!(!root.join("absent").exists());
    assert_eq!(fs::read_to_string(root.join("chapter.md")).unwrap(), draft);
    let receipt: Value = serde_json::from_slice(&ok(run(&[
        "review",
        "chapter.md",
        "--out",
        "output/new-review.html",
        "--json",
    ])))
    .unwrap();
    let package = root.join("output/new-review.html");
    let actual = fs::read(&package).unwrap();
    assert_eq!(receipt["bytes"], actual.len());
    assert_eq!(receipt["publication_approved"], false);
    assert!(
        receipt["source_revision"]
            .as_str()
            .unwrap()
            .starts_with("abf-review-v1:")
    );
    let rendered = std::str::from_utf8(&actual).unwrap();
    assert!(rendered.contains(receipt["source_revision"].as_str().unwrap()));
    assert!(rendered.contains("&lt;handwritten&gt;"));
    assert!(rendered.contains("default-src 'none'"));
    assert!(rendered.contains("id=\"review-summary-1\" href=\"#review-note-1\""));
    assert!(rendered.contains("id=\"review-note-1\" tabindex=\"-1\""));
    assert!(rendered.contains("href=\"#review-summary-1\""));
    assert!(rendered.contains("甲<mark>迫不急待</mark>地出发。乙也<mark>迫不急待</mark>地出发。"));
    assert_eq!(
        receipt["blake3"],
        abf_ir::fingerprint::content_fingerprint(&actual)
    );

    let handoff: Value = serde_json::from_slice(&ok(run(&[
        "publisher",
        ".",
        "--project-id",
        "review",
        "--roster",
        "roster.json",
        "handoff",
        "--edition-id",
        "edition-1",
        "--package",
        "output/new-review.html",
    ])))
    .unwrap();
    assert_eq!(receipt["blake3"], handoff["blake3"]);
    assert_eq!(receipt["bytes"], handoff["bytes"]);
    assert!(!root.join(".abf-publisher-workflow.json").exists());
    let digest = receipt["blake3"].as_str().unwrap();
    let feedback_path = root.join("returned.json");
    let feedback = serde_json::json!([1, digest, [[2, "needs_discussion"], [1, "request_change"]]]);
    let feedback_bytes = serde_json::to_vec(&feedback).unwrap();
    fs::write(&feedback_path, &feedback_bytes).unwrap();
    let check = |extra: &[&str]| {
        let mut args = vec![
            "review",
            "chapter.md",
            "--feedback",
            "returned.json",
            "--package",
            "output/new-review.html",
            "--package-blake3",
            digest,
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    let returned: Value = serde_json::from_slice(&ok(check(&[]))).unwrap();
    assert_eq!(returned["read_only"], true);
    assert_eq!(returned["reviewer_identity_verified"], false);
    assert_eq!(returned["changes_applied"], false);
    assert_eq!(returned["publication_approved"], false);
    assert_eq!(returned["counts"]["request_change"], 1);
    assert_eq!(returned["counts"]["needs_discussion"], 1);
    assert_eq!(returned["decisions"][0]["note"], 2);
    assert_eq!(returned["package_blake3"], digest);
    assert_eq!(returned["source_revision"], receipt["source_revision"]);
    assert_eq!(fs::read(&feedback_path).unwrap(), feedback_bytes);
    // Reversing equivalent effective flags must still fail exact byte binding.
    assert!(!check(&["--levels", "L2,L1"]).status.success());
    fs::write(root.join("chapter.md"), format!("{draft}\n")).unwrap();
    assert!(!check(&[]).status.success());
    fs::write(root.join("chapter.md"), draft).unwrap();
    let mut altered = actual.clone();
    *altered.last_mut().unwrap() ^= 1;
    fs::write(&package, &altered).unwrap();
    assert!(!check(&[]).status.success());
    assert_eq!(fs::read(&package).unwrap(), altered);
    fs::write(&package, &actual).unwrap();
    for invalid in [
        serde_json::json!([1, digest, [[1, "request_change"], [1, "no_objection"]]]),
        serde_json::json!([1, digest, [[9999, "request_change"]]]),
        serde_json::json!([1, digest, [[1, "approved"]]]),
        serde_json::json!([1, "0".repeat(64), [[1, "request_change"]]]),
        serde_json::json!([1, digest, [[1, "request_change", "extra"]]]),
    ] {
        fs::write(&feedback_path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert!(!check(&[]).status.success());
    }
    fs::write(&feedback_path, &feedback_bytes).unwrap();
    assert!(!check(&["--out", "output/unwanted.html"]).status.success());
    assert!(!root.join("output/unwanted.html").exists());
    assert_eq!(fs::read_to_string(root.join("chapter.md")).unwrap(), draft);
    assert!(!root.join(".abf-publisher-workflow.json").exists());

    #[cfg(windows)]
    {
        use std::io::Write;
        let large = root.join("big.md");
        let mut marker = fs::File::create_new(&large).unwrap();
        marker.write_all(b"bounded fixture").unwrap();
        marker.set_len(16 * 1024 * 1024 + 1).unwrap();
        drop(marker);
        assert!(
            !run(&["review", "big.md", "--out", "output/oversized.html"])
                .status
                .success()
        );
    }
    assert_eq!(fs::read_dir(root.join("output")).unwrap().count(), 2);
    assert_eq!(fs::read(&package).unwrap(), actual);
}

#[test]
fn whole_chapter_scope_omits_withheld_text_and_feedback_replays_only_same_scope() {
    const DRAFT: &str = "# First public chapter\n\n他迫不急待地冲了出去。 First public anchor.\n\n# Withheld chapter title\n\nDo not export private-middle-872710.\n\n[^42]: withheld-note-definition-913\n\n# Last public chapter\n\n她迫不急待地走了进来。 Last public anchor.\n";
    let root = std::env::temp_dir().join(format!("abf-review-chapter-scope-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let source = root.join("draft.md");
    fs::write(&source,DRAFT).unwrap();
    let before_time=fs::metadata(&source).unwrap().modified().unwrap();
    let (book,_) = abf_ingest::structure::reconstruct(DRAFT,"draft");
    assert_eq!(book.chapters.len(),3);
    let a=book.chapters[0].id.as_str();
    let b=book.chapters[1].id.as_str();
    let c=book.chapters[2].id.as_str();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&root)
        .args(["review","draft.md"]).args(args).output().unwrap();
    let read = |out: Output| { assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice::<Value>(&out.stdout).unwrap() };
    let returned=read(run(&["--chapter",c,"--chapter",a,"--out","scoped.html","--json"]));
    assert_eq!(returned["chapter_scope"]["chapter_ids"],serde_json::json!([a,c]));
    assert_eq!(returned["chapters"],2);
    assert!(returned["notes"].as_u64().unwrap()>=2);
    assert_eq!(returned["publication_approved"],false);
    let html=fs::read_to_string(root.join("scoped.html")).unwrap();
    assert!(html.find("First public anchor").unwrap() < html.find("Last public anchor").unwrap());
    for withheld in ["Withheld chapter title","private-middle-872710","withheld-note-definition-913"] {
        assert!(!html.contains(withheld));
    }
    for n in [1,2] {
        assert!(html.contains(&format!("href=\"#review-note-{n}\"")));
        assert!(html.contains(&format!("href=\"#review-summary-{n}\"")));
    }
    let same=read(run(&["--chapter",a,"--chapter",c,"--out","same.html","--json"]));
    assert_eq!(returned["blake3"],same["blake3"]);
    assert_eq!(fs::read_to_string(root.join("same.html")).unwrap(),html);
    let digest=returned["blake3"].as_str().unwrap();
    let feedback=serde_json::to_vec(&serde_json::json!([1,digest,[[1,"request_change"],[2,"needs_discussion"]]])).unwrap();
    fs::write(root.join("feedback.json"),&feedback).unwrap();
    let verify=|flags:&[&str]| {
        let mut args=vec!["--feedback","feedback.json","--package","scoped.html","--package-blake3",digest];
        args.extend_from_slice(flags);
        run(&args)
    };
    let accepted=read(verify(&["--chapter",a,"--chapter",c]));
    assert_eq!(accepted["chapter_scope"]["chapter_ids"],serde_json::json!([a,c]));
    assert_eq!(accepted["changes_applied"],false);
    assert_eq!(accepted["read_only"],true);
    assert!(!verify(&[]).status.success());
    assert!(!verify(&["--chapter",a,"--chapter",b]).status.success());

    for (index, id) in ["wrong-exact-id",a].into_iter().enumerate() {
        let fresh=format!("invalid-{index}.html");
        assert!(!run(&["--chapter",a,"--chapter",id,"--out",&fresh]).status.success());
        assert!(!root.join(fresh).exists());
    }
    assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(),before_time);
    let linked=DRAFT.replace("First public anchor.","First public anchor[^42].");
    fs::write(&source,&linked).unwrap();
    let blocked=run(&["--chapter",a,"--chapter",c,"--out","linked.html"]);
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("same-chapter numeric footnotes"));
    assert!(!root.join("linked.html").exists());
    assert!(!verify(&["--chapter",a,"--chapter",c]).status.success());
    fs::write(&source,DRAFT.replace("private-middle-872710","another-withheld-revision")).unwrap();
    assert!(!verify(&["--chapter",a,"--chapter",c]).status.success(), "raw original revision must remain bound");
    fs::write(&source,DRAFT).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(),DRAFT);
    assert_eq!(fs::read(root.join("feedback.json")).unwrap(),feedback);
    assert_eq!(fs::read_to_string(root.join("scoped.html")).unwrap(),html);
}
