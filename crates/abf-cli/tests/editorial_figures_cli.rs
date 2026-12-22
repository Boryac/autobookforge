#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const MANUSCRIPT:&str="# 潮声之后\n\n潮水敲着空码头，渡船尚未回来。\n\n灯亮时，纸上终于留下一条归路。\n\n# 看海的人\n\n石阶干了，天刚亮。\n";
const FIGURE: &str =
    "OEBPS/images/figure-931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f.jpg";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("abf-figures-cli-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("art")).unwrap();
        fs::write(dir.join("sample.md"), MANUSCRIPT).unwrap();
        let original = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/premium-open-art/met-70033-original.jpg");
        fs::copy(original, dir.join("art/original.jpg")).unwrap();
        let texture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/premium-textures/paper-fiber-neutral.png");
        fs::copy(texture, dir.join("art/paper.png")).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .arg("editorial-edition")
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
    fn put(&self, path: &str, v: &Value) {
        fs::write(self.0.join(path), serde_json::to_vec(v).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn extract(epub: &Path, member: &str) -> Vec<u8> {
    let result = Command::new("tar.exe")
        .arg("-xOf")
        .arg(epub)
        .arg(member)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

#[test]
fn approved_met_figure_is_embedded_at_the_exact_cjk_anchor_and_nothing_changes_by_default() {
    let f = Fixture::new();
    let scan = f.good(&["plan", "sample.md", "--anchor-chapter", "ch000"]);
    let anchor = scan["figure_anchors"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["excerpt"]
                .as_str()
                .is_some_and(|line| line.contains("潮水敲着"))
        })
        .unwrap();
    let key = &scan["source_fingerprint_blake3"];
    f.put(
        "edition.json",
        &json!({"schema_version":1,"source_fingerprint_blake3":key,
        "edition":{"motif":"orbit","dialogue":"plain","system":"plain","chapters":[]}}),
    );
    let figures = json!({"schema_version":1,"source_fingerprint_blake3":key,"asset_key":"met-70033",
        "image":"art/original.jpg", "placements":[{"chapter_id":"ch000","block_index":anchor["block_index"],
        "block_fingerprint":anchor["block_fingerprint"],"alt":"波浪形镂空纸模 <馆藏>",
        "caption":{"text":"十九世纪的浪纹与归路。"}}]});
    f.put("figures.json", &figures);
    let preview = f.good(&[
        "plan",
        "sample.md",
        "--recipe",
        "edition.json",
        "--figures",
        "figures.json",
        "--texture",
        "art/paper.png",
    ]);
    assert_eq!(preview["figures"]["asset_key"], "met-70033");
    assert_eq!(preview["figures"]["rights"], "CC0-1.0");
    assert_eq!(
        preview["figures"]["placements"][0]["block_index"],
        anchor["block_index"]
    );
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4);
    f.good(&[
        "build",
        "sample.md",
        "--recipe",
        "edition.json",
        "--out",
        "plain.epub",
    ]);
    let built = f.good(&[
        "build",
        "sample.md",
        "--recipe",
        "edition.json",
        "--figures",
        "figures.json",
        "--texture",
        "art/paper.png",
        "--out",
        "art.epub",
    ]);
    assert_eq!(built["figures"], preview["figures"]);

    assert_eq!(built["texture"], preview["texture"]);
    assert_eq!(built["texture"]["asset_key"], "paper-fiber-neutral");
    let paper = fs::read(f.0.join("art/paper.png")).unwrap();
    assert_eq!(
        built["texture"]["blake3"],
        abf_ir::content_fingerprint(&paper)
    );
    let art = f.0.join("art.epub");
    assert_eq!(extract(&art, "OEBPS/images/editorial-paper.png"), paper);
    let css = String::from_utf8(extract(&art, "OEBPS/style.css")).unwrap();
    assert!(css
        .contains(".abf-figure-chapter-header { background-image:url(images/editorial-paper.png)"));
    let image = fs::read(f.0.join("art/original.jpg")).unwrap();
    assert_eq!(extract(&art, FIGURE), image);
    let opf = String::from_utf8(extract(&art, "OEBPS/content.opf")).unwrap();
    assert!(
        opf.contains("media-type=\"image/jpeg\"")
            && opf.contains(FIGURE.strip_prefix("OEBPS/").unwrap()),
        "{opf}"
    );
    let chapter = String::from_utf8(extract(&art, "OEBPS/text/chapter-000.xhtml")).unwrap();
    let first = chapter.find("潮水敲着空码头").unwrap();
    let figure = chapter.find("<figure").unwrap();
    let next = chapter.find("灯亮时").unwrap();
    assert!(first < figure && figure < next, "{chapter}");
    assert!(
        chapter.contains("alt=\"波浪形镂空纸模 &lt;馆藏&gt;\""),
        "{chapter}"
    );
    assert!(
        chapter.contains("十九世纪的浪纹与归路。")
            && chapter.contains("53.101.50")
            && chapter.contains("CC0 1.0"),
        "{chapter}"
    );
    let second = String::from_utf8(extract(&art, "OEBPS/text/chapter-001.xhtml")).unwrap();
    assert!(!second.contains("abf-editorial-figure"), "{second}");
    let plain = f.0.join("plain.epub");
    assert!(!String::from_utf8(extract(&plain, "OEBPS/content.opf"))
        .unwrap()
        .contains("image/jpeg"));
    assert!(
        !String::from_utf8(extract(&plain, "OEBPS/text/chapter-000.xhtml"))
            .unwrap()
            .contains("<figure")
    );

    let original_art = fs::read(&art).unwrap();
    assert!(!f
        .run(&[
            "build",
            "sample.md",
            "--recipe",
            "edition.json",
            "--figures",
            "figures.json",
            "--texture",
            "art/paper.png",
            "--out",
            "art.epub"
        ])
        .status
        .success());
    assert_eq!(fs::read(&art).unwrap(), original_art);
    let mut wrong_paper = paper.clone();
    wrong_paper[500] ^= 1;
    fs::write(f.0.join("art/false.png"), wrong_paper).unwrap();
    assert!(!f
        .run(&[
            "plan",
            "sample.md",
            "--recipe",
            "edition.json",
            "--figures",
            "figures.json",
            "--texture",
            "art/false.png"
        ])
        .status
        .success());
    let mut tampered = image.clone();
    tampered[200] ^= 1;
    fs::write(f.0.join("art/tampered.jpg"), tampered).unwrap();
    for (name, bad) in [
        ("source", {
            let mut m = figures.clone();
            m["source_fingerprint_blake3"] = json!("bad");
            m
        }),
        ("anchor", {
            let mut m = figures.clone();
            m["placements"][0]["block_fingerprint"] = json!("bad");
            m
        }),
        ("duplicate", {
            let mut m = figures.clone();
            let row = m["placements"][0].clone();
            m["placements"].as_array_mut().unwrap().push(row);
            m
        }),
        ("missing-alt", {
            let mut m = figures.clone();
            m["placements"][0].as_object_mut().unwrap().remove("alt");
            m
        }),
        ("missing-caption", {
            let mut m = figures.clone();
            m["placements"][0]
                .as_object_mut()
                .unwrap()
                .remove("caption");
            m
        }),
        ("traversal", {
            let mut m = figures.clone();
            m["image"] = json!("../outside.jpg");
            m
        }),
        ("tampered", {
            let mut m = figures.clone();
            m["image"] = json!("art/tampered.jpg");
            m
        }),
    ] {
        let manifest = format!("{name}.json");
        let output = format!("{name}.epub");
        f.put(&manifest, &bad);
        let rejected = f.run(&[
            "build",
            "sample.md",
            "--recipe",
            "edition.json",
            "--figures",
            &manifest,
            "--out",
            &output,
        ]);
        assert!(!rejected.status.success(), "{name}");
        assert!(!f.0.join(output).exists());
    }
    assert_eq!(
        fs::read_to_string(f.0.join("sample.md")).unwrap(),
        MANUSCRIPT
    );
    assert_eq!(fs::read(f.0.join("art/original.jpg")).unwrap(), image);
    assert!(!fs::read_dir(&f.0).unwrap().any(|p| p
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".abf-editorial-")));
}
