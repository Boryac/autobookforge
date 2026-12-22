#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const EAST: &[u8] = include_bytes!("../examples/premium-whole-books/east-station.md");
const GETTY_PATH: &str =
    "OEBPS/images/figure-d3cf59109e254ccbab0061f306625e5b30bf2058c9cec46b0db6e895b2aba9dc.jpg";
const MET_PATH: &str =
    "OEBPS/images/figure-4b39316dd21545f39417a731de405fe046f4e92564dace59e870e1b44e7977cd.jpg";
const GETTY_SHA: &str = "9c3a87af3cb89b164ecf96bafb3c07092913c4b0171e1c481b0121de9230a230";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let folder =
            std::env::temp_dir().join(format!("abf-getty-opener-{}-{stamp}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("east.md"), EAST).unwrap();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/premium-open-art");
        fs::copy(
            assets.join("getty-84.XM.695.22-original.jpg"),
            folder.join("getty.jpg"),
        )
        .unwrap();
        fs::copy(
            assets.join("met-54400-original.jpg"),
            folder.join("met.jpg"),
        )
        .unwrap();
        Self(folder)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .arg("whole-book")
            .args(args)
            .output()
            .unwrap()
    }
    fn good(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn put(&self, name: &str, value: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(value).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn read_zip(epub: &Path, part: &str) -> Vec<u8> {
    let out = Command::new("tar.exe")
        .arg("-xOf")
        .arg(epub)
        .arg(part)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn xhtml(epub: &Path, part: &str) -> String {
    String::from_utf8(read_zip(epub, part)).unwrap()
}

#[test]
fn exact_getty_opener_is_distinct_from_body_met_plate_and_only_follows_explicit_heading() {
    let f = Fixture::new();
    let map = f.good(&[
        "plan",
        "east.md",
        "--opener-chapter",
        "ch000",
        "--opener-asset",
        "getty-104jbv",
        "--anchor-chapter",
        "ch001",
        "--anchor-asset",
        "met-54400",
    ]);
    assert_eq!(map["opener_anchor"]["asset_key"], "getty-104jbv");
    assert_eq!(map["opener_anchor"]["placement"], "before_live_heading");
    let hero = &map["opener_anchor"]["anchor"];
    let scene = &map["figure_anchors"]["entries"][0];
    assert_eq!(scene["excerpt"], "◇");
    let digest = &map["manuscript_blake3"];
    let whole = json!({
      "source":{"schema_version":1,"manuscript_blake3":digest,"title":"东站末班来信","subtitle":"三幕小叙事","rights":"原创虚构样稿。","language":"zh-CN"},
      "profile_id":"illustration-lead","cover_direction":"narrative_window",
      "options":{"cover_page":true,"half_title":true,"notes":"chapter_notes","rear_rights":true,"edition_note":null}
    });
    let opener = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"getty-104jbv","image":"getty.jpg",
      "placements":[{"chapter_id":"ch000","block_index":hero["block_index"],"block_fingerprint":hero["block_fingerprint"],
       "alt":"蒸汽机车在烟雾里驶近，铁轨向前景展开。",
       "caption":{"text":"1902年美国铁路历史摄影图版，非小说中的虚构东站。"}}]});
    let figure = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"met-54400","image":"met.jpg",
      "placements":[{"chapter_id":"ch001","block_index":scene["block_index"],"block_fingerprint":scene["block_fingerprint"],
       "alt":"两张扇面纹样。","caption":{"text":"独立历史图版，不代表小说现场。"}}]});
    f.put("whole.json", &whole);
    f.put("opener.json", &opener);
    f.put("body.json", &figure);
    let p = f.good(&[
        "plan",
        "east.md",
        "--manifest",
        "whole.json",
        "--openers",
        "opener.json",
        "--figures",
        "body.json",
    ]);
    assert_eq!(p["chapter_openers"]["source_sha256"], GETTY_SHA);
    assert_eq!(p["figures"]["asset_key"], "met-54400");
    assert!(!f.0.join("east.epub").exists());
    let args = [
        "build",
        "east.md",
        "--manifest",
        "whole.json",
        "--openers",
        "opener.json",
        "--figures",
        "body.json",
        "--out",
        "east.epub",
    ];
    let b = f.good(&args);
    assert_eq!(b["chapter_openers"], p["chapter_openers"]);
    assert_eq!(b["publication_approved"], false);
    let path = f.0.join("east.epub");
    let jpg = fs::read(f.0.join("getty.jpg")).unwrap();
    assert_eq!(read_zip(&path, GETTY_PATH), jpg);
    assert_eq!(
        read_zip(&path, MET_PATH),
        fs::read(f.0.join("met.jpg")).unwrap()
    );
    let first = xhtml(&path, "OEBPS/text/chapter-000.xhtml");
    let photo = first
        .find("<figure class=\"abf-chapter-opener-art\">")
        .unwrap();
    let title = first.find("<h1").unwrap();
    assert!(
        photo < title && first.contains("width=\"240\"/>"),
        "{first}"
    );
    assert!(
        first.contains("非小说中的虚构东站")
            && first.contains("<small>Alfred Stieglitz · Getty, 1902</small>")
            && !first.contains("84.XM.695.22"),
        "{first}"
    );
    assert!(!first.contains("JP1812"));
    let middle = xhtml(&path, "OEBPS/text/chapter-001.xhtml");
    assert!(middle.find('◇').unwrap() < middle.find("<figure").unwrap());
    assert!(
        !middle.contains("abf-chapter-opener-art")
            && middle.contains("JP1812")
            && middle.contains("id=\"fn-ch1-1\"")
    );
    assert!(!xhtml(&path, "OEBPS/text/chapter-002.xhtml").contains("<figure"));
    let credits = xhtml(&path, "OEBPS/text/figure-credits.xhtml");
    assert_eq!(credits.matches("84.XM.695.22").count(), 1);
    assert!(credits.contains("J. Paul Getty Museum") && credits.contains("Getty Open Content Program (CC0)"));
    assert_eq!(credits.matches("JP1812").count(), 1);
    assert!(
        credits.contains("https://www.getty.edu/art/collection/object/104JBV")
            && credits.contains("CC0 1.0")
    );
    assert!(!xhtml(&path, "OEBPS/images/cover.svg").contains("84.XM.695.22"));

    let mut panels = whole.clone();
    panels["system_message_panels"] = json!(true);
    f.put("narrative.json", &panels);
    let enabled = f.good(&[
        "build", "east.md", "--manifest", "narrative.json", "--openers", "opener.json",
        "--figures", "body.json", "--out", "east-narrative.epub",
    ]);
    assert_eq!(enabled["system_message_panels"], true);
    assert!(b.get("system_message_panels").is_none());
    let styled = f.0.join("east-narrative.epub");
    for i in 0..3 {
        let part = format!("OEBPS/text/chapter-{i:03}.xhtml");
        let original = xhtml(&path, &part);
        let styled = xhtml(&styled, &part);
        assert_eq!(styled.matches(" abf-narrative-system").count(), usize::from(i != 1));
        if i != 1 {
            assert!(styled.contains(r#" abf-narrative-system">【系统】"#));
        }
        assert_eq!(styled.replace(" abf-narrative-system", ""), original);
    }
    assert_eq!(xhtml(&path, "OEBPS/nav.xhtml"), xhtml(&styled, "OEBPS/nav.xhtml"));
    panels["cover_direction"] = json!("classical_spare");
    f.put("invalid-narrative.json", &panels);
    let invalid = f.run(&["build", "east.md", "--manifest", "invalid-narrative.json",
        "--figures", "body.json", "--out", "invalid-narrative.epub"]);
    assert!(!invalid.status.success());
    assert!(!f.0.join("invalid-narrative.epub").exists());

    let before = fs::read(&path).unwrap();
    assert!(!f.run(&args).status.success());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!f
        .run(&[
            "plan",
            "east.md",
            "--manifest",
            "whole.json",
            "--figures",
            "opener.json"
        ])
        .status
        .success());
    let mut changed = jpg.clone();
    changed[100] ^= 1;
    fs::write(f.0.join("tampered.jpg"), changed).unwrap();
    for candidate in [
        {
            let mut x = opener.clone();
            x["image"] = json!("tampered.jpg");
            x
        },
        {
            let mut x = opener.clone();
            x["placements"][0]["block_index"] = json!(2);
            x
        },
        {
            let mut x = opener.clone();
            x["asset_key"] = json!("met-70033");
            x
        },
        {
            let mut x = opener.clone();
            x["source_fingerprint_blake3"] = json!("stale");
            x
        },
    ] {
        f.put("bad.json", &candidate);
        assert!(!f
            .run(&[
                "build",
                "east.md",
                "--manifest",
                "whole.json",
                "--openers",
                "bad.json",
                "--out",
                "bad.epub"
            ])
            .status
            .success());
        assert!(!f.0.join("bad.epub").exists());
    }
    assert_eq!(fs::read(f.0.join("east.md")).unwrap(), EAST);
}
