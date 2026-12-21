#![cfg(windows)]
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const FROST: &[u8] = include_bytes!("../examples/premium-whole-books/frost-register.md");
const ANCHOR: &str =
    "余将空窗半启，使糨糊慢干。午后见扇背隐有水纹，并非河流，乃叠纸年久所留下的光。此纹无须描浓。";
const EDITION: &str = "样稿 v1.0；三卷原文及诗句均为原创，注释可成对移除。";
const RIGHTS: &str = "原创虚构样稿；馆藏图版另列来源。";
const PLATE: &str =
    "OEBPS/images/figure-931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f.jpg";

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let d = std::env::temp_dir().join(format!("abf-whole-cli-{}-{nonce}", std::process::id()));
        fs::create_dir(&d).unwrap();
        fs::write(d.join("frost.md"), FROST).unwrap();
        let original = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/premium-open-art/met-70033-original.jpg");
        fs::copy(original, d.join("met.jpg")).unwrap();
        Self(d)
    }
    fn launch(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .arg("whole-book")
            .args(args)
            .output()
            .unwrap()
    }
    fn good(&self, args: &[&str]) -> Value {
        let output = self.launch(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
    fn write(&self, name: &str, data: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(data).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn zip(epub: &Path, entry: &str) -> Vec<u8> {
    let result = Command::new("tar.exe")
        .arg("-xOf")
        .arg(epub)
        .arg(entry)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}
fn text(epub: &Path, entry: &str) -> String {
    String::from_utf8(zip(epub, entry)).unwrap()
}


#[test]
fn compact_waves_changes_only_the_reviewed_on_page_credit() {
    let f = Fixture::new();
    let map = f.good(&["plan", "frost.md", "--anchor-chapter", "ch000"]);
    let digest = &map["manuscript_blake3"];
    let anchor = map["figure_anchors"]["entries"].as_array().unwrap().iter()
        .find(|x| x["excerpt"].as_str().is_some_and(|line| line.starts_with("余将空窗半启"))).unwrap();
    let manifest = json!({
        "source":{"schema_version":1,"manuscript_blake3":digest,"title":"薄霜簿","subtitle":null,"rights":null,"language":"zh-CN"},
        "profile_id":"double-caption",
        "options":{"cover_page":false,"half_title":true,"notes":"chapter_notes","rear_rights":false,"edition_note":null}
    });
    let mut compact = manifest.clone();
    compact["figure_credit_display"] = json!("compact-waves");
    let figure = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"met-70033","image":"met.jpg",
       "placements":[{"chapter_id":"ch000","block_index":anchor["block_index"],"block_fingerprint":anchor["block_fingerprint"],
       "alt":"纸面线条","caption":{"text":"保留作者原始题注 & 原词。"}}]});
    f.write("default.json", &manifest);
    f.write("compact.json", &compact);
    f.write("figures.json", &figure);

    let plan = f.good(&["plan", "frost.md", "--manifest", "compact.json", "--figures", "figures.json"]);
    let expected = json!({"mode":"compact-waves","asset_key":"met-70033","full_credit":"text/figure-credits.xhtml"});
    assert_eq!(plan["figure_credit_display"], expected);
    let full_plan = f.good(&["plan", "frost.md", "--manifest", "default.json", "--figures", "figures.json"]);
    assert!(full_plan.get("figure_credit_display").is_none());
    for (recipe, output) in [("default.json","full.epub"),("default.json","repeat.epub"),("compact.json","compact.epub")] {
        let receipt = f.good(&["build", "frost.md", "--manifest", recipe, "--figures", "figures.json", "--out", output]);
        if recipe == "compact.json" {
            assert_eq!(receipt["figure_credit_display"], expected);
        } else {
            assert!(receipt.get("figure_credit_display").is_none());
        }
    }
    let full = f.0.join("full.epub");
    let short = f.0.join("compact.epub");
    assert_eq!(fs::read(&full).unwrap(), fs::read(f.0.join("repeat.epub")).unwrap());
    for path in ["OEBPS/nav.xhtml", "OEBPS/content.opf", "OEBPS/style.css", "OEBPS/text/figure-credits.xhtml", PLATE] {
        assert_eq!(zip(&full, path), zip(&short, path), "{path}");
    }
    let expanded = "Stencil with Pattern of Waves · The Metropolitan Museum of Art, 53.101.50 · Gift of Clarence McKenzie Lewis, 1953 · CC0 1.0";
    let brief = "The Metropolitan Museum of Art · 53.101.50 · CC0 1.0";
    let chapter = "OEBPS/text/chapter-000.xhtml";
    let full_text = text(&full, chapter);
    let brief_text = text(&short, chapter);
    assert!(full_text.contains(&format!("<small>{expanded}</small>")));
    assert!(brief_text.contains(&format!("<small>{brief}</small>")));
    assert_eq!(full_text.replace(expanded, brief), brief_text);
    assert!(text(&short, "OEBPS/text/figure-credits.xhtml").contains(expanded));

    compact["profile_id"] = json!("specimen-catalog");
    f.write("wrong-profile.json", &compact);
    let wrong = f.launch(&["build","frost.md","--manifest","wrong-profile.json","--figures","figures.json","--out","wrong.epub"]);
    let absent = f.launch(&["build","frost.md","--manifest","compact.json","--out","missing.epub"]);
    compact["profile_id"] = json!("double-caption");
    compact["figure_credit_display"] = json!(true);
    f.write("wrong-value.json", &compact);
    let invalid = f.launch(&["build","frost.md","--manifest","wrong-value.json","--figures","figures.json","--out","bad.epub"]);
    assert!(!wrong.status.success() && !absent.status.success() && !invalid.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("compact-waves requires"));
    assert!(String::from_utf8_lossy(&absent.stderr).contains("compact-waves requires"));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("figure_credit_display"));
    for output in ["wrong.epub", "missing.epub", "bad.epub"] {
        assert!(!f.0.join(output).exists());
    }
}

#[test]
fn frost_uses_the_real_whole_book_spine_and_literal_roles_with_exact_selected_art() {
    let f = Fixture::new();
    let map = f.good(&["plan", "frost.md", "--anchor-chapter", "ch000"]);
    assert_eq!(map["chapters"].as_array().unwrap().len(), 3);
    let digest = &map["manuscript_blake3"];
    let anchor = map["figure_anchors"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| {
            x["excerpt"]
                .as_str()
                .is_some_and(|line| line.starts_with("余将空窗半启"))
        })
        .unwrap();
    assert_eq!(digest, &abf_ir::content_fingerprint(FROST));
    let request = json!({
        "source":{"schema_version":1,"manuscript_blake3":digest,"title":"薄霜簿","subtitle":"三卷杂记","rights":RIGHTS,"language":"zh-CN"},
        "profile_id":"illustration-lead",
        "options":{"cover_page":true,"half_title":true,"notes":"book_endnotes","rear_rights":true,"edition_note":EDITION}
    });
    f.write("whole.json", &request);
    let figure = json!({"schema_version":1,"source_fingerprint_blake3":digest,"asset_key":"met-70033","image":"met.jpg",
       "placements":[{"chapter_id":"ch000","block_index":anchor["block_index"],"block_fingerprint":anchor["block_fingerprint"],
       "alt":"日本十九世纪纸制波纹模板，弧形浪纹交错重复。","caption":{"text":"波纹模板。仅作历史纹样对照。"}}]});
    f.write("figures.json", &figure);
    let plan = f.good(&[
        "plan",
        "frost.md",
        "--manifest",
        "whole.json",
        "--figures",
        "figures.json",
    ]);
    assert_eq!(plan["status"], "plan");
    assert_eq!(plan["metadata"]["title"], "薄霜簿");
    assert_eq!(plan["cover_method"], "local_typographic");
    assert!(!plan["metadata"].as_object().unwrap().contains_key("isbn"));
    assert!(!plan["metadata"]
        .as_object()
        .unwrap()
        .contains_key("publisher"));
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4);

    let build = [
        "build",
        "frost.md",
        "--manifest",
        "whole.json",
        "--figures",
        "figures.json",
        "--out",
        "frost.epub",
    ];
    let result = f.good(&build);
    assert_eq!(result["status"], "built_preview");
    assert_eq!(result["publication_approved"], false);
    let out = f.0.join("frost.epub");
    let bytes = fs::read(&out).unwrap();
    assert_eq!(result["bytes"], bytes.len());
    let opf = text(&out, "OEBPS/content.opf");
    let ordered = [
        r#"idref="ch0""#,
        r#"idref="ch1""#,
        r#"idref="ch2""#,
        r#"idref="nav""#,
        r#"idref="ch3""#,
    ];
    let offsets = ordered.map(|entry| opf.find(entry).unwrap());
    assert!(offsets.windows(2).all(|pair| pair[0] < pair[1]), "{opf}");
    assert_eq!(opf.matches(r#"idref="nav""#).count(), 1);
    assert!(
        opf.contains("image/jpeg")
            && opf.contains("薄霜簿")
            && !opf.contains("urn:isbn:")
            && !opf.contains("<dc:publisher>")
    );
    assert!(text(&out, "OEBPS/images/cover.svg").contains("薄霜簿"));
    assert!(text(&out, "OEBPS/text/cover.xhtml").contains("../images/cover.svg"));
    let half = text(&out, "OEBPS/text/half-title.xhtml");
    assert!(half.contains("薄霜簿") && !half.contains("三卷杂记"));
    let title = text(&out, "OEBPS/text/titlepage.xhtml");
    assert!(title.contains("薄霜簿") && title.contains("三卷杂记"));
    let nav = text(&out, "OEBPS/nav.xhtml");
    for member in [
        "text/chapter-000.xhtml",
        "text/chapter-001.xhtml",
        "text/chapter-002.xhtml",
        "text/endnotes.xhtml",
        "text/rights.xhtml",
        "text/figure-credits.xhtml",
        "text/edition.xhtml",
    ] {
        assert!(nav.contains(member), "{member} missing from {nav}");
    }
    let ch0 = text(&out, "OEBPS/text/chapter-000.xhtml");
    assert!(ch0.find(ANCHOR).unwrap() < ch0.find("<figure").unwrap());
    assert!(ch0.contains("仅作历史纹样对照。"));
    assert_eq!(zip(&out, PLATE), fs::read(f.0.join("met.jpg")).unwrap());
    let ch1 = text(&out, "OEBPS/text/chapter-001.xhtml");
    assert!(
        ch1.contains("abf-verse") && ch1.contains("霜薄收桥影，") && ch1.contains("不刻是来春。")
    );
    assert!(ch1.contains("endnotes.xhtml#fn-ch1-1"));
    let notes = text(&out, "OEBPS/text/endnotes.xhtml");
    assert!(notes.contains("chapter-001.xhtml#ref-ch1-1") && notes.contains("冻痕"));
    assert!(text(&out, "OEBPS/text/rights.xhtml").contains(RIGHTS));
    assert!(text(&out, "OEBPS/text/figure-credits.xhtml").contains("53.101.50"));
    assert!(text(&out, "OEBPS/text/edition.xhtml").contains(EDITION));

    assert!(!f.launch(&build).status.success());
    assert_eq!(fs::read(&out).unwrap(), bytes);
    assert!(!f
        .launch(&[
            "build",
            "frost.md",
            "--manifest",
            "whole.json",
            "--out",
            "missing-plate.epub"
        ])
        .status
        .success());
    let mut stale = request.clone();
    stale["source"]["manuscript_blake3"] = json!("stale");
    f.write("stale.json", &stale);
    assert!(!f
        .launch(&[
            "build",
            "frost.md",
            "--manifest",
            "stale.json",
            "--out",
            "stale.epub"
        ])
        .status
        .success());
    let mut invented = request.clone();
    invented["source"]["isbn"] = json!("not-authorized");
    f.write("invented.json", &invented);
    assert!(!f
        .launch(&["plan", "frost.md", "--manifest", "invented.json"])
        .status
        .success());
    assert!(!f.0.join("missing-plate.epub").exists() && !f.0.join("stale.epub").exists());
    assert_eq!(fs::read(f.0.join("frost.md")).unwrap(), FROST);

    let baseline = |manifest: &str, name: &str| f.good(&["build", "frost.md", "--manifest", manifest,
        "--figures", "figures.json", "--out", name]);
    let mut classical = request.clone();
    classical["profile_id"] = json!("folio-quiet");
    f.write("folio.json", &classical);
    baseline("folio.json", "folio.epub");
    let chapter_map = map["chapters"].as_array().unwrap();
    let (source, _) = abf_ingest::decode(FROST);
    let (parsed, _) = abf_ingest::structure::reconstruct_with_meta(&source, abf_ir::BookMeta::default());
    let (block_index, stanza) = parsed.chapters[1].blocks.iter().enumerate().find(|(_, b)| b.kind == abf_ir::BlockKind::Verse).unwrap();
    classical["classical_chapters"] = json!({"schema_version": 1, "manuscript_blake3": digest,
        "chapters": [
            {"chapter_id":chapter_map[2]["chapter_id"],"expected_title":chapter_map[2]["title"],"opening":"return"},
            {"chapter_id":chapter_map[0]["chapter_id"],"expected_title":chapter_map[0]["title"],"opening":"threshold"},
            {"chapter_id":chapter_map[1]["chapter_id"],"expected_title":chapter_map[1]["title"],"opening":"record",
                "stanza":{"block_index":block_index,"text_blake3":abf_ir::text_fingerprint(&stanza.text)}}
        ]});
    f.write("classical.json", &classical);
    let report = baseline("classical.json", "classical.epub");
    assert_eq!(report["classical_chapters"]["selected_chapters"], 3);
    assert_eq!(report["classical_chapters"]["selected_stanzas"], 1);
    let before = f.0.join("folio.epub");
    let after = f.0.join("classical.epub");
    for (i, role) in ["threshold", "record", "return"].into_iter().enumerate() {
        let path = format!("OEBPS/text/chapter-{i:03}.xhtml");
        let rendered = text(&after, &path);
        let role = format!(" abf-classical-{role}");
        assert_eq!(rendered.matches(&role).count(), 1);
        assert_eq!(rendered.matches(" abf-classical-stanza").count(), usize::from(i == 1));
        assert_eq!(rendered.replace(&role, "").replace(" abf-classical-stanza", ""), text(&before, &path));
    }
    for path in ["OEBPS/content.opf", "OEBPS/nav.xhtml", "OEBPS/text/endnotes.xhtml", "OEBPS/images/cover.svg", PLATE] {
        assert_eq!(zip(&before, path), zip(&after, path), "changed {path}");
    }
    classical["classical_chapters"]["manuscript_blake3"] = json!("stale");
    f.write("classical-stale.json", &classical);
    let stale = f.launch(&["build", "frost.md", "--manifest", "classical-stale.json", "--out", "classical-stale.epub"]);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("does not match this manuscript version"));
    assert!(!f.0.join("classical-stale.epub").exists());
}


#[test]
fn explicit_atx_hierarchy_keeps_subsections_and_notes() {
    let f = Fixture::new();
    let src = "# First\n\nBefore the subsection.[^1]\n\n## Subsection\n\nAfter the heading.[^1]\n\n[^1]: First definition.\n\n# Second\n\nSecond reference.[^1]\n\n[^1]: Second definition.\n";
    fs::write(f.0.join("atx.md"), src).unwrap();
    let mut recipe = json!({
        "source":{"schema_version":1,"manuscript_blake3":abf_ir::content_fingerprint(src.as_bytes()),
            "title":"Heading hierarchy","subtitle":null,"rights":null,"language":"en"},
        "profile_id":"folio-quiet",
        "options":{"cover_page":false,"half_title":false,"notes":"chapter_notes","rear_rights":false,"edition_note":null}
    });
    f.write("atx.json", &recipe);
    let legacy = f.good(&["plan","atx.md","--manifest","atx.json"]);
    assert_eq!(legacy["chapters"].as_array().unwrap().len(), 3);
    recipe["heading_policy"] = json!("markdown_atx_hierarchy");
    f.write("atx.json", &recipe);
    let plan = f.good(&["plan","atx.md","--manifest","atx.json"]);
    assert_eq!(plan["heading_policy"], "markdown_atx_hierarchy");
    assert_eq!(plan["chapters"].as_array().unwrap().len(), 2);
    let b = f.good(&["build","atx.md","--manifest","atx.json","--out","two.epub"]);
    assert_eq!(b["publication_approved"], false);
    let epub = f.0.join("two.epub");
    let first = text(&epub, "OEBPS/text/chapter-000.xhtml");
    let second = text(&epub, "OEBPS/text/chapter-001.xhtml");
    assert!(first.contains(">Subsection</h2>"));
    assert_eq!(first.matches("href=\"#fn-ch0-1\"").count(), 2);
    assert!(first.contains("href=\"#ref-ch0-1\"") && first.contains("href=\"#ref-ch0-1-2\""));
    assert!(second.contains("href=\"#fn-ch1-1\"") && second.contains("Second definition."));
    assert!(!text(&epub, "OEBPS/content.opf").contains("text/chapter-002.xhtml"));
    for flag in ["--figures", "--openers"] {
        let rejected = f.launch(&[
            "build", "atx.md", "--manifest", "atx.json", flag, "never-open.json",
            "--out", "unsafe.epub",
        ]);
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("anchors are bound to the heading policy"));
        assert!(!f.0.join("unsafe.epub").exists());
    }

    let fenced = format!("{src}\n~~~ markdown\n# Example\n~~~\n");
    fs::write(f.0.join("fenced.md"), &fenced).unwrap();
    recipe["source"]["manuscript_blake3"] = json!(abf_ir::content_fingerprint(fenced.as_bytes()));
    f.write("atx.json", &recipe);
    let rejected = f.launch(&["build","fenced.md","--manifest","atx.json","--out","never.epub"]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("fenced"));
    assert!(!f.0.join("never.epub").exists());
}


#[test]
fn explicit_public_edition_history_is_one_source_bound_reader_leaf() {
    let f = Fixture::new();
    let digest = f.good(&["plan", "frost.md"])["manuscript_blake3"].clone();
    let mut recipe = json!({
        "source":{"schema_version":1,"manuscript_blake3":digest,
            "title":"History witness","subtitle":null,"rights":"Author rights.","language":"en"},
        "profile_id":"folio-quiet",
        "options":{"cover_page":false,"half_title":true,"notes":"chapter_notes","rear_rights":true,
            "edition_note":"Author colophon."}
    });
    f.write("history.json", &recipe);
    f.good(&["build","frost.md","--manifest","history.json","--out","baseline.epub"]);
    recipe["public_edition_history"] = json!([
        {"id":"second-print", "public":true, "title":"Public second edition", "date":"2024-02-29", "note":"Literal <note> & correction."},
        {"id":"first-print", "public":true, "title":"Earlier edition without known date"}
    ]);
    f.write("history.json", &recipe);
    let plan = f.good(&["plan","frost.md","--manifest","history.json"]);
    assert_eq!(plan["public_edition_history"]["entry_ids"], json!(["second-print","first-print"]));
    f.good(&["build","frost.md","--manifest","history.json","--out","history.epub"]);
    let baseline = f.0.join("baseline.epub");
    let output = f.0.join("history.epub");
    for leaf in ["chapter-000.xhtml","rights.xhtml","edition.xhtml","titlepage.xhtml"] {
        let path = format!("OEBPS/text/{leaf}");
        assert_eq!(zip(&baseline, &path), zip(&output, &path));
    }
    let nav = text(&output,"OEBPS/nav.xhtml");
    assert_eq!(nav.matches("text/edition-history.xhtml").count(),1);
    assert!(!text(&baseline,"OEBPS/content.opf").contains("edition-history.xhtml"));
    assert_eq!(text(&output,"OEBPS/content.opf").matches("edition-history.xhtml").count(),1);
    let leaf = text(&output,"OEBPS/text/edition-history.xhtml");
    assert!(leaf.contains("<h1>Edition history</h1><ol>"));
    assert!(leaf.find("edition-second-print").unwrap() < leaf.find("edition-first-print").unwrap());
    assert_eq!(leaf.matches("<time ").count(),1);
    assert!(leaf.contains("datetime=\"2024-02-29\""));
    assert!(leaf.contains("Literal &lt;note&gt; &amp; correction."));
    let digest = recipe["source"]["manuscript_blake3"].clone();
    for (i, (pointer,bad)) in [
        ("/source/manuscript_blake3",json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")),
        ("/public_edition_history/0/date",json!("2023-02-29")),
        ("/public_edition_history/0/public",json!(false)),
        ("/public_edition_history/0/id",json!("first-print")),
    ].into_iter().enumerate() {
        let mut invalid = recipe.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        f.write("bad.json",&invalid);
        let out = format!("rejected-{i}.epub");
        assert!(!f.launch(&["build","frost.md","--manifest","bad.json","--out",&out]).status.success());
        assert!(!f.0.join(&out).exists());
    }
    assert_eq!(recipe["source"]["manuscript_blake3"],digest);
    let old = fs::read(&output).unwrap();
    assert!(!f.launch(&["build","frost.md","--manifest","history.json","--out","history.epub"]).status.success());
    assert_eq!(fs::read(output).unwrap(),old);
}


#[test]
fn ribbon_reading_width_keeps_one_authored_turn_and_note_without_changing_the_others() {
    let f = Fixture::new();
    let source = "# Act\n\nTalk.\n\nMei: Is it here?\nLin: I wrote it all out and left it under the lamp.[^1]\nMei: Then put out the light.\n\nA separate ordinary paragraph.\n\n[^1]: Kept note.\n";
    fs::write(f.0.join("ribbon.md"), source).unwrap();
    let mut recipe = json!({
        "source":{"schema_version":1,"manuscript_blake3":abf_ir::content_fingerprint(source.as_bytes()),
            "title":"Ribbon witness","subtitle":null,"rights":null,"language":"en"},
        "profile_id":"ribbon-romance",
        "options":{"cover_page":false,"half_title":false,"notes":"chapter_notes","rear_rights":false,"edition_note":null}
    });
    f.write("ribbon.json", &recipe);
    let lookup = f.good(&["plan", "ribbon.md", "--manifest", "ribbon.json", "--anchor-chapter", "ch000"]);
    let anchors = lookup["dialogue_anchors"]["entries"].as_array().unwrap();
    assert_eq!(anchors.len(), 3);
    let selected = anchors.iter().find(|entry| entry["excerpt"].as_str().unwrap().starts_with("Lin:")).unwrap();
    f.good(&["build", "ribbon.md", "--manifest", "ribbon.json", "--out", "ribbon-default.epub"]);
    recipe["dialogue_reading_turns"] = json!([{
        "chapter_id":"ch000","block_index":selected["block_index"],"block_fingerprint":selected["block_fingerprint"]
    }]);
    f.write("ribbon.json", &recipe);
    let plan = f.good(&["plan", "ribbon.md", "--manifest", "ribbon.json"]);
    assert_eq!(plan["dialogue_reading_turns"]["selected"], 1);
    f.good(&["build", "ribbon.md", "--manifest", "ribbon.json", "--out", "ribbon-selected.epub"]);
    let entry = "OEBPS/text/chapter-000.xhtml";
    let before = text(&f.0.join("ribbon-default.epub"), entry);
    let after = text(&f.0.join("ribbon-selected.epub"), entry);
    assert_eq!(after.matches(" abf-dialogue-reading-width").count(), 1);
    assert_eq!(after.replace(" abf-dialogue-reading-width", ""), before);
    assert!(after.contains("abf-dialogue-reading-width\">Lin:"));
    assert!(after.contains("href=\"#fn-ch0-1\"") && after.contains("href=\"#ref-ch0-1\""));
    for (i, (path, bad)) in [
        ("/profile_id", json!("manuscript-frame")),
        ("/dialogue_reading_turns/0/block_fingerprint", json!("invalid")),
        ("/dialogue_reading_turns/0/block_index", json!(0)),
    ].into_iter().enumerate() {
        let mut invalid = recipe.clone();
        *invalid.pointer_mut(path).unwrap() = bad;
        f.write("bad-dialogue.json", &invalid);
        let out = format!("bad-dialogue-{i}.epub");
        assert!(!f.launch(&["build", "ribbon.md", "--manifest", "bad-dialogue.json", "--out", &out]).status.success());
        assert!(!f.0.join(&out).exists());
    }
}
