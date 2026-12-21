#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const CONTENT:&str="# 木船\n\n日光照在码头上。\n\n一条旧木船从北边回来[^1]。\n\n【旁注】校注：这里说的是同一只木船。\n\n[^1]: 保存脚注内容。\n\n# 归港\n\n望潮的人收起灯。\n";
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("abf-profile-cli-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("sample.md"), CONTENT).unwrap();
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/premium-open-art/met-70033-original.jpg"),
            dir.join("met-70033.jpg"),
        )
        .unwrap();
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
    fn receipt(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn put(&self, path: &str, data: Value) {
        fs::write(self.0.join(path), serde_json::to_vec(&data).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn extract(path: &Path, member: &str) -> Vec<u8> {
    let out = Command::new("tar.exe")
        .arg("-xOf")
        .arg(path)
        .arg(member)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[test]
fn forty_one_opt_in_profiles_build_actual_chapter_previews_without_publishing_or_overwriting() {
    let f = Fixture::new();
    let list = f.receipt(&["profiles"]);
    let expected = [
        "folio-quiet",
        "epigraph-rail",
        "illustration-lead",
        "scholarly-reader",
        "ribbon-romance",
        "learning-objectives",
        "centered-gate",
        "exercise-workbook",
        "layered-outline",
        "ledger-letters",
        "procedure-card",
        "suspense-silence",
        "anthology-divider",
        "compact-reference",
        "biography-timeline",
        "lesson-sidebar",
        "interface-rail",
        "illustrated-serial",
        "editorial-spread",
        "margin-index",
        "wuxia-scroll",
        "vignette-sections",
        "evidence-plates",
        "diary-dateline",
        "casebrief",
        "article-abstract",
        "manuscript-frame",
        "specimen-catalog",
        "notebook-fragments",
        "clue-dossier",
        "monograph-handbook",
        "alternating-plate",
        "still-between",
        "portrait-essay",
        "inline-story",
        "crest-saga",
        "fullbleed-proof",
        "double-caption",
        "margin-annotation",
        "travel-itinerary",
        "gallery-cards",
        "photographic-essay",
    ];
    let rows = list["profiles"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(list["publication_approved"], false);
    for id in ["illustration-lead", "illustrated-serial", "editorial-spread", "evidence-plates", "specimen-catalog", "alternating-plate", "still-between", "inline-story", "fullbleed-proof", "double-caption", "travel-itinerary", "gallery-cards", "photographic-essay"] {
        let row = rows.iter().find(|row| row["id"] == id).unwrap();
        assert_eq!(row["requires_verified_figure"], true);
    }
    assert!(rows.iter().all(
        |row| row["coverage"] == "chapter_epub_preview" && row["publication_approved"] == false
    ));
    let map = f.receipt(&["plan", "sample.md", "--anchor-chapter", "ch000"]);
    let anchor = map["figure_anchors"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["excerpt"] == "日光照在码头上。")
        .unwrap();
    let digest = &map["source_fingerprint_blake3"];
    f.put("edition.json",json!({"schema_version":1,"source_fingerprint_blake3":digest,
        "edition":{"motif":"orbit","dialogue":"plain","system":"plain","chapters":[{"chapter_id":"ch001","motif":"linen"}]}}));
    f.put("figures.json",json!({"schema_version":1,"source_fingerprint_blake3":digest,
        "asset_key":"met-70033","image":"met-70033.jpg","placements":[{"chapter_id":"ch000",
        "block_index":anchor["block_index"],"block_fingerprint":anchor["block_fingerprint"],"alt":"镂空浪纹",
        "caption":"omitted"}]}));

    let rejected = f.run(&[
        "plan",
        "sample.md",
        "--recipe",
        "edition.json",
        "--layout-profile",
        "illustration-lead",
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    let rejected = f.run(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "illustrated-serial", "--out", "missing-serial-art.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    assert!(!f.0.join("missing-serial-art.epub").exists());
    let rejected = f.run(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "inline-story", "--out", "missing-inline-art.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    assert!(!f.0.join("missing-inline-art.epub").exists());
    let rejected = f.run(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "still-between", "--out", "missing-scene-art.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    assert!(!f.0.join("missing-scene-art.epub").exists());
    let rejected = f.run(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "alternating-plate", "--out", "missing-alternating-art.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    assert!(!f.0.join("missing-alternating-art.epub").exists());
    let rejected = f.run(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "evidence-plates", "--out", "missing-evidence-art.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("explicitly anchored"));
    assert!(!f.0.join("missing-evidence-art.epub").exists());
    assert!(!f
        .run(&[
            "plan",
            "sample.md",
            "--recipe",
            "edition.json",
            "--layout-profile",
            "photographic-essay"
        ])
        .status
        .success());
    assert!(!f
        .run(&["plan", "sample.md", "--layout-profile", "folio-quiet"])
        .status
        .success());
    let rejected = f.run(&[
        "plan",
        "sample.md",
        "--recipe",
        "edition.json",
        "--layout-profile",
        "illustration-lead",
        "--figures",
        "figures.json",
        "--texture",
        "not-read.png",
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("--texture"));
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4);

    // Same existing verified figure: only the opt-in captioned run supplies explicit author text.
    f.put("captioned.json",json!({"schema_version":1,"source_fingerprint_blake3":digest,
        "asset_key":"met-70033","image":"met-70033.jpg","placements":[{"chapter_id":"ch000",
        "block_index":anchor["block_index"],"block_fingerprint":anchor["block_fingerprint"],"alt":"镂空浪纹",
        "caption":{"text":"作者题注仅用于观察曲线。"}}]}));

    f.receipt(&["build", "sample.md", "--recipe", "edition.json", "--layout-profile", "margin-annotation", "--figures", "figures.json", "--out", "margin-with-art.epub"]);
    let with_art = String::from_utf8(extract(&f.0.join("margin-with-art.epub"), "OEBPS/text/chapter-000.xhtml")).unwrap();
    assert!(!with_art.contains("<div class=\"abf-margin-pair\">") && with_art.contains("<figure"));

    for id in expected {
        let options = [
            "sample.md",
            "--recipe",
            "edition.json",
            "--layout-profile",
            id,
        ];
        let mut plan = vec!["plan"];
        plan.extend(options);
        let mut build = vec!["build"];
        build.extend(options);
        if matches!(id, "illustration-lead" | "illustrated-serial" | "editorial-spread" | "evidence-plates" | "specimen-catalog" | "alternating-plate" | "still-between" | "inline-story" | "fullbleed-proof" | "double-caption" | "travel-itinerary" | "gallery-cards" | "photographic-essay") {
            let figures = if id == "double-caption" { "captioned.json" } else { "figures.json" };
            plan.extend(["--figures", figures]);
            build.extend(["--figures", figures]);
        }
        let out = format!("{id}.epub");
        build.extend(["--out", out.as_str()]);
        let planned = f.receipt(&plan);
        assert_eq!(planned["premium_profile"]["id"], id);
        assert_eq!(planned["status"], "plan");
        assert_eq!(
            planned["editorial_baseline_routing"]["chapters"][1]["motif"],
            "linen"
        );
        assert!(!f.0.join(&out).exists());
        let receipt = f.receipt(&build);
        assert_eq!(receipt["premium_profile"], planned["premium_profile"]);
        assert_eq!(receipt["routing"], planned["routing"]);
        assert_eq!(receipt["premium_profile"]["publication_approved"], false);
        let path = f.0.join(&out);
        let before = fs::read(&path).unwrap();
        let one = String::from_utf8(extract(&path, "OEBPS/text/chapter-000.xhtml")).unwrap();
        let two = String::from_utf8(extract(&path, "OEBPS/text/chapter-001.xhtml")).unwrap();
        assert!(
            one.contains(&format!("abf-candidate-{id}"))
                && two.contains(&format!("abf-candidate-{id}"))
        );
        assert!(!one.contains("abf-editorial-orbit") && !two.contains("abf-editorial-linen"));
        assert!(!one.contains(" abf-narrative-system"), "preview profile must not enable separate system panels");
        assert!(!one.contains(" abf-wide-opener-stage"), "ordinary body art must not opt into the wide landscape opener");
        assert!(!one.contains("abf-travel-neighbors") && !one.contains("abf-travel-signature"), "untagged chapters must not acquire travel stops");
        assert!(!one.contains("abf-gallery-index"), "uncaptioned single-body preview has no picture catalog");
        assert_eq!(one.matches("<div class=\"abf-margin-pair\">").count(), if id == "margin-annotation" { 1 } else { 0 });
        assert_eq!(one.contains("<figcaption class=\"abf-caption-companion\"><span class=\"abf-author-figure-caption\">作者题注仅用于观察曲线。</span><br/><small>"), id == "double-caption");
        let own_rule = match id {
            "centered-gate" => Some(".abf-candidate-centered-gate > .abf-verse"),
            "exercise-workbook" => Some(".abf-candidate-exercise-workbook > .abf-exercise"),
            "layered-outline" => Some(".abf-candidate-layered-outline > .abf-h3"),
            "ledger-letters" => Some(".abf-candidate-ledger-letters > .abf-dialogue"),
            "procedure-card" => Some(".abf-candidate-procedure-card > .abf-sidebar"),
            "suspense-silence" => Some(".abf-candidate-suspense-silence > .abf-separator"),
            "anthology-divider" => Some(".abf-candidate-anthology-divider > .abf-verse"),
            "compact-reference" => Some(".abf-candidate-compact-reference .abf-footnote-num"),
            "biography-timeline" => Some(".abf-candidate-biography-timeline > .abf-h2"),
            "lesson-sidebar" => Some(".abf-candidate-lesson-sidebar > .abf-sidebar"),
            "interface-rail" => Some(".abf-chapter.abf-candidate-interface-rail > .abf-narrative-system"),
            "illustrated-serial" => Some(".abf-chapter.abf-candidate-illustrated-serial > .abf-editorial-figure"),
            "editorial-spread" => Some("column-count:2; column-gap:2.3em"),
            "margin-index" => Some("width:calc(50% - .65em); vertical-align:top"),
            "wuxia-scroll" => Some(".abf-candidate-wuxia-scroll > .abf-dialogue + .abf-dialogue"),
            "vignette-sections" => Some(".abf-candidate-vignette-sections > .abf-h2 + .abf-paragraph"),
            "evidence-plates" => Some("grid-template-columns:minmax(0, 3fr) minmax(0, 2fr)"),
            "diary-dateline" => Some("width:fit-content; max-width:100%"),
            "casebrief" => Some(".abf-case-prompt:has(+ .abf-case-critique)"),
            "article-abstract" => Some(".abf-candidate-article-abstract > .abf-authored-abstract"),
            "manuscript-frame" => Some("grid-template-columns:7em minmax(0,1fr)"),
            "specimen-catalog" => Some(".abf-editorial-figure:has(+ .abf-specimen-label)"),
            "notebook-fragments" => Some(".abf-candidate-notebook-fragments > aside.abf-sidebar:nth-of-type(even)"),
            "clue-dossier" => Some(".abf-candidate-clue-dossier > .abf-dossier-clue"),
            "monograph-handbook" => Some(".abf-h3:has(+ .abf-handbook-checkpoint)"),
            "alternating-plate" => Some("figure.abf-editorial-figure:nth-of-type(even)"),
            "still-between" => Some(".abf-separator:has(+ figure.abf-scene-plate)"),
            "portrait-essay" => Some(".abf-candidate-portrait-essay > .abf-portrait-voice"),
            "inline-story" => Some("figure.abf-editorial-figure:has(+ p.abf-paragraph)"),
            "crest-saga" => Some(".abf-candidate-crest-saga > p.abf-crest-verse:lang(zh)"),
            "fullbleed-proof" => Some("figure.abf-wide-opener-stage > figcaption"),
            "double-caption" => Some("figcaption.abf-caption-companion > .abf-author-figure-caption"),
            "margin-annotation" => Some(".abf-margin-pair > aside.abf-sidebar"),
            "travel-itinerary" => Some(".abf-candidate-travel-itinerary > aside.abf-travel-signature"),
            "gallery-cards" => Some(".abf-candidate-gallery-cards .abf-gallery-index"),
            "photographic-essay" => Some(".abf-chapter.abf-candidate-photographic-essay"),
            _ => None,
        };
        if let Some(own_rule) = own_rule {
            let css = String::from_utf8(extract(&path, "OEBPS/style.css")).unwrap();
            assert!(css.contains(own_rule), "{id}: missing native role rule {own_rule}");
        }
        assert!(
            one.contains("id=\"fn-ch0-1\"") && one.contains("保存脚注内容。"),
            "{one}"
        );
        if matches!(id, "illustration-lead" | "illustrated-serial" | "editorial-spread" | "evidence-plates" | "specimen-catalog" | "alternating-plate" | "still-between" | "inline-story" | "fullbleed-proof" | "double-caption" | "travel-itinerary" | "gallery-cards" | "photographic-essay") {
            assert!(one.find("日光照在码头上。").unwrap() < one.find("<figure").unwrap());
            assert!(
                one.contains("alt=\"镂空浪纹\"") && one.contains("53.101.50"),
                "{one}"
            );
            assert_eq!(extract(&path,"OEBPS/images/figure-931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f.jpg"),
                fs::read(f.0.join("met-70033.jpg")).unwrap());
        } else {
            assert!(!one.contains("<figure"));
        }
        assert!(!f.run(&build).status.success());
        assert_eq!(fs::read(path).unwrap(), before);
    }
    assert_eq!(fs::read_to_string(f.0.join("sample.md")).unwrap(), CONTENT);
    fs::write(f.0.join("sample.md"), format!("{CONTENT}\n")).unwrap();
    assert!(!f
        .run(&[
            "build",
            "sample.md",
            "--recipe",
            "edition.json",
            "--layout-profile",
            "folio-quiet",
            "--out",
            "stale.epub"
        ])
        .status
        .success());
    assert!(!f.0.join("stale.epub").exists());
}
