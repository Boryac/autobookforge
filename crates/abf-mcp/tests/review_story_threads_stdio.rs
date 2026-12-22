use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use abf_ir::content_fingerprint;
use serde_json::{json, Value};

const TOOL: &str = "review_authored_story_threads";
const SETUP: &str = "他收起半张倚窗地图。";
const OPEN: &str = "门边留下一小瓶墨。";
const PAYOFF: &str = "她带来了其余的地图。";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    directory: PathBuf,
    source: PathBuf,
    sidecar: PathBuf,
    raw: String,
    manifest: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "abf-thread-stdio-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let source = directory.join("source.txt");
        let sidecar = directory.join("threads.json");
        let raw = format!("\u{feff}第一章 私密题名\r\n\r\n{SETUP}\r\n\r\n第二章 门廊\r\n\r\n{OPEN}\r\n\r\n第三章 来信\r\n\r\n{PAYOFF}\r\n");
        let manifest = serde_json::to_vec(&json!({
            "schema": "autobookforge.authored-story-threads.v1",
            "source_blake3": content_fingerprint(raw.as_bytes()),
            "threads": [
                {
                    "id": "map", "setup": {"chapter_id":"ch000","paragraph":SETUP},
                    "resolution":{"state":"payoff","anchor":{"chapter_id":"ch002","paragraph":PAYOFF}}
                },
                {
                    "id": "ink", "setup":{"chapter_id":"ch001","paragraph":OPEN},
                    "resolution":{"state":"open"}
                }
            ]
        })).unwrap();
        fs::write(&source, raw.as_bytes()).unwrap();
        fs::write(&sidecar, &manifest).unwrap();
        Self {
            directory,
            source,
            sidecar,
            raw,
            manifest,
        }
    }

    fn args(&self) -> Value {
        json!({
            "path": self.source.to_str().unwrap(),
            "source_blake3": content_fingerprint(self.raw.as_bytes()),
            "sidecar_path": self.sidecar.to_str().unwrap(),
            "sidecar_blake3": content_fingerprint(&self.manifest),
        })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for file in [&self.source, &self.sidecar] {
            let _ = fs::remove_file(file);
        }
        let _ = fs::remove_dir(&self.directory);
    }
}

fn call(id: u64, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":TOOL,"arguments":args}})
}

fn run(input: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_abf-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in input {
        writeln!(stdin, "{message}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn assert_denied_with(responses: &[Value], reason: &str) {
    assert_eq!(responses[0]["result"]["isError"], true);
    let message = responses[0]["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(message.contains(reason), "{message}");
}

fn assert_contents_unchanged(path: &Path, expected: &[u8]) {
    assert_eq!(fs::read(path).unwrap(), expected);
}

#[test]
fn actual_stdio_discovers_tool_and_reports_native_bom_crlf_coordinates_without_prose() {
    let fixture = Fixture::new();
    let out = run(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        call(2, fixture.args()),
    ]);
    assert_eq!(out.len(), 2);
    let tools = out[0]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|item| item["name"] == TOOL));
    assert_eq!(out[1]["result"]["isError"], false);
    let wire = out[1]["result"]["content"][0]["text"].as_str().unwrap();
    for private in [
        SETUP,
        OPEN,
        PAYOFF,
        "私密题名",
        fixture.source.to_str().unwrap(),
    ] {
        assert!(!wire.contains(private));
    }
    let receipt: Value = serde_json::from_str(wire).unwrap();
    assert_eq!(receipt["state"], "review_only");
    assert_eq!(receipt["offset_unit"], "original_utf8_bytes");
    assert_eq!(receipt["had_utf8_bom"], true);
    assert_eq!(
        receipt["review"]["source_blake3"],
        content_fingerprint(fixture.raw.as_bytes())
    );
    assert_eq!(
        receipt["review"]["sidecar_blake3"],
        content_fingerprint(&fixture.manifest)
    );
    let findings = receipt["review"]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["status"], "recorded_later_payoff");
    assert_eq!(findings[0]["intervening_chapters"], 1);
    assert_eq!(
        findings[0]["setup"]["source_span"]["start"],
        fixture.raw.find(SETUP).unwrap()
    );
    assert_eq!(
        findings[0]["payoff"]["source_span"]["end"],
        fixture.raw.find(PAYOFF).unwrap() + PAYOFF.len()
    );
    assert_eq!(findings[1]["status"], "review_declared_open");
    assert_eq!(receipt["review"]["source_edited"], false);
    assert_contents_unchanged(&fixture.source, fixture.raw.as_bytes());
    assert_contents_unchanged(&fixture.sidecar, &fixture.manifest);
}

#[test]
fn actual_stdio_holds_changed_source_and_sidecar_and_oversize_before_review() {
    let fixture = Fixture::new();
    let args = fixture.args();
    let stale_source = fixture.raw.replace("他", "她");
    fs::write(&fixture.source, stale_source.as_bytes()).unwrap();
    let legacy_pin = run(&[call(1, args.clone())]);
    assert_denied_with(&legacy_pin, "BLAKE3");
    let mut freshly_pinned_source = args.clone();
    freshly_pinned_source["source_blake3"] = json!(content_fingerprint(stale_source.as_bytes()));
    let stale_sidecar_source_binding = run(&[call(2, freshly_pinned_source)]);
    assert_denied_with(
        &stale_sidecar_source_binding,
        "does not bind this exact source",
    );

    fs::write(&fixture.source, fixture.raw.as_bytes()).unwrap();
    let changed_sidecar = [fixture.manifest.as_slice(), b"\n"].concat();
    fs::write(&fixture.sidecar, &changed_sidecar).unwrap();
    let stale_sidecar = run(&[call(3, args.clone())]);
    assert_denied_with(&stale_sidecar, "BLAKE3");
    let oversize = vec![b' '; 32 * 1024 + 1];
    fs::write(&fixture.sidecar, &oversize).unwrap();
    let mut matching_pin = args;
    matching_pin["sidecar_blake3"] = json!(content_fingerprint(&oversize));
    let exceeds_budget = run(&[call(4, matching_pin)]);
    assert_denied_with(&exceeds_budget, "大小范围");
    assert_contents_unchanged(&fixture.source, fixture.raw.as_bytes());
    assert_contents_unchanged(&fixture.sidecar, &oversize);
}
