use std::{fs, path::PathBuf, process::Command};
use abf_export::{AnnotationPlacement, EpubExporter};
use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for file in ["local.epub", "observed.json", "legacy.md", "endnotes.epub"] { let _ = fs::remove_file(self.0.join(file)); }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn package_mode_audits_real_export_and_leaves_legacy_preset_workflow() {
    let root = std::env::temp_dir().join(format!("abf-package-a11y-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    let root = &fixture.0;
    let mut book = Book::new(BookMeta { title:"Synthetic audit".into(), language:Some("en-GB".into()), ..Default::default() });
    let mut ch = Chapter::new("intro", "First section");
    ch.push(Block::paragraph("A visible authored paragraph.[^1] Same note again.[^1]"));
    ch.push(Block { kind: BlockKind::Quote, ..Block::paragraph("A quoted source with note.[^1]") });
    ch.push(Block::paragraph("Ordinary after quotation."));
    ch.push(Block::paragraph("[^1]: A synthetic note."));
    book.push(ch);
    let epub = root.join("local.epub");
    EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en-GB")
        .export(&book, None, &epub).unwrap();
    let before = fs::read(&epub).unwrap();
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root)
        .args(["a11y", "local.epub"]).args(args).output().unwrap();
    let result = run(&["--package","--out","observed.json"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let report_bytes = fs::read(root.join("observed.json")).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&report_bytes).unwrap();
    assert_eq!(report["publication_approved"], false);
    assert_eq!(report["package_language_present"], true);
    assert_eq!(report["documents_with_language"], 1);
    assert_eq!(report["scoped_language_declarations"], 0);
    assert_eq!(report["scoped_language_conflict_advisories"], 0);
    assert_eq!(report["documents_with_title"], 1);
    assert_eq!(report["heading_level_jump_advisories"], 0);
    assert_eq!(report["duplicate_main_advisories"], 0);
    assert_eq!(report["native_tables_checked"], 0);
    assert_eq!(report["table_header_reference_advisories"], 0);
    assert_eq!(report["explicitly_hidden_images"], 0);
    assert_eq!(report["valid_bodymatter_targets"], 1);
    assert_eq!(report["toc_links_checked"], 1);
    assert_eq!(report["broken_targets"], 0);
    assert_eq!(report["noterefs_checked"], 3);
    assert_eq!(report["noterefs_resolved_to_notes"], 3);
    assert_eq!(report["noteref_target_advisories"], 0);
    assert_eq!(report["note_backlinks_checked"], 3);
    assert_eq!(report["note_backlinks_reciprocal"], 3);
    assert_eq!(report["note_backlink_advisories"], 0);

    EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en-GB")
        .export_with_annotations(&book, None, AnnotationPlacement::BookEndnotes, &root.join("endnotes.epub")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root)
        .args(["a11y","endnotes.epub","--package"]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let cross_chapter: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(cross_chapter["noterefs_checked"], 3);
    assert_eq!(cross_chapter["noterefs_resolved_to_notes"], 3);
    assert_eq!(cross_chapter["noteref_target_advisories"], 0);
    assert_eq!(cross_chapter["note_backlinks_checked"], 3);
    assert_eq!(cross_chapter["note_backlinks_reciprocal"], 3);
    assert_eq!(cross_chapter["note_backlink_advisories"], 0);

    let endnotes_path = root.join("endnotes.epub");
    let resident = fs::read(&endnotes_path).unwrap();
    let normalized = abf_ingest::epub::normalize_epub_bytes(&resident, &endnotes_path).unwrap();
    let original_chapter = &normalized.chapters[0];
    let first = original_chapter.blocks.iter().position(|b| b.kind == BlockKind::Paragraph
        && b.text == "A visible authored paragraph.[^1] Same note again.[^1]").unwrap();
    assert_eq!(original_chapter.blocks[first + 1].kind, BlockKind::Quote);
    assert_eq!(original_chapter.blocks[first + 1].text, "A quoted source with note.[^1]");
    assert_eq!(original_chapter.blocks[first + 2].kind, BlockKind::Paragraph);
    assert_eq!(original_chapter.blocks[first + 2].text, "Ordinary after quotation.");
    assert_eq!(normalized.chapters.iter().flat_map(|ch| &ch.blocks)
        .filter(|b| b.text == "[^1]: A synthetic note.").count(), 1);
    assert_eq!(fs::read(&endnotes_path).unwrap(), resident);
    assert!(!run(&["--package","--out","observed.json"]).status.success());
    assert_eq!(fs::read(root.join("observed.json")).unwrap(), report_bytes);

    let legacy = run(&["--out","legacy.md"]);
    assert!(legacy.status.success(), "{}", String::from_utf8_lossy(&legacy.stderr));
    assert!(fs::read_to_string(root.join("legacy.md")).unwrap().contains("WCAG"));
    assert_eq!(fs::read(epub).unwrap(), before);
}

#[cfg(windows)]
#[test]
fn opt_in_cli_distinguishes_a_present_png_member_from_observed_raster_structure() {
    use std::time::{SystemTime, UNIX_EPOCH};
    use serde_json::Value;
    let root=std::env::temp_dir().join(format!("abf-a11y-raster-cli-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let clean=include_bytes!("fixtures/local-raster-fixture.epub");
    let broken=include_bytes!("fixtures/local-raster-malformed-member.epub");
    let samples: [(&str, &[u8]); 2] = [("clean.epub",clean),("broken.epub",broken)];
    for (leaf,bytes) in samples { fs::write(root.join(leaf),bytes).unwrap(); }
    let times=samples.map(|(leaf,_)| fs::metadata(root.join(leaf)).unwrap().modified().unwrap());
    let run=|leaf: &str, flags: &[&str]| Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&root)
        .args(["a11y",leaf]).args(flags).output().unwrap();
    let read=|out: std::process::Output| {
        assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert!(!run("clean.epub",&["--check-raster-envelopes"]).status.success());
    let ordinary = run("clean.epub",&["--package"]);
    let legacy_bytes=ordinary.stdout.clone();
    let legacy=read(ordinary);
    assert!(legacy.get("raster_envelopes").is_none());
    assert_eq!(legacy["image_sources"]["local_members_present"],2);

    let good=read(run("clean.epub",&["--package","--check-raster-envelopes"]));
    let malformed=read(run("broken.epub",&["--package","--check-raster-envelopes"]));
    assert_eq!(good["image_sources"],malformed["image_sources"]);
    assert_eq!(good["raster_envelopes"]["unique_members_considered"],1);
    assert_eq!(good["raster_envelopes"]["supported_envelopes"],1);
    assert_eq!(good["raster_envelopes"]["malformed_or_unreadable"],0);
    assert_eq!(malformed["raster_envelopes"]["supported_envelopes"],0);
    assert_eq!(malformed["raster_envelopes"]["malformed_or_unreadable"],1);
    assert_eq!(malformed["raster_envelopes"]["findings"][0]["code"],"raster_envelope_malformed_or_unreadable_review");
    assert_eq!(malformed["raster_envelopes"]["pixel_decode_performed"],false);
    assert_eq!(malformed["publication_approved"],false);
    let report=malformed.to_string();
    for private in ["cover.png","Synthetic non-image payload only","OEBPS","broken.epub"] {
        assert!(!report.contains(private));
    }

    let mut projected=good.clone();
    projected.as_object_mut().unwrap().remove("raster_envelopes");
    assert_eq!(projected,legacy);
    assert_eq!(run("clean.epub",&["--package"]).stdout,legacy_bytes);
    let out=root.join("observed.json");
    fs::write(&out,b"existing").unwrap();
    assert!(!run("clean.epub",&["--package","--check-raster-envelopes","--out","observed.json"]).status.success());
    assert_eq!(fs::read(&out).unwrap(),b"existing");
    for (i,(leaf,bytes)) in samples.into_iter().enumerate() {
        assert_eq!(fs::read(root.join(leaf)).unwrap(),bytes);
        assert_eq!(fs::metadata(root.join(leaf)).unwrap().modified().unwrap(),times[i]);
    }
    assert_eq!(fs::read_dir(&root).unwrap().count(),3);
    eprintln!("P92 exact raster witness folder: {}",root.display());
}
