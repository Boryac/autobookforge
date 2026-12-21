#![cfg(windows)]
use serde_json::Value;
use std::{fs, path::PathBuf, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};

struct Fixture { parent: PathBuf, root: PathBuf }
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = parent.join(format!("abf-sealed-handoff-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { parent, root }
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&self.root).args(args).output().unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.root.parent() == Some(self.parent.as_path())
            && self.root.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("abf-sealed-handoff-"))
            && self.root.canonicalize().as_ref().ok() == Some(&self.root)
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn ok(out: Output) -> Value {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn local_sealed_handoff_reads_one_exact_attempt_and_requires_observed_metadata_match() {
    let f = Fixture::new();
    fs::create_dir(f.root.join("project")).unwrap();
    fs::write(f.root.join("project/Bookfile.toml"), "\
[book]\ntitle='Sealed original'\nauthor='Explicit author'\nlanguage='en-GB'\n[[chapters]]\nsource='draft.md'\n").unwrap();
    let draft = f.root.join("project/draft.md");
    fs::write(&draft, "# Volume\n\nAn original review from the approved manuscript attempt.").unwrap();
    let batch = ok(f.run(&["batch","project","--content-gate","--json"]));
    let job = &batch["jobs"][0];
    let receipt = &job["attempt_receipt"];
    let run = receipt["receipt"]["run_id"].as_str().unwrap();
    let seal = receipt["receipt_blake3"].as_str().unwrap();
    let original = PathBuf::from(job["artifacts"][0].as_str().unwrap());
    let original_bytes = fs::read(&original).unwrap();
    let original_mtime = fs::metadata(&original).unwrap().modified().unwrap();
    let receipt_on_disk = original.parent().unwrap().join("batch-receipt.json");
    let original_receipt = fs::read(&receipt_on_disk).unwrap();

    let newer = "# Volume\n\nThis edit happened after the selected attempt was sealed.";
    fs::write(&draft, newer).unwrap();
    fs::write(f.root.join("meta.json"),r#"{"title":"Sealed original","author":"Explicit author","language":"EN-gb"}"#).unwrap();
    fs::write(f.root.join("wrong-title.json"),r#"{"title":"Wrong title","author":"Explicit author","language":"en-GB"}"#).unwrap();
    fs::write(f.root.join("wrong-language.json"),r#"{"title":"Sealed original","author":"Explicit author","language":"fr"}"#).unwrap();

    let pack = |digest: &str, meta: &str, out: &str| f.run(&[
        "channel-pack","--channel","apple-books","--sealed-project","project","--sealed-run",run,
        "--sealed-receipt-blake3",digest,"--metadata",meta,"--out",out,"--json"
    ]);
    for (metadata, out) in [("wrong-title.json","bad-title"),("wrong-language.json","bad-language")] {
        let rejected = pack(seal, metadata, out);
        assert!(!rejected.status.success() && !f.root.join(out).exists());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("does not match the sealed EPUB"));
    }
    assert!(!pack(&"0".repeat(64), "meta.json", "wrong-seal").status.success());
    assert!(!f.root.join("wrong-seal").exists());
    assert!(!pack(seal, "meta.json", "project/inside").status.success());
    assert!(!f.root.join("project/inside").exists());
    fs::create_dir(f.root.join("existing")).unwrap();
    fs::write(f.root.join("existing/keep"), b"unchanged").unwrap();
    assert!(!pack(seal, "meta.json", "existing").status.success());
    assert_eq!(fs::read(f.root.join("existing/keep")).unwrap(), b"unchanged");
    assert!(!f.root.join("existing/publication.epub").exists());

    let result=ok(pack(seal, "meta.json", "local-handoff"));
    assert_eq!(result["mode"], "manual-handoff");
    assert_eq!(result["publication_approved"], false);
    assert_eq!(result["metadata_comparison"]["title"], "exact_match");
    assert_eq!(result["metadata_comparison"]["language"], "normalized_match");
    assert_eq!(result["source_attempt"]["receipt_blake3"], seal);
    assert_eq!(fs::read(f.root.join("local-handoff/publication.epub")).unwrap(), original_bytes);
    assert_eq!(fs::read(&receipt_on_disk).unwrap(), original_receipt);
    assert_eq!(fs::metadata(&original).unwrap().modified().unwrap(), original_mtime);
    assert_eq!(fs::read_to_string(&draft).unwrap(), newer);
    let checked = ok(f.run(&[
       "channel-pack","--channel","apple-books","--verify-dir","local-handoff",
       "--manifest-blake3",result["manifest_blake3"].as_str().unwrap()
    ]));
    assert_eq!(checked["publication_approved"], false);
    assert!(checked.get("sealed_source_verified").is_none());

    let verify_source = |manifest: &str, attempt: &str, source_receipt: &str| f.run(&[
        "channel-pack","--channel","apple-books","--verify-dir","local-handoff",
        "--manifest-blake3",manifest,"--verify-sealed-project","project",
        "--verify-sealed-run",attempt,"--verify-sealed-receipt-blake3",source_receipt,
    ]);
    let manifest = result["manifest_blake3"].as_str().unwrap();
    let package_manifest = f.root.join("local-handoff/manifest.json");
    let original_manifest = fs::read(&package_manifest).unwrap();
    let metadata_time = fs::metadata(&package_manifest).unwrap().modified().unwrap();
    let linked = ok(verify_source(manifest, run, seal));
    assert_eq!(linked["sealed_source_verified"], true);
    assert_eq!(linked["source_attempt"]["run_id"], run);
    assert_eq!(linked["source_attempt"]["receipt_blake3"], seal);
    assert_eq!(linked["source_attempt"]["artifact"]["blake3"], checked["artifacts"][0]["blake3"]);
    assert_eq!(linked["sealed_metadata_comparison"]["title"], "exact_match");
    assert_eq!(linked["sealed_metadata_comparison"]["language"], "normalized_match");
    assert_eq!(linked["metadata_relation_verified"], false);
    assert_eq!(linked["platform_acceptance_checked"], false);
    assert_eq!(linked["publication_approved"], false);
    assert_eq!(fs::read(&package_manifest).unwrap(), original_manifest);
    assert_eq!(fs::metadata(&package_manifest).unwrap().modified().unwrap(), metadata_time);
    assert_eq!(fs::metadata(&original).unwrap().modified().unwrap(), original_mtime);
    assert!(!verify_source(manifest, run, &"0".repeat(64)).status.success());

    // A new legitimate seal of the now-different draft cannot attest the old package.
    let second = ok(f.run(&["batch","project","--content-gate","--json"]));
    let second_attempt = &second["jobs"][0]["attempt_receipt"];
    let different_seal = verify_source(manifest,
        second_attempt["receipt"]["run_id"].as_str().unwrap(),
        second_attempt["receipt_blake3"].as_str().unwrap());
    assert!(!different_seal.status.success());
    assert!(String::from_utf8_lossy(&different_seal.stderr).contains("does not match the retained source attempt"));

    // Even with a newly supplied manifest digest, mismatched book metadata
    // cannot pass the exact source mode. Legacy byte verification remains advisory.
    let mut forged: Value = serde_json::from_slice(&original_manifest).unwrap();
    forged["metadata"]["title"] = serde_json::json!("Unrelated claimed title");
    let forged_manifest = serde_json::to_vec(&forged).unwrap();
    fs::write(&package_manifest,&forged_manifest).unwrap();
    let forged_digest = abf_ir::content_fingerprint(&forged_manifest);
    let advisory = ok(f.run(&["channel-pack","--channel","apple-books","--verify-dir","local-handoff",
        "--manifest-blake3",&forged_digest]));
    assert_eq!(advisory["artifacts"][0]["metadata_comparison"]["title"], "different");
    assert!(!verify_source(&forged_digest,run,seal).status.success());
    assert_eq!(fs::read(&package_manifest).unwrap(),forged_manifest);
    fs::write(&package_manifest,&original_manifest).unwrap();

    let mut different = original_bytes;
    let end = different.len()-1;
    different[end] ^= 1;
    fs::write(&original, different).unwrap();
    assert!(!pack(seal, "meta.json", "tampered-source").status.success());
    assert!(!verify_source(manifest,run,seal).status.success());
    assert!(!f.root.join("tampered-source").exists());
    assert_eq!(fs::read(&receipt_on_disk).unwrap(), original_receipt);
}
