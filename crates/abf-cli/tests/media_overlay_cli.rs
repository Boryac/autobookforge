use serde_json::{json, Value};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn media_overlay_cli_packages_local_narration_and_rejects_unsafe_timings() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("abf-overlay-cli-{}-{stamp}", std::process::id()));
    let media = root.join("media");
    std::fs::create_dir_all(&media).unwrap();
    let silence =
        include_bytes!("../../abf-export/tests/fixtures/media-overlay-synthetic-silence.mp3");
    std::fs::write(media.join("silence.mp3"), silence).unwrap();
    std::fs::write(root.join("outside.mp3"), silence).unwrap();
    let manuscript = "# Opening\n\nA narrated paragraph.\n";
    std::fs::write(root.join("manuscript.md"), manuscript).unwrap();
    let timings = json!({"schema_version":1,"tracks":[{"path":"silence.mp3","duration_ms":200}],
        "clips":[{"chapter":0,"block":0,"track":0,"begin_ms":10,"end_ms":100}]});
    let write = |name: &str, data: &Value| {
        std::fs::write(media.join(name), serde_json::to_vec(data).unwrap()).unwrap()
    };
    write("timing.json", &timings);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["media-overlay"])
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
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let map = ok(run(&["map", "manuscript.md"]));
    let blocks = map["chapters"][0]["blocks"].as_array().unwrap();
    let index = blocks
        .iter()
        .find(|row| {
            row["preview"]
                .as_str()
                .is_some_and(|text| text.contains("narrated paragraph"))
        })
        .expect("map exposed the narration target")["block"]
        .as_u64()
        .unwrap();
    let mut timings = timings;
    timings["clips"][0]["block"] = index.into();
    write("timing.json", &timings);
    let build = |timing, out| run(&["build", "manuscript.md", "--timing", timing, "--out", out]);
    let mut bad = timings.clone();
    bad["clips"][0]["end_ms"] = 300.into();
    write("invalid.json", &bad);
    assert!(!build("media/invalid.json", "invalid.epub").status.success());
    assert!(!root.join("invalid.epub").exists());
    bad = timings;
    bad["tracks"][0]["path"] = "../outside.mp3".into();
    write("escape.json", &bad);
    assert!(!build("media/escape.json", "escape.epub").status.success());
    assert!(!root.join("escape.epub").exists());
    let report = ok(build("media/timing.json", "narrated.epub"));
    assert_eq!(report["clips"], 1);
    let out = root.join("narrated.epub");
    let epub = std::fs::read(&out).unwrap();
    assert!(epub.starts_with(b"PK\x03\x04"));
    for member in [
        b"OEBPS/overlay/chapter-000.smil".as_slice(),
        b"OEBPS/audio/track-000.mp3".as_slice(),
    ] {
        assert!(epub.windows(member.len()).any(|chunk| chunk == member));
    }
    assert!(epub.windows(silence.len()).any(|chunk| chunk == silence));
    let book = abf_ingest::ingest(&out).unwrap().book;
    assert!(book
        .chapters
        .iter()
        .flat_map(|chapter| chapter.blocks.iter())
        .any(|block| block.text.contains("A narrated paragraph.")));
    assert!(!build("media/timing.json", "narrated.epub").status.success());
    assert_eq!(std::fs::read(&out).unwrap(), epub);
    assert_eq!(
        std::fs::read_to_string(root.join("manuscript.md")).unwrap(),
        manuscript
    );
    assert_eq!(std::fs::read(media.join("silence.mp3")).unwrap(), silence);
    assert!(!std::fs::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| entry
            .file_name()
            .to_string_lossy()
            .starts_with(".abf-overlay-")));
    std::fs::remove_dir_all(root).unwrap();
}
