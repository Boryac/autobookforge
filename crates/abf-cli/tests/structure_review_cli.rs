use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        for leaf in ["draft.md", "invalid.md", "other.epub", "review.json", "changed.json", "blocked.json", "raw.txt", "invalid.txt", "joined.json", "plain.json", "eof.json"] {
            let _ = fs::remove_file(self.0.join(leaf));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn exact_crlf_utf8_source_structure_packet_is_redacted_and_create_only() {
    let root = std::env::temp_dir().join(format!("abf-structure-review-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Scratch(root);
    let p = &fixture.0;
    let first = "\u{8d77}\u{59cb}";
    let secret = "SECRET_AUTHOR_SAMPLE";
    let source = format!("# {first}-{secret}\r\n\r\n{}\r\n\r\n# \u{7b2c}\u{4e8c}\r\n\r\n\u{77ed}\r\n\r\n# \u{7b2c}\u{4e09}\r\n\r\n{}\r\n\r\n# \u{7b2c}\u{56db}\r\n\r\n{}\r\n",
        "\u{8239}".repeat(6800), "\u{6d6a}".repeat(450), "\u{6d77}".repeat(450));
    fs::write(p.join("draft.md"), &source).unwrap();
    let run = |input: &str, out: &str| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(p)
        .args(["structure-review",input,"--out",out]).output().unwrap();
    let result = run("draft.md", "review.json");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let raw = fs::read_to_string(p.join("review.json")).unwrap();
    let packet: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(packet["source_blake3"], abf_ir::content_fingerprint(source.as_bytes()));
    assert_eq!(packet["chapters"], 4);
    assert_eq!(packet["applied"], false);
    assert!(packet.get("source_proofread").is_none());
    assert!(!raw.contains(secret) && !raw.contains("draft.md") && !raw.contains(first) && !raw.contains("\u{8239}"));
    let findings = packet["findings"].as_array().unwrap();
    assert!(findings.iter().any(|f| f["kind"] == "chapter_long"));
    assert!(findings.iter().any(|f| f["kind"] == "chapter_short"));
    assert!(findings.iter().any(|f| f["kind"] == "volume_break"));
    for f in findings {
        let loc = &f["location"];
        let a = loc["byte_start"].as_u64().unwrap() as usize;
        let b = loc["byte_end_exclusive"].as_u64().unwrap() as usize;
        let slice = source.get(a..b).unwrap();
        assert!(slice.starts_with("# ") && a < b);
        assert_eq!(loc["line_start"].as_u64().unwrap() as usize, source.as_bytes()[..a].iter().filter(|&&c| c == b'\n').count() + 1);
        assert_eq!(loc["column_start"], 1);
    }
    assert!(!run("draft.md","review.json").status.success());
    assert_eq!(fs::read_to_string(p.join("review.json")).unwrap(), raw);
    fs::write(p.join("invalid.md"), [0xFF, 0xFE]).unwrap();
    fs::write(p.join("other.epub"), &source).unwrap();
    assert!(!run("invalid.md","blocked.json").status.success());
    assert!(!run("other.epub","blocked.json").status.success());
    assert!(!p.join("blocked.json").exists());
    assert_eq!(fs::read(p.join("draft.md")).unwrap(), source.as_bytes());
    let changed = source.replace(secret, "LOCAL_NEW_VERSION");
    fs::write(p.join("draft.md"), &changed).unwrap();
    assert!(run("draft.md","changed.json").status.success());
    let changed_packet: Value = serde_json::from_slice(&fs::read(p.join("changed.json")).unwrap()).unwrap();
    assert_ne!(packet["source_blake3"], changed_packet["source_blake3"]);
    assert_eq!(fs::read_to_string(p.join("draft.md")).unwrap(), changed);
}

#[test]
fn source_proofread_projects_plain_txt_only_and_discloses_unmappable_wrapping() {
    let root = std::env::temp_dir().join(format!("abf-source-proofread-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Scratch(root);
    let p = &fixture.0;
    let mixed = "\u{4e2d}\u{6587}\u{2026}\u{2026}...\u{6b63}\u{6587}";
    // Two ASCII spaces, one non-BMP emoji, then two Han scalars before the run.
    let raw = "# Private title\r\n\r\n  \u{1f642}\u{4e2d}\u{6587}\u{2026}\u{2026}...\r\n".to_owned();
    fs::write(p.join("raw.txt"), &raw).unwrap();
    let run = |name: &str, out: &str| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(p)
        .args(["structure-review",name,"--out",out,"--source-proofread"]).output().unwrap();
    let result = run("raw.txt","review.json");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let emitted = fs::read_to_string(p.join("review.json")).unwrap();
    let report: Value = serde_json::from_str(&emitted).unwrap();
    let proof = &report["source_proofread"];
    assert_eq!(proof["source_blake3"], abf_ir::content_fingerprint(raw.as_bytes()));
    assert_eq!(proof["source_blake3"], report["source_blake3"]);
    assert_eq!(proof["source_bytes"], raw.len());
    let hits = proof["findings"].as_array().unwrap();
    let hit = hits.iter().find(|f| f["rule"] == "mixed_ellipsis_candidate").unwrap();
    let start = hit["source_span"]["start"].as_u64().unwrap() as usize;
    let end = hit["source_span"]["end"].as_u64().unwrap() as usize;
    assert_eq!(raw.get(start..end).unwrap(), "\u{2026}\u{2026}...");
    assert_eq!(start, raw.find('\u{2026}').unwrap());
    assert_eq!(end, raw.len() - 2); // immediately before the CRLF
    let point = &hit["source_location"];
    assert_eq!(point["byte_start"], start);
    assert_eq!(point["byte_end_exclusive"], end);
    assert_eq!(point["line_start"], 3);
    assert_eq!(point["line_end_exclusive"], 3);
    assert_eq!(point["column_start"], 6);
    assert_eq!(point["column_end_exclusive"], 11);
    assert!(proof["coordinate_units"]["columns"].as_str().unwrap().contains("Unicode scalars"));
    assert!(!emitted.contains("Private title") && !emitted.contains(mixed) && !emitted.contains("raw.txt"));
    assert_eq!(report["applied"], false);
    assert!(!run("raw.txt","review.json").status.success());
    assert_eq!(fs::read_to_string(p.join("review.json")).unwrap(), emitted);
    assert_eq!(fs::read_to_string(p.join("raw.txt")).unwrap(), raw);

    let eof = raw.trim_end_matches(['\r', '\n']);
    fs::write(p.join("raw.txt"), eof).unwrap();
    assert!(run("raw.txt","eof.json").status.success());
    let eof_report: Value = serde_json::from_slice(&fs::read(p.join("eof.json")).unwrap()).unwrap();
    let eof_hit = eof_report["source_proofread"]["findings"].as_array().unwrap().iter()
        .find(|f| f["rule"] == "mixed_ellipsis_candidate").unwrap();
    assert_eq!(eof_hit["source_location"], *point);
    assert_eq!(eof_hit["source_span"]["end"], eof.len());

    let joined = format!("# Heading\r\n\r\n{mixed}\r\n\u{7ee7}\u{7eed}\u{53d9}\u{8ff0}\u{3002}\r\n");
    fs::write(p.join("raw.txt"), &joined).unwrap();
    let result = run("raw.txt","joined.json");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let joined_report: Value = serde_json::from_slice(&fs::read(p.join("joined.json")).unwrap()).unwrap();
    let proof = &joined_report["source_proofread"];
    assert!(proof["findings"].as_array().unwrap().is_empty());
    assert!(proof["unmappable"]["source_text_differs"].as_u64().unwrap() > 0);
    assert_eq!(fs::read_to_string(p.join("raw.txt")).unwrap(), joined);

    fs::write(p.join("raw.txt"), "An ordinary plain paragraph.\r\n").unwrap();
    assert!(run("raw.txt","plain.json").status.success());
    let plain: Value = serde_json::from_slice(&fs::read(p.join("plain.json")).unwrap()).unwrap();
    assert_eq!(plain["source_proofread"]["review_findings_total"], 0);

    fs::write(p.join("other.epub"), &raw).unwrap();
    assert!(!run("other.epub","blocked.json").status.success());
    for example in [
        vec![0xff, 0xfe, 0x48, 0x00], vec![0xef, 0xbb, 0xbf, b'x'],
        format!("~~~\r\n{mixed}\r\n~~~\r\n").into_bytes(),
        format!("    {mixed}\r\n").into_bytes(),
        format!("<pre>\r\n{mixed}\r\n</pre>\r\n").into_bytes(),
    ] {
        fs::write(p.join("invalid.txt"), &example).unwrap();
        assert!(!run("invalid.txt","blocked.json").status.success());
        assert!(!p.join("blocked.json").exists());
        assert_eq!(fs::read(p.join("invalid.txt")).unwrap(), example);
    }
}


#[test]
fn source_proofread_atx_only_passes_verified_prose_and_refuses_ambiguous_markup() {
    let root = std::env::temp_dir().join(format!("abf-atx-proofread-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Scratch(root);
    let p = &fixture.0;
    let mixed = "\u{4e2d}\u{6587}\u{2026}\u{2026}...\u{6b63}\u{6587}";
    let source = format!("# PrivateTitle\r\n\r\n{mixed}\u{3002}\r\n\r\n## {mixed} heading only\r\n\r\n\u{1f642}{mixed}\u{3002}\r\n\r\n{mixed}\r\n\u{7ee7}\u{7eed}\u{53d9}\u{8ff0}\u{3002}\r\n");
    let name = p.join("draft.md");
    fs::write(&name, &source).unwrap();
    let run = |out: &str, opt_in: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
        cmd.current_dir(p).args(["structure-review", "draft.md", "--out", out]);
        if opt_in { cmd.arg("--source-proofread"); }
        cmd.output().unwrap()
    };
    let got = run("review.json", true);
    assert!(got.status.success(), "{}", String::from_utf8_lossy(&got.stderr));
    let saved = fs::read_to_string(p.join("review.json")).unwrap();
    let report: Value = serde_json::from_str(&saved).unwrap();
    let proof = &report["source_proofread"];
    assert_eq!(report["chapters"], 1);
    assert_eq!(proof["source_syntax"], "markdown_atx_prose_subset");
    assert_eq!(proof["source_blake3"], abf_ir::content_fingerprint(source.as_bytes()));
    assert!(proof["unmappable"]["source_text_differs"].as_u64().unwrap() > 0);
    let hits = proof["findings"].as_array().unwrap().iter()
        .filter(|row| row["rule"] == "mixed_ellipsis_candidate").collect::<Vec<_>>();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["source_location"]["line_start"], 3);
    assert_eq!(hits[0]["source_location"]["column_start"], 3);
    assert_eq!(hits[1]["source_location"]["line_start"], 7);
    assert_eq!(hits[1]["source_location"]["column_start"], 4);
    for row in hits {
        assert_eq!(row["chapter_index"], 0);
        let start = row["source_span"]["start"].as_u64().unwrap() as usize;
        let end = row["source_span"]["end"].as_u64().unwrap() as usize;
        assert_eq!(&source[start..end], "\u{2026}\u{2026}...");
    }
    assert_eq!(fs::read_to_string(&name).unwrap(), source);
    assert!(!saved.contains("PrivateTitle") && !saved.contains(mixed) && !saved.contains("draft.md"));
    assert!(!run("review.json", true).status.success());
    assert_eq!(fs::read_to_string(p.join("review.json")).unwrap(), saved);

    // Existing legacy report is still available without the opt-in.
    assert!(run("plain.json", false).status.success());
    let legacy: Value = serde_json::from_slice(&fs::read(p.join("plain.json")).unwrap()).unwrap();
    assert!(legacy.get("source_proofread").is_none());

    for bad in [
        format!("{mixed}\r\n"),
        format!("## Orphan\r\n# Book\r\n{mixed}\r\n"),
        format!("---\r\n# Book\r\n{mixed}\r\n"),
        format!("# Book\r\n> {mixed}\r\n"),
        format!("# Book\r\n2) {mixed}\r\n"),
        format!("# Book\r\n\t{mixed}\r\n"),
        format!("# Book\r\n{mixed}\r\n===\r\n"),
        format!("# Book\r\n{mixed}  \r\nSoft continuation\r\n"),
        format!("# Book\r\n~~~\r\n{mixed}\r\n~~~\r\n"),
        format!("# Book\r\n<pre>\r\n{mixed}\r\n</pre>\r\n"),
        format!("# Book\r\n{mixed} &#x41;\r\n"),
        format!("# Book\r\n{mixed} [a link](local)\r\n"),
    ] {
        fs::write(&name, &bad).unwrap();
        let result = run("blocked.json", true);
        assert!(!result.status.success());
        assert!(!p.join("blocked.json").exists());
        assert_eq!(fs::read_to_string(&name).unwrap(), bad);
    }
}
