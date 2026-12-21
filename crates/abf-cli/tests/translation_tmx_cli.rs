use abf_project::translation::{TranslationMemory, TRANSLATION_MEMORY_FILE};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for file in ["Bookfile.toml", TRANSLATION_MEMORY_FILE, "selection.json", "reviewed.tmx", "rejected.tmx", "returned.tmx", "handoff.json", "handoff-selection.json", "return.json", "preview.json", "blocked.json"] {
            let _ = fs::remove_file(self.0.join(file));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn real_tmx_preserves_exact_bilingual_bytes_and_blocks_stale_or_draft_batches() {
    let root = std::env::temp_dir().join(format!("abf-tmx-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    let root = &fixture.0;
    const SRC: &str = "A <scene> & another.\r\nSecond line.";
    const TRG: &str = "Fil & <balise>.";
    fs::write(root.join("Bookfile.toml"), "[book]\ntitle='Synthetic TMX'\n").unwrap();
    let mut m = TranslationMemory::default();
    m.set_source("ch1:p1", "en-GB", 4, SRC).unwrap();
    m.set_draft("ch1:p1", "fr-FR", 4, TRG).unwrap();
    m.review("ch1:p1", "fr-FR", 4, TRG).unwrap();
    m.set_source("ch1:p2", "en-GB", 1, "Unreviewed").unwrap();
    m.set_draft("ch1:p2", "fr-FR", 1, "Draft").unwrap();
    m.save(root).unwrap();
    let before = fs::read(root.join(TRANSLATION_MEMORY_FILE)).unwrap();
    let mut selection = json!({"schema_version":1,"source_language":"en-GB","target_language":"fr-FR",
        "units":[{"paragraph_id":"ch1:p1","source_revision":4,"source_text":SRC}]});
    let file = root.join("selection.json");
    fs::write(&file, serde_json::to_vec(&selection).unwrap()).unwrap();
    let run = |file: &str| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root)
        .args(["translation",".","export-tmx","selection.json","--out",file]).output().unwrap();
    let output = run("reviewed.tmx");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["format"], "tmx-1.4-plaintext");
    assert_eq!(receipt["units"], 1);
    assert_eq!(receipt["publication_approved"], false);
    let xml = fs::read_to_string(root.join("reviewed.tmx")).unwrap();
    assert!(xml.contains("<tmx version=\"1.4\">"));
    assert!(xml.contains("srclang=\"en-gb\""));
    assert!(xml.contains("<seg>A &lt;scene&gt; &amp; another.&#13;\nSecond line.</seg>"));
    assert!(xml.contains("<tuv xml:lang=\"fr-fr\"><seg>Fil &amp; &lt;balise&gt;.</seg>"));
    assert!(xml.contains(&abf_ir::content_fingerprint(SRC.as_bytes())));
    assert!(!xml.contains("<!DOCTYPE") && !xml.contains("Unreviewed"));
    let inspect = |p: &str| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root)
        .args(["translation",".","inspect-tmx",p]).output().unwrap();
    let status = |p: &str| {
        let output = inspect(p);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["applied"], false);
        assert_eq!(result["publication_approved"], false);
        assert!(!String::from_utf8_lossy(&output.stdout).contains("another."));
        result["units"][0]["status"].as_str().unwrap().to_owned()
    };
    assert_eq!(status("reviewed.tmx"), "exact_local_reviewed_match");
    let returned = root.join("returned.tmx");
    for (candidate, expected) in [
        (xml.replace("Fil &amp; &lt;balise&gt;.", "Different"), "differs_from_local_reviewed"),
        (xml.replace(">4</prop>", ">3</prop>"), "stale_or_different_source"),
        (xml.replace("fr-fr", "de-de"), "requires_local_review"),
        (xml.replace("ch1:p1", "ch1:p999"), "unknown_unit"),
        (xml.replace("another.", "changed."), "source_digest_mismatch"),
    ] {
        fs::write(&returned, &candidate).unwrap();
        assert_eq!(status("returned.tmx"), expected);
        assert_eq!(fs::read_to_string(&returned).unwrap(), candidate);
    }
    for candidate in [
        xml.replace("<tmx ", "<!DOCTYPE tmx SYSTEM 'http://example.invalid/dtd'><tmx "),
        xml.replace("<seg>Fil", "<seg><b/>Fil"),
        xml.replace("<seg>Fil", "<seg>&external;Fil"),
        xml.replace("<tmx ", "<tmx xmlns='urn:other' "),
        xml.replace("fr-fr", "broken/locale"),
    ] {
        fs::write(&returned, candidate).unwrap();
        assert!(!inspect("returned.tmx").status.success());
    }

    let translation = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root)
        .args(["translation", "."]).args(args).output().unwrap();
    fs::write(root.join("handoff-selection.json"), serde_json::to_vec(&json!([
        {"key":{"id":"ch1:p1","target":"fr-FR"},"source_text":SRC}
    ])).unwrap()).unwrap();
    let handoff = translation(&["handoff","handoff-selection.json","--handoff-id","local-p53","--out","handoff.json"]);
    assert!(handoff.status.success(), "{}", String::from_utf8_lossy(&handoff.stderr));
    let original = fs::read(root.join("handoff.json")).unwrap();
    let edit = xml.replace("Fil &amp; &lt;balise&gt;.", "Reviewed in another local tool.");
    fs::write(&returned, &edit).unwrap();
    let prepare = |out: &str| translation(&["prepare-tmx-return","returned.tmx","--handoff","handoff.json","--out",out]);
    let result = prepare("return.json");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let receipt: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(receipt, json!({"schema_version":1,"prepared_units":1,"applied":false,"publication_approved":false}));
    let exchange = fs::read(root.join("return.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&exchange).unwrap()["edits"][0]["text"], "Reviewed in another local tool.");
    let preview = translation(&["preview-return","--handoff","handoff.json","--returned","return.json","--out","preview.json"]);
    assert!(preview.status.success(), "{}", String::from_utf8_lossy(&preview.stderr));
    let reconciliation: Value = serde_json::from_slice(&fs::read(root.join("preview.json")).unwrap()).unwrap();
    assert_eq!(reconciliation["reconciliation"]["entries"][0]["before"], TRG);
    assert_eq!(reconciliation["reconciliation"]["entries"][0]["after"], "Reviewed in another local tool.");
    assert_eq!(reconciliation["reconciliation"]["entries"][0]["writes_draft"], true);
    assert!(!prepare("return.json").status.success());
    assert!(!prepare("handoff.json").status.success());
    assert_eq!(fs::read(root.join("handoff.json")).unwrap(), original);
    assert_eq!(fs::read(root.join("return.json")).unwrap(), exchange);
    assert_eq!(fs::read_to_string(&returned).unwrap(), edit);
    for candidate in [
        edit.replace(">4</prop>", ">3</prop>"),
        edit.replace("ch1:p1", "unselected"),
        edit.replace("another.", "changed."),
        edit.replace("fr-fr", "de-de"),
    ] {
        fs::write(&returned, candidate).unwrap();
        assert!(!prepare("blocked.json").status.success());
        assert!(!root.join("blocked.json").exists());
    }
    fs::write(&returned, &edit).unwrap();
    m.set_draft("ch1:p1","fr-FR",4,"Live target changed after handoff").unwrap();
    m.save(root).unwrap();
    let changed_memory = fs::read(root.join(TRANSLATION_MEMORY_FILE)).unwrap();
    assert!(!prepare("blocked.json").status.success());
    assert!(!root.join("blocked.json").exists());
    assert_eq!(fs::read(root.join(TRANSLATION_MEMORY_FILE)).unwrap(), changed_memory);
    fs::write(root.join(TRANSLATION_MEMORY_FILE), &before).unwrap();
    assert!(!run("reviewed.tmx").status.success());
    assert_eq!(fs::read_to_string(root.join("reviewed.tmx")).unwrap(), xml);
    selection["units"].as_array_mut().unwrap().push(json!({"paragraph_id":"ch1:p2","source_revision":1,"source_text":"Unreviewed"}));
    fs::write(&file, serde_json::to_vec(&selection).unwrap()).unwrap();
    assert!(!run("rejected.tmx").status.success());
    assert!(!root.join("rejected.tmx").exists());
    selection["units"].as_array_mut().unwrap().pop();
    selection["units"][0]["source_text"] = json!("Different exact bytes");
    fs::write(&file, serde_json::to_vec(&selection).unwrap()).unwrap();
    assert!(!run("rejected.tmx").status.success());
    assert!(!root.join("rejected.tmx").exists());
    assert_eq!(fs::read(root.join(TRANSLATION_MEMORY_FILE)).unwrap(), before);
}
