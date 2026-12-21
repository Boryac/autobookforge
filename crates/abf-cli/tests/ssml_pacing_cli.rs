use std::{fs, path::{Path, PathBuf}, process::{Command, Output}};

fn invoke(src: &Path, out: &Path, plan: Option<&Path>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
    cmd.arg("ssml").arg(src).arg("--out").arg(out);
    if let Some(plan) = plan { cmd.arg("--pacing-plan").arg(plan); }
    cmd.output().unwrap()
}

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for folder in ["default", "paced", "rejected"] {
            let out = self.0.join(folder);
            for leaf in ["chapter-0001.ssml", "chapter-0002.ssml", "manifest.json"] {
                let _ = fs::remove_file(out.join(leaf));
            }
            let _ = fs::remove_dir(out);
        }
        for leaf in ["text.md", "pacing.json"] { let _ = fs::remove_file(self.0.join(leaf)); }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn pacing_plan_reuses_chapter_manifest_and_preserves_source_and_defaults() {
    const SOURCE: &str = "# First\n\nA & <scene>.\n\n# Second\n\nAfter the pause.\n";
    let root = std::env::temp_dir().join(format!("abf-ssml-pacing-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    let source = fixture.0.join("text.md");
    let plan = fixture.0.join("pacing.json");
    let default = fixture.0.join("default");
    let paced = fixture.0.join("paced");
    let rejected = fixture.0.join("rejected");
    fs::write(&source, SOURCE).unwrap();
    let (book, _) = abf_ingest::structure::reconstruct(SOURCE, "text");
    assert_eq!(book.chapters.len(), 2);
    let block_index = book.chapters[0].blocks.iter().position(|b| b.text == "A & <scene>.").unwrap();
    let mut manifest = serde_json::json!({
        "schema_version":1, "manuscript_blake3":abf_ir::content_fingerprint(SOURCE.as_bytes()),
        "hints":[{"chapter_id":book.chapters[0].id, "block":block_index, "expected":"A & <scene>.",
            "rate_percent":85, "pause_after_ms":350}]
    });
    fs::write(&plan, serde_json::to_vec(&manifest).unwrap()).unwrap();

    let baseline = invoke(&source, &default, None);
    assert!(baseline.status.success(), "{}", String::from_utf8_lossy(&baseline.stderr));
    let result = invoke(&source, &paced, Some(&plan));
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let script = fs::read_to_string(paced.join("chapter-0001.ssml")).unwrap();
    assert!(script.contains("<prosody rate=\"85%\">A &amp; &lt;scene&gt;.</prosody><break time=\"350ms\"/>"));
    assert_eq!(fs::read(default.join("chapter-0002.ssml")).unwrap(), fs::read(paced.join("chapter-0002.ssml")).unwrap());
    assert_eq!(fs::read(default.join("manifest.json")).unwrap(), fs::read(paced.join("manifest.json")).unwrap());
    assert!(!fs::read_to_string(default.join("chapter-0001.ssml")).unwrap().contains("<prosody"));
    assert!(!invoke(&source, &paced, Some(&plan)).status.success());
    assert_eq!(fs::read_to_string(paced.join("chapter-0001.ssml")).unwrap(), script);
    assert_eq!(fs::read(&source).unwrap(), SOURCE.as_bytes());

    manifest["voices"] = serde_json::json!([]);
    fs::write(&plan, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(!invoke(&source, &rejected, Some(&plan)).status.success());
    assert!(!rejected.exists());
    manifest.as_object_mut().unwrap().remove("voices");
    manifest["hints"][0]["expected"] = serde_json::json!("different block");
    fs::write(&plan, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(!invoke(&source, &rejected, Some(&plan)).status.success());
    assert!(!rejected.exists());
    manifest["manuscript_blake3"] = serde_json::json!("0".repeat(64));
    fs::write(&plan, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let stale = invoke(&source, &rejected, Some(&plan));
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("stale"));
    assert!(!rejected.exists());
    let duplicate = format!("{{\"schema_version\":1,{}", &serde_json::to_string(&manifest).unwrap()[1..]);
    fs::write(&plan, duplicate).unwrap();
    let duplicate = invoke(&source, &rejected, Some(&plan));
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("invalid SSML pacing JSON"));
    assert!(!rejected.exists());
}
