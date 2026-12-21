use std::{fs, path::PathBuf, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};
use abf_project::translation::{TranslationMemory, TRANSLATION_MEMORY_FILE};
use serde_json::{json, Value};

struct Demo(PathBuf);
impl Drop for Demo {
    fn drop(&mut self) {
        for name in ["current", "ref-a", "ref-b"] {
            let folder = self.0.join(name);
            for file in ["Bookfile.toml", TRANSLATION_MEMORY_FILE, "suggestions.json", "conflicts.json",
                "bad.json", "unused.json"] {
                let _ = fs::remove_file(folder.join(file));
            }
            let _ = fs::remove_dir(folder);
        }
        for file in ["query.json", "malformed.json"] { let _ = fs::remove_file(self.0.join(file)); }
        let _ = fs::remove_dir(&self.0);
    }
}
const SOURCE: &str = "Synthetic source only.";

#[test]
fn explicit_local_references_yield_review_only_then_conflict_and_leave_memory_intact() {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("abf-tm-reuse-{}-{stamp}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let demo = Demo(path);
    let paths = ["current", "ref-a", "ref-b"].map(|leaf| demo.0.join(leaf));
    for p in &paths { fs::create_dir(p).unwrap(); }
    fs::write(paths[0].join("Bookfile.toml"), "[book]\ntitle='Synthetic current'\n").unwrap();
    let mut current = TranslationMemory::default();
    current.set_source("current:1", "en-GB", 3, SOURCE).unwrap();
    current.save(&paths[0]).unwrap();
    for (i, text) in [(1, "Traduction locale."), (2, "Autre traduction.")] {
        let mut previous = TranslationMemory::default();
        previous.set_source("different-id", "en-GB", 1, SOURCE).unwrap();
        previous.set_draft("different-id", "fr-FR", 1, text).unwrap();
        previous.review("different-id", "fr-FR", 1, text).unwrap();
        previous.save(&paths[i]).unwrap();
    }
    let before = paths.each_ref().map(|p| fs::read(p.join(TRANSLATION_MEMORY_FILE)).unwrap());
    let query = json!({"schema_version":1,"queries":[
        {"paragraph_id":"current:1","source_revision":3,"source_blake3":abf_ir::content_fingerprint(SOURCE.as_bytes()),
            "source_language":"en-GB","target_language":"fr-FR"},
        {"paragraph_id":"current:1","source_revision":3,"source_blake3":abf_ir::content_fingerprint(SOURCE.as_bytes()),
            "source_language":"en-GB","target_language":"fr-CA"},
        {"paragraph_id":"current:1","source_revision":2,"source_blake3":abf_ir::content_fingerprint(SOURCE.as_bytes()),
            "source_language":"en-GB","target_language":"de"}
    ]});
    fs::write(demo.0.join("query.json"), serde_json::to_vec(&query).unwrap()).unwrap();
    let run = |query: &str, refs: &[&str], out: &str| -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
        cmd.current_dir(&demo.0).args(["translation", "current", "suggest", query, "--out", out]);
        for r in refs { cmd.args(["--reference", r]); }
        cmd.output().unwrap()
    };
    let a = "ref-a/.abf-translation-memory.json";
    let b = "ref-b/.abf-translation-memory.json";
    let output = run("query.json", &[a], "suggestions.json");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let saved = fs::read(paths[0].join("suggestions.json")).unwrap();
    let result: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(result["status"], "review_only");
    assert_eq!(result["publication_approved"], false);
    assert_eq!(result["applied"], false);
    assert_eq!(result["rows"][0]["result"]["proposed_text"], "Traduction locale.");
    assert_eq!(result["rows"][0]["query"]["source_language"], "en-gb");
    assert_eq!(result["rows"][1]["result"]["status"], "missing");
    assert_eq!(result["rows"][2]["result"]["status"], "stale_anchor");
    assert!(!String::from_utf8_lossy(&saved).contains(SOURCE));
    assert!(!run("query.json", &[b], "suggestions.json").status.success());
    assert_eq!(fs::read(paths[0].join("suggestions.json")).unwrap(), saved);
    let conflict = run("query.json", &[a,b], "conflicts.json");
    assert!(conflict.status.success());
    let c: Value = serde_json::from_slice(&fs::read(paths[0].join("conflicts.json")).unwrap()).unwrap();
    assert_eq!(c["rows"][0]["result"], json!({"status":"conflict","reviewed_matches":2}));
    assert!(!run("query.json", &[a,a], "unused.json").status.success());
    let memory: Value = serde_json::from_slice(&before[1]).unwrap();
    let paragraph = &memory["paragraphs"]["different-id"];
    let repeated = format!("{{\"paragraphs\":{{\"duplicate\":{paragraph},\"duplicate\":{paragraph}}}}}");
    fs::write(demo.0.join("malformed.json"), repeated).unwrap();
    assert!(!run("query.json", &["malformed.json"], "bad.json").status.success());
    assert!(!paths[0].join("bad.json").exists() && !paths[0].join("unused.json").exists());
    for (path, original) in paths.iter().zip(before) {
        assert_eq!(fs::read(path.join(TRANSLATION_MEMORY_FILE)).unwrap(), original);
        assert!(!path.join(".abf-translation-memory.cli-lock").exists());
    }
}
