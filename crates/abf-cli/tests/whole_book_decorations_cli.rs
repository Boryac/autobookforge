#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const BOOK:&str="# 水线与镂纸\n\n这张波纹纸模在潮声旁晾了很久。\n\n既看过印版，才翻到案头另外两张扇面。\n\n◇\n\n扇面中的梅枝留在纸背。\n\n# 空纸\n\n本章不设插图。\n";
const WAVE: &str =
    "OEBPS/images/figure-931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f.jpg";
const FAN: &str =
    "OEBPS/images/figure-4b39316dd21545f39417a731de405fe046f4e92564dace59e870e1b44e7977cd.jpg";
const PAPER: &str = "OEBPS/images/editorial-paper.png";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "abf-whole-decorations-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("assets")).unwrap();
        fs::write(dir.join("demo.md"), BOOK).unwrap();
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (input, output) in [
            ("assets/premium-open-art/met-70033-original.jpg", "wave.jpg"),
            ("assets/premium-open-art/met-54400-original.jpg", "fan.jpg"),
            (
                "assets/premium-textures/paper-fiber-neutral.png",
                "paper.png",
            ),
        ] {
            fs::copy(repo.join(input), dir.join("assets").join(output)).unwrap();
        }
        Self(dir)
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
    fn put(&self, name: &str, v: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(v).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn extract(book: &Path, path: &str) -> Vec<u8> {
    let out = Command::new("tar.exe")
        .arg("-xOf")
        .arg(book)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn entry(book: &Path, path: &str) -> String {
    String::from_utf8(extract(book, path)).unwrap()
}

#[test]
fn exact_heading_art_and_paper_are_explicit_in_real_whole_book_zip() {
    let f = Fixture::new();
    let anchors = f.good(&[
        "plan",
        "demo.md",
        "--opener-chapter",
        "ch000",
        "--anchor-chapter",
        "ch000",
        "--anchor-asset",
        "met-54400",
    ]);
    assert_eq!(anchors["opener_anchor"]["placement"], "before_live_heading");
    let heading = &anchors["opener_anchor"]["anchor"];
    assert_eq!(heading["excerpt"], "水线与镂纸");
    let scene = &anchors["figure_anchors"]["entries"][0];
    assert_eq!(scene["excerpt"], "◇");
    let digest = &anchors["manuscript_blake3"];
    let manifest = json!({
        "source":{"schema_version":1,"manuscript_blake3":digest,"title":"水线与镂纸","subtitle":null,"rights":null,"language":"zh-CN"},
        "profile_id":"illustration-lead","paper_texture":"assets/paper.png",
        "options":{"cover_page":false,"half_title":true,"notes":"chapter_notes","rear_rights":false,"edition_note":null}
    });
    let hero = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"met-70033","image":"assets/wave.jpg","placements":[
        {"chapter_id":"ch000","block_index":heading["block_index"],"block_fingerprint":heading["block_fingerprint"],
          "alt":"纸模上的波浪。","caption":{"text":"开篇讲到的波纹纸模工艺。"}}]});
    let fan = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"met-54400","image":"assets/fan.jpg","placements":[
        {"chapter_id":"ch000","block_index":scene["block_index"],"block_fingerprint":scene["block_fingerprint"],
          "alt":"两张扇面纹样。","caption":{"text":"另一件馆藏，对照扇面工艺。"}}]});
    f.put("whole.json", &manifest);
    f.put("hero.json", &hero);
    f.put("mid.json", &fan);
    let plan = f.good(&[
        "plan",
        "demo.md",
        "--manifest",
        "whole.json",
        "--openers",
        "hero.json",
        "--figures",
        "mid.json",
    ]);
    assert_eq!(plan["chapter_openers"]["placement"], "before_live_heading");
    assert_eq!(plan["paper_texture"]["source"], "ambientCG Paper001");
    assert_eq!(
        plan["paper_texture"]["placement"],
        "chapter_opener_background"
    );
    assert!(!f.0.join("combined.epub").exists());
    let build = [
        "build",
        "demo.md",
        "--manifest",
        "whole.json",
        "--openers",
        "hero.json",
        "--figures",
        "mid.json",
        "--out",
        "combined.epub",
    ];
    let this = f.good(&build);
    assert_eq!(this["chapter_openers"], plan["chapter_openers"]);
    assert_eq!(this["paper_texture"], plan["paper_texture"]);
    assert_eq!(this["publication_approved"], false);
    let path = f.0.join("combined.epub");
    for (member, file) in [(WAVE, "wave.jpg"), (FAN, "fan.jpg"), (PAPER, "paper.png")] {
        assert_eq!(
            extract(&path, member),
            fs::read(f.0.join("assets").join(file)).unwrap()
        );
    }
    let start = entry(&path, "OEBPS/text/chapter-000.xhtml");
    let positions = [
        "<figure class=\"abf-chapter-opener-art\">",
        "<h1",
        "这张波纹纸模",
        "◇",
        "<figure class=\"abf-editorial-figure abf-scene-plate\">",
        "扇面中的梅枝",
    ]
    .map(|needle| {
        start
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}: {start}"))
    });
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "{start}"
    );
    assert!(
        start.contains("alt=\"纸模上的波浪。\"") && start.contains("width=\"240\"/>")
    );
    assert!(!entry(&path, "OEBPS/text/chapter-001.xhtml").contains("<figure"));
    let css = entry(&path, "OEBPS/style.css");
    assert!(
        css.contains(".abf-whole-textured .abf-candidate-opener")
            && css.contains("url(images/editorial-paper.png)")
    );
    let paper_credits = entry(&path, "OEBPS/text/paper-credits.xhtml");
    assert!(paper_credits.contains("ambientCG Paper001") && paper_credits.contains("CC0 1.0"));
    let art_credits = entry(&path, "OEBPS/text/figure-credits.xhtml");
    assert_eq!(art_credits.matches("53.101.50").count(), 1);
    assert_eq!(art_credits.matches("JP1812").count(), 1);
    let before = fs::read(&path).unwrap();
    assert!(!f.run(&build).status.success());
    assert_eq!(fs::read(&path).unwrap(), before);

    // Omitting paper is not implicit permission to load any tile. Hero-only
    // illustration-lead is accepted by the same preflight as the exporter.
    let mut plain = manifest.clone();
    plain.as_object_mut().unwrap().remove("paper_texture");
    f.put("no-paper.json", &plain);
    f.good(&[
        "plan",
        "demo.md",
        "--manifest",
        "no-paper.json",
        "--openers",
        "hero.json",
    ]);
    f.good(&[
        "build",
        "demo.md",
        "--manifest",
        "no-paper.json",
        "--openers",
        "hero.json",
        "--out",
        "hero-only.epub",
    ]);
    let package = entry(&f.0.join("hero-only.epub"), "OEBPS/content.opf");
    assert!(!package.contains("editorial-paper.png") && !package.contains("paper-credits.xhtml"));

    let mut tampered = fs::read(f.0.join("assets/paper.png")).unwrap();
    tampered[100] ^= 1;
    fs::write(f.0.join("assets/bad.png"), tampered).unwrap();
    for bad in [
        "assets/bad.png",
        "https://not-a-resource.example/paper.png",
        "../outside.png",
    ] {
        let mut recipe = manifest.clone();
        recipe["paper_texture"] = json!(bad);
        f.put("bad-paper.json", &recipe);
        assert!(!f
            .run(&[
                "plan",
                "demo.md",
                "--manifest",
                "bad-paper.json",
                "--openers",
                "hero.json"
            ])
            .status
            .success());
    }
    for bad in [
        {
            let mut recipe = hero.clone();
            recipe["source_fingerprint_blake3"] = json!("stale");
            recipe
        },
        {
            let mut recipe = hero.clone();
            recipe["placements"][0]["block_fingerprint"] = json!("stale");
            recipe
        },
        {
            let mut recipe = hero.clone();
            let x = recipe["placements"][0].clone();
            recipe["placements"].as_array_mut().unwrap().push(x);
            recipe
        },
        {
            let mut recipe = hero.clone();
            recipe["placements"][0]["block_index"] = scene["block_index"].clone();
            recipe["placements"][0]["block_fingerprint"] = scene["block_fingerprint"].clone();
            recipe
        },
    ] {
        f.put("bad-hero.json", &bad);
        assert!(!f
            .run(&[
                "build",
                "demo.md",
                "--manifest",
                "whole.json",
                "--openers",
                "bad-hero.json",
                "--out",
                "bad.epub"
            ])
            .status
            .success());
        assert!(!f.0.join("bad.epub").exists());
    }
    assert_eq!(fs::read_to_string(f.0.join("demo.md")).unwrap(), BOOK);
}
