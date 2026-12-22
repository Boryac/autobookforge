use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::{Command, Output}};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for name in ["source.txt", "voice-a.mp3", "voice-b.mp3", "timing.json", "overlap.json", "text.vtt", "bad.vtt"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn transcript_checks_exact_source_and_supplied_timings_then_exports_only_selected_track() {
    const SRC: &str = "First --> <v tag> & reading.\n\nSecond line.\n\nOther track only.\n";
    let sound = include_bytes!("../../abf-export/tests/fixtures/media-overlay-synthetic-silence.mp3");
    let root = std::env::temp_dir().join(format!("abf-vtt-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let demo = Fixture(root);
    fs::write(demo.0.join("source.txt"), SRC).unwrap();
    for p in ["voice-a.mp3", "voice-b.mp3"] { fs::write(demo.0.join(p), sound).unwrap(); }
    let run = |args: &[&str]| -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&demo.0)
            .arg("media-overlay").args(args).output().unwrap()
    };
    let map = run(&["map", "source.txt"]);
    assert!(map.status.success(), "{}", String::from_utf8_lossy(&map.stderr));
    let map: Value = serde_json::from_slice(&map.stdout).unwrap();
    let blocks = map["chapters"][0]["blocks"].as_array().unwrap();
    let id = |needle: &str| blocks.iter().find(|b| b["preview"].as_str().unwrap().contains(needle))
        .and_then(|b| b["block"].as_u64()).unwrap();
    let first = id("First -->");
    let second = id("Second line.");
    let other = id("Other track only.");
    let mut timing = json!({"schema_version":1,"tracks":[
        {"path":"voice-a.mp3","duration_ms":200}, {"path":"voice-b.mp3","duration_ms":200}
    ],"clips":[
        {"chapter":0,"block":first,"track":0,"begin_ms":10,"end_ms":70},
        {"chapter":0,"block":second,"track":0,"begin_ms":80,"end_ms":180},
        {"chapter":0,"block":other,"track":1,"begin_ms":5,"end_ms":120}
    ]});
    let timings = serde_json::to_vec(&timing).unwrap();
    fs::write(demo.0.join("timing.json"), &timings).unwrap();
    let actual = abf_ir::content_fingerprint(SRC.as_bytes());
    let transcript = |manifest: &str, digest: &str, out: &str| run(&["transcript","source.txt","--timing",manifest,
        "--track","0","--source-blake3",digest,"--out",out]);
    let success = transcript("timing.json", &actual, "text.vtt");
    assert!(success.status.success(), "{}", String::from_utf8_lossy(&success.stderr));
    let receipt: Value = serde_json::from_slice(&success.stdout).unwrap();
    assert_eq!(receipt["cues"], 2);
    assert_eq!(receipt["audio_blake3"], abf_ir::content_fingerprint(sound));
    assert!(!String::from_utf8_lossy(&success.stdout).contains("voice-a.mp3"));
    let vtt = fs::read_to_string(demo.0.join("text.vtt")).unwrap();
    assert!(vtt.starts_with("WEBVTT\n\n"));
    assert!(vtt.contains("00:00:00.010 --> 00:00:00.070\nFirst --&gt; &lt;v tag&gt; &amp; reading."));
    assert!(vtt.contains("00:00:00.080 --> 00:00:00.180\nSecond line."));
    assert!(!vtt.contains("Other track only.") && !vtt.contains("voice-a.mp3"));
    assert!(!transcript("timing.json", &actual, "text.vtt").status.success());
    assert_eq!(fs::read_to_string(demo.0.join("text.vtt")).unwrap(), vtt);
    assert!(!transcript("timing.json", &"0".repeat(64), "bad.vtt").status.success());
    timing["clips"][1]["begin_ms"] = 40.into();
    fs::write(demo.0.join("overlap.json"), serde_json::to_vec(&timing).unwrap()).unwrap();
    assert!(!transcript("overlap.json", &actual, "bad.vtt").status.success());
    assert!(!demo.0.join("bad.vtt").exists());
    assert_eq!(fs::read(demo.0.join("source.txt")).unwrap(), SRC.as_bytes());
    assert_eq!(fs::read(demo.0.join("timing.json")).unwrap(), timings);
    assert_eq!(fs::read(demo.0.join("voice-a.mp3")).unwrap(), sound);
    assert_eq!(fs::read_dir(&demo.0).unwrap().count(), 6);
}
