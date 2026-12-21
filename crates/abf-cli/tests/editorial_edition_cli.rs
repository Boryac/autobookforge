use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const BOOK: &str = "# First chapter\n\nAlice: First speech.\nBob: Second speech.\nAlice: Third speech.\n\n【系统】 Local status.\n\n# Second chapter\n\nOrdinary body text without decoration.\n";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("abf-editorial-cli-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("sample.md"), BOOK).unwrap();
        Self(path)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .arg("editorial-edition")
            .args(args)
            .output()
            .unwrap()
    }
    fn receipt(&self, args: &[&str]) -> Value {
        let result = self.run(args);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    }
    fn put(&self, name: &str, data: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(data).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn recipe(source: &Value, motif: &str, chapters: Value) -> Value {
    json!({
        "schema_version":1,"source_fingerprint_blake3":source["source_fingerprint_blake3"],
        "edition":{"motif":motif,"dialogue":"bubbles","system":"panel","chapters":chapters}
    })
}

#[test]
fn plan_is_read_only_and_rejects_ambiguous_or_stale_routing() {
    let f = Fixture::new();
    let scan = f.receipt(&["plan", "sample.md"]);
    let rows = &scan["routing"]["chapters"];
    assert_eq!(rows[0]["chapter_id"], "ch000");
    assert_eq!(rows[1]["chapter_id"], "ch001");
    assert_eq!(
        scan["source_fingerprint_blake3"],
        abf_ir::content_fingerprint(BOOK.as_bytes())
    );
    let good = recipe(
        &scan,
        "linen",
        json!([{"chapter_id":"ch001","motif":"orbit"}]),
    );
    f.put("edition.json", &good);
    let plan = f.receipt(&["plan", "sample.md", "--recipe", "edition.json"]);
    assert_eq!(plan["status"], "plan");
    assert_eq!(plan["routing"]["chapters"][0]["motif"], "linen");
    assert_eq!(plan["routing"]["chapters"][1]["motif"], "orbit");
    assert_eq!(plan["routing"]["chapters"][1]["overridden"], true);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 2);
    let cases = [
        (
            "unknown",
            recipe(
                &scan,
                "linen",
                json!([{"chapter_id":"ch999","motif":"orbit"}]),
            ),
        ),
        (
            "duplicate",
            recipe(
                &scan,
                "linen",
                json!([{"chapter_id":"ch001","motif":"orbit"},{"chapter_id":"ch001","motif":"ledger"}]),
            ),
        ),
        ("import", recipe(&scan, "file:///outside.css", json!([]))),
        ("extra", {
            let mut v = good.clone();
            v["edition"]["css"] = json!("not allowed");
            v
        }),
    ];
    for (name, recipe) in cases {
        let src = format!("{name}.json");
        let out = format!("{name}.epub");
        f.put(&src, &recipe);
        assert!(
            !f.run(&["build", "sample.md", "--recipe", &src, "--out", &out])
                .status
                .success(),
            "{name}"
        );
        assert!(!f.0.join(out).exists());
    }
    fs::write(f.0.join("sample.md"), format!("{}\n", BOOK)).unwrap();
    let stale = f.run(&["plan", "sample.md", "--recipe", "edition.json"]);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("stale"));
}

#[cfg(windows)]
fn extract(path: &Path, member: &str) -> String {
    let result = Command::new("tar.exe")
        .args(["-xOf"])
        .arg(path)
        .arg(member)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[cfg(windows)]
#[test]
fn three_recipes_build_distinct_real_chapter_markup_without_overwriting() {
    let f = Fixture::new();
    let source = f.receipt(&["plan", "sample.md"]);
    for motif in ["linen", "ledger", "orbit"] {
        let recipe_path = format!("{motif}.json");
        let out = format!("{motif}.epub");
        let mut recipe = recipe(
            &source,
            motif,
            if motif == "orbit" {
                json!([{"chapter_id":"ch001","motif":"linen"}])
            } else {
                json!([])
            },
        );
        if motif == "ledger" {
            recipe["edition"]["dialogue"] = json!("plain");
            recipe["edition"]["system"] = json!("plain");
        }
        f.put(&recipe_path, &recipe);
        let read = f.receipt(&["plan", "sample.md", "--recipe", &recipe_path]);
        let built = f.receipt(&[
            "build",
            "sample.md",
            "--recipe",
            &recipe_path,
            "--out",
            &out,
        ]);
        assert_eq!(read["routing"], built["routing"]);
        let path = f.0.join(&out);
        let bytes = fs::read(&path).unwrap();
        assert_eq!(built["bytes"], bytes.len());
        let one = extract(&path, "OEBPS/text/chapter-000.xhtml");
        let two = extract(&path, "OEBPS/text/chapter-001.xhtml");
        assert!(one.contains(&format!("abf-editorial-{motif}")), "{one}");
        let second = if motif == "orbit" { "linen" } else { motif };
        assert!(two.contains(&format!("abf-editorial-{second}")), "{two}");
        assert!(
            one.contains("abf-editorial-opener") && one.contains("aria-hidden=\"true\""),
            "{one}"
        );
        assert!(
            one.contains("abf-dialogue")
                && one.contains("First speech.")
                && one.contains("Local status."),
            "{one}"
        );
        assert_eq!(one.contains("abf-editorial-bubbles"), motif != "ledger");
        assert_eq!(one.contains("abf-editorial-system"), motif != "ledger");
        assert!(!two.contains("abf-editorial-system"));
        assert!(!f
            .run(&[
                "build",
                "sample.md",
                "--recipe",
                &recipe_path,
                "--out",
                &out
            ])
            .status
            .success());
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(fs::read_to_string(f.0.join("sample.md")).unwrap(), BOOK);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 7);
}
