use std::{fs, path::PathBuf, process::Command};
use serde_json::{json, Value};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        for name in ["Bookfile.toml", ".abf-distribution.json", "lineage.json"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn identifier_report_checks_equivalence_catalog_owner_and_explicit_edition_only() {
    let path = std::env::temp_dir().join(format!("abf-isbn-identifier-cli-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let demo = Project(path);
    fs::write(demo.0.join("Bookfile.toml"), "[book]\ntitle='Synthetic'\n").unwrap();
    let data = json!({"products":{
        "DEMO-EPUB":{"sku":"DEMO-EPUB","edition_id":"trial","format":"epub","isbn":"9780306406157",
            "offers":{"kdp":{"price":{"currency":"USD","minor":937},"status":"planned"}}},
        "DEMO-PAPER":{"sku":"DEMO-PAPER","edition_id":"trial","format":"paperback","isbn":"9780804429573"},
        "DEMO-PDF":{"sku":"DEMO-PDF","edition_id":"unknown","format":"pdf","isbn":null}
    }});
    let catalog = serde_json::to_vec(&data).unwrap();
    fs::write(demo.0.join(".abf-distribution.json"), &catalog).unwrap();
    let graph = json!({"editions":{
        "first":{"id":"first","title":"Synthetic first","kind":"first","parent":null,"snapshot":"snapshot-a"},
        "trial":{"id":"trial","title":"Synthetic revised","kind":"revised","parent":"first","snapshot":"snapshot-b"}
    }});
    let lineage = serde_json::to_vec(&graph).unwrap();
    fs::write(demo.0.join("lineage.json"), &lineage).unwrap();
    let run = |sku: &str, args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&demo.0)
            .args(["distribution", ".", "identifiers", sku]).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("937"));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("snapshot-b"));
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let matched = run("DEMO-EPUB", &["--candidate", "0-306-40615-2", "--lineage", "lineage.json"]);
    let report = &matched["local_catalog"];
    assert!(report.get("artifact_isbn").is_none());
    assert_eq!(report["recorded_isbn13"], "9780306406157");
    assert_eq!(report["candidate"]["entered_as"], "isbn10");
    assert_eq!(report["candidate"]["comparison"]["status"], "matches_selected_sku");
    assert_eq!(report["edition_link"], json!({"status":"linked","kind":"revised","parent":"first"}));
    assert_eq!(report["publication_approved"], false);
    let misplaced = run("DEMO-EPUB", &["--candidate", "0-8044-2957-X"]);
    assert_eq!(misplaced["local_catalog"]["candidate"]["comparison"]["sku"], "DEMO-PAPER");
    assert_eq!(misplaced["local_catalog"]["edition_link"]["status"], "not_checked");
    let invalid = run("DEMO-PDF", &["--lineage", "lineage.json", "--candidate", "9780306406158"]);
    assert_eq!(invalid["local_catalog"]["candidate"]["status"], "invalid_format_or_checksum");
    assert_eq!(invalid["local_catalog"]["edition_link"]["status"], "missing_from_selected_lineage");
    assert_eq!(fs::read(demo.0.join(".abf-distribution.json")).unwrap(), catalog);
    assert_eq!(fs::read(demo.0.join("lineage.json")).unwrap(), lineage);
    assert_eq!(fs::read_dir(&demo.0).unwrap().count(), 3);
}

#[cfg(windows)]
#[test]
fn actual_same_title_epub_isbn_does_not_silently_match_another_sku() {
    use std::time::{SystemTime,UNIX_EPOCH};
    let path = std::env::temp_dir().join(format!("abf-isbn-actual-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&path).unwrap();
    let demo = Project(path);
    fs::write(demo.0.join("Bookfile.toml"), "[book]\ntitle='Same title'\n").unwrap();
    let original = serde_json::to_vec(&json!({"products":{
        "EDITION-ONE":{"sku":"EDITION-ONE","edition_id":"one","format":"epub","isbn":"9780306406157"},
        "EDITION-TWO":{"sku":"EDITION-TWO","edition_id":"two","format":"epub","isbn":"9780804429573"},
        "PAPER":{"sku":"PAPER","edition_id":"two","format":"paperback","isbn":null}
    }})).unwrap();
    let records=demo.0.join(".abf-distribution.json");
    fs::write(&records,&original).unwrap();
    let fixtures=[
        ("one.epub",Some("9780306406157"),"First authored edition"),
        ("two.epub",Some("9780804429573"),"Second authored edition"),
        ("uuid-only.epub",None,"No explicitly registered identifier"),
        ("invalid.epub",Some("9780306406158"),"Bad checksum is not a missing identifier"),
    ];
    for (leaf, isbn, text) in fixtures {
        let mut book=abf_ir::Book::new(abf_ir::BookMeta {title:"Same title".into(), isbn:isbn.map(str::to_owned),
            language:Some("en".into()), ..Default::default()});
        let mut chapter=abf_ir::Chapter::new("begin","Open");
        chapter.push(abf_ir::Block::paragraph(text));
        book.push(chapter);
        abf_export::EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en")
            .export(&book,None,&demo.0.join(leaf)).unwrap();
    }
    let get = |sku:&str,epub:&str| {
        let result=Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&demo.0)
            .args(["distribution",".","identifiers",sku,"--epub",epub]).output().unwrap();
        assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["local_catalog"]["publication_approved"],false);
        report["local_catalog"]["artifact_isbn"].clone()
    };
    let sources=fixtures.map(|(leaf,_,_)| {
        let path=demo.0.join(leaf);
        (path.clone(),fs::read(&path).unwrap(),fs::metadata(path).unwrap().modified().unwrap())
    });
    let a = get("EDITION-ONE","one.epub");
    assert_eq!(a["comparison"]["status"],"matches_selected_sku");
    assert_eq!(a["epub_blake3"],abf_ir::content_fingerprint(&sources[0].1));
    let b = get("EDITION-ONE","two.epub");
    assert_eq!(b["comparison"]["status"],"recorded_under_other_sku");
    assert_eq!(b["comparison"]["sku"],"EDITION-TWO");
    assert_eq!(b["basis"],"direct_dc_identifier_urn_isbn");
    assert_eq!(get("EDITION-ONE","uuid-only.epub")["status"],"missing_explicit_isbn");
    assert_eq!(get("EDITION-ONE","invalid.epub")["status"],"invalid_format_or_checksum");
    assert_eq!(get("PAPER","not-even-opened.epub"),json!({
        "status":"sku_format_mismatch","selected_artifact":"epub","artifact_read":false}));
    assert_eq!(fs::read(&records).unwrap(),original);
    for (path, bytes, written) in &sources {
        assert_eq!(fs::read(path).unwrap(),*bytes);
        assert_eq!(fs::metadata(path).unwrap().modified().unwrap(),*written);
    }
    assert_eq!(fs::read_dir(&demo.0).unwrap().count(),6);
    for (path,_,_) in &sources { fs::remove_file(path).unwrap(); }
}
