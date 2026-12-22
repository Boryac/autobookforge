#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const EAST: &[u8] = include_bytes!("../examples/premium-whole-books/east-station.md");
const FROST: &[u8] = include_bytes!("../examples/premium-whole-books/frost-register.md");
const PLATE: &str =
    "OEBPS/images/figure-4b39316dd21545f39417a731de405fe046f4e92564dace59e870e1b44e7977cd.jpg";
const MET_SHA: &str = "ccbe9fc76e09a0f83688bfd51c8be8acf5e83ba84626ff2769bed097818af578";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("abf-scene-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("east.md"), EAST).unwrap();
        fs::write(path.join("frost.md"), FROST).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/premium-open-art");
        fs::copy(
            source.join("met-54400-original.jpg"),
            path.join("east-plate.jpg"),
        )
        .unwrap();
        fs::copy(
            source.join("met-70033-original.jpg"),
            path.join("other-plate.jpg"),
        )
        .unwrap();
        Self(path)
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
fn extract(epub: &Path, key: &str) -> Vec<u8> {
    let out = Command::new("tar.exe")
        .arg("-xOf")
        .arg(epub)
        .arg(key)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn read(epub: &Path, key: &str) -> String {
    String::from_utf8(extract(epub, key)).unwrap()
}

#[test]
fn east_scene_and_narrative_cover_are_exact_and_classical_cover_remains_separate() {
    let f = Fixture::new();
    let scene = f.good(&[
        "plan",
        "east.md",
        "--anchor-chapter",
        "ch001",
        "--anchor-asset",
        "met-54400",
    ]);
    assert_eq!(scene["figure_anchors"]["asset_key"], "met-54400");
    let candidates = scene["figure_anchors"]["entries"].as_array().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["excerpt"], "◇");
    assert_eq!(
        scene["manuscript_blake3"],
        abf_ir::content_fingerprint(EAST)
    );
    let east_recipe = json!({
        "source":{"schema_version":1,"manuscript_blake3":scene["manuscript_blake3"],
            "title":"东站末班来信","subtitle":"三幕小叙事","rights":"原创虚构样稿；馆藏图版另列来源。","language":"zh-CN"},
        "profile_id":"illustration-lead","cover_direction":"narrative_window",
        "options":{"cover_page":true,"half_title":false,"notes":"chapter_notes","rear_rights":true,"edition_note":"样稿 v1.0；默认只保留文本，插图须经显式选择。"}
    });
    let selection = json!({"schema_version":1,"source_fingerprint_blake3":scene["manuscript_blake3"],"asset_key":"met-54400",
        "image":"east-plate.jpg","placements":[{"chapter_id":"ch001","block_index":candidates[0]["block_index"],
        "block_fingerprint":candidates[0]["block_fingerprint"],"alt":"两幅扇形纹样。","caption":{"text":"梅花与波浪，独立历史图版。"}}]});
    f.put("east.json", &east_recipe);
    f.put("east-figures.json", &selection);
    let planned = f.good(&[
        "plan",
        "east.md",
        "--manifest",
        "east.json",
        "--figures",
        "east-figures.json",
    ]);
    assert_eq!(planned["cover_design"]["direction"], "narrative_window");
    assert_eq!(planned["cover_design"]["artwork"], "original_abstract");
    assert_eq!(planned["figures"]["source_sha256"], MET_SHA);
    assert!(!f.0.join("east.epub").exists());
    let actual = f.good(&[
        "build",
        "east.md",
        "--manifest",
        "east.json",
        "--figures",
        "east-figures.json",
        "--out",
        "east.epub",
    ]);
    assert_eq!(actual["cover_design"], planned["cover_design"]);
    assert_eq!(actual["publication_approved"], false);
    let epub = f.0.join("east.epub");
    let cover = read(&epub, "OEBPS/images/cover.svg");
    assert!(
        cover.contains("cover-original-abstract")
            && cover.contains("东站末班来信")
            && !cover.contains("data:image/jpeg")
    );
    assert!(read(&epub, "OEBPS/text/titlepage.xhtml").contains("三幕小叙事"));
    let opf = read(&epub, "OEBPS/content.opf");
    assert!(
        opf.contains("东站末班来信") && !opf.contains("urn:isbn:") && !opf.contains("halftitle")
    );
    assert_eq!(opf.matches("idref=\"nav\"").count(), 1);
    assert_eq!(
        extract(&epub, PLATE),
        fs::read(f.0.join("east-plate.jpg")).unwrap()
    );
    let middle = read(&epub, "OEBPS/text/chapter-001.xhtml");
    let marker = middle.find('◇').unwrap();
    let image = middle.find("<figure").unwrap();
    let after = middle.find("她没有再照前面").unwrap();
    assert!(marker < image && image < after, "{middle}");
    assert!(
        middle.contains("JP1812")
            && middle.contains("id=\"fn-ch1-1\"")
            && middle.contains("href=\"#ref-ch1-1\""),
        "{middle}"
    );
    let first = read(&epub, "OEBPS/text/chapter-000.xhtml");
    let third = read(&epub, "OEBPS/text/chapter-002.xhtml");
    let all = format!("{first}{middle}{third}");
    assert_eq!(all.matches("class=\"abf-dialogue\"").count(), 9);
    assert_eq!(all.matches("【系统】").count(), 2);
    assert!(read(&epub, "OEBPS/text/figure-credits.xhtml").contains("JP1812"));
    assert!(!read(&epub, "OEBPS/nav.xhtml").contains("text/endnotes.xhtml"));

    let mut mistaken = selection.clone();
    mistaken["image"] = json!("other-plate.jpg");
    f.put("wrong-key.json", &mistaken);
    assert!(!f
        .run(&[
            "build",
            "east.md",
            "--manifest",
            "east.json",
            "--figures",
            "wrong-key.json",
            "--out",
            "wrong.epub"
        ])
        .status
        .success());
    let normal = f.good(&["plan", "east.md", "--anchor-chapter", "ch001"]);
    let paragraph = normal["figure_anchors"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| {
            v["excerpt"]
                .as_str()
                .is_some_and(|t| t.starts_with("她没有再照前面"))
        })
        .unwrap();
    let mut misplaced = selection.clone();
    misplaced["placements"][0]["block_index"] = paragraph["block_index"].clone();
    misplaced["placements"][0]["block_fingerprint"] = paragraph["block_fingerprint"].clone();
    f.put("wrong-anchor.json", &misplaced);
    assert!(!f
        .run(&[
            "plan",
            "east.md",
            "--manifest",
            "east.json",
            "--figures",
            "wrong-anchor.json"
        ])
        .status
        .success());
    let mut forbidden = east_recipe.clone();
    forbidden["options"]["cover_page"] = json!(false);
    f.put("off.json", &forbidden);
    assert!(!f
        .run(&[
            "plan",
            "east.md",
            "--manifest",
            "off.json",
            "--figures",
            "east-figures.json"
        ])
        .status
        .success());
    assert!(!f.0.join("wrong.epub").exists());
    assert_eq!(fs::read(f.0.join("east.md")).unwrap(), EAST);

    let classical = json!({
        "source":{"schema_version":1,"manuscript_blake3":abf_ir::content_fingerprint(FROST),
          "title":"薄霜簿","subtitle":"三卷杂记","rights":null,"language":"zh-CN"},
        "profile_id":"folio-quiet","cover_direction":"classical_spare",
        "options":{"cover_page":true,"half_title":true,"notes":"book_endnotes","rear_rights":false,"edition_note":null}
    });
    f.put("frost.json", &classical);
    let frost = f.good(&[
        "build",
        "frost.md",
        "--manifest",
        "frost.json",
        "--out",
        "classical.epub",
    ]);
    assert_eq!(frost["cover_design"]["title_is_vertical"], true);
    let classical = read(&f.0.join("classical.epub"), "OEBPS/images/cover.svg");
    assert_eq!(classical.matches("cover-live-title vertical").count(), 3);
    assert_ne!(classical, cover);
    assert!(!classical.contains("data:image/jpeg"));
    assert_eq!(fs::read(f.0.join("frost.md")).unwrap(), FROST);
}
