//! Staged acceptance of an authored original fixture through the actual whole-book builder.
use std::{fs, io::Read, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};
use abf_export::{figure_block_fingerprint, FigureCaption, FigurePlacement, MetFigureEdition, WholeBookEdition, WholeBookNotes, WholeBookOptions, WholeBookSource};
use abf_ir::{BlockKind, Book, BookMeta};
use crate::{build_whole_book, BuildPresentation, BuildRequest};

const FROST: &[u8] = include_bytes!("../../abf-cli/examples/premium-whole-books/frost-register.md");
const PLATE: &[u8] = include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg");
const ANCHOR: &str = "余将空窗半启，使糨糊慢干。午后见扇背隐有水纹，并非河流，乃叠纸年久所留下的光。此纹无须描浓。";

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        loop {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("abf-frost-{}-{stamp}-{seq}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot reserve test output: {e}"),
            }
        }
    }
}
impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn authored_book() -> Book {
    let manifest = WholeBookSource {
        schema_version: 1,
        manuscript_blake3: abf_ir::content_fingerprint(FROST),
        title: "薄霜簿".into(),
        subtitle: Some("三卷杂记".into()),
        rights: Some("原创虚构样稿；馆藏图版另列来源。".into()),
        language: Some("zh-CN".into()),
    };
    let metadata = manifest.metadata_for_bytes(FROST, &BookMeta::default()).unwrap();
    let (text, _guess) = abf_ingest::decode(FROST);
    abf_ingest::structure::reconstruct_with_meta(&text, metadata).0
}

fn bytes(epub: &Path, name: &str) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(fs::File::open(epub).unwrap()).unwrap();
    let mut out = Vec::new();
    zip.by_name(name).unwrap().read_to_end(&mut out).unwrap();
    out
}
fn xhtml(epub: &Path, name: &str) -> String { String::from_utf8(bytes(epub, name)).unwrap() }

#[test]
fn frost_materializes_live_whole_book_roles_and_exact_plate_without_overwrite() {
    let root = Folder::new();
    let req = BuildRequest { book: authored_book(), out_dir: root.0.clone(), emit_artwork: false,
        language: "zh-CN".into(), ..Default::default() };
    assert_eq!(req.book.chapters.len(), 3);
    let original = req.book.clone();
    let first = &original.chapters[0];
    let (index, block) = first.blocks.iter().enumerate().find(|(_, b)| b.kind == BlockKind::Paragraph && b.text == ANCHOR).unwrap();
    let positions = [FigurePlacement { chapter_id: first.id.clone(), block_index: index,
        block_fingerprint: figure_block_fingerprint(block), alt: "曲线波纹交错的日本纸制纹样模板。".into(),
        caption: FigureCaption::Text("波纹模板；独立历史图版，不是故事现场。".into()) }];
    let selected = MetFigureEdition { bytes: PLATE, placements: &positions };
    let options = WholeBookOptions { cover_page: true, half_title: true,
        notes: WholeBookNotes::BookEndnotes, rear_rights: true,
        edition_note: Some("样稿 v1.0；三卷原文及诗句均为原创。".into()) };
    let recipe = WholeBookEdition { profile_id: "illustration-lead", options: &options, figures: Some(&selected) };
    let before = root.0.join("薄霜簿.epub");
    fs::write(&before, b"author original; never replace").unwrap();
    let result = build_whole_book(&req, &BuildPresentation::default(), &recipe).unwrap();
    let epub = result.epub.unwrap();
    assert_eq!(fs::read(&before).unwrap(), b"author original; never replace");
    assert_eq!(original, req.book);
    assert_ne!(epub, before);

    let opf = xhtml(&epub, "OEBPS/content.opf");
    let ordered = [r#"idref="ch0""#, r#"idref="ch1""#, r#"idref="ch2""#, r#"idref="nav""#, r#"idref="ch3""#];
    assert!(ordered.windows(2).all(|r| opf.find(r[0]).unwrap() < opf.find(r[1]).unwrap()));
    assert_eq!(opf.matches(r#"idref="nav""#).count(), 1);
    assert!(opf.contains("<dc:title>薄霜簿</dc:title>") && opf.contains("<dc:rights>原创虚构样稿"));
    assert!(!opf.contains("<dc:publisher>") && !opf.contains("urn:isbn:") && !opf.contains("<dc:date>"));
    assert!(xhtml(&epub, "OEBPS/text/cover.xhtml").contains("../images/cover.svg"));
    assert!(!xhtml(&epub, "OEBPS/text/half-title.xhtml").contains("三卷杂记"));
    assert!(xhtml(&epub, "OEBPS/text/titlepage.xhtml").contains("三卷杂记"));
    let nav = xhtml(&epub, "OEBPS/nav.xhtml");
    assert!(nav.contains("text/chapter-000.xhtml") && nav.contains("text/endnotes.xhtml"));
    assert!(nav.contains("text/figure-credits.xhtml") && nav.contains("text/edition.xhtml"));

    let chapter0 = xhtml(&epub, "OEBPS/text/chapter-000.xhtml");
    let image = chapter0.split(r#"src="../images/figure-"#).nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(bytes(&epub, &format!("OEBPS/images/figure-{image}")), PLATE);
    assert!(chapter0.find(ANCHOR).unwrap() < chapter0.find("<figure").unwrap());
    assert!(chapter0.contains("独立历史图版，不是故事现场。"));
    let chapter1 = xhtml(&epub, "OEBPS/text/chapter-001.xhtml");
    assert!(chapter1.contains("abf-verse") && chapter1.contains("霜薄收桥影，"));
    assert!(chapter1.contains("endnotes.xhtml#fn-ch1-1"));
    let note = xhtml(&epub, "OEBPS/text/endnotes.xhtml");
    assert!(note.contains("chapter-001.xhtml#ref-ch1-1") && note.contains("冻痕"));
    assert!(xhtml(&epub, "OEBPS/text/figure-credits.xhtml").contains("53.101.50"));
    assert!(xhtml(&epub, "OEBPS/text/edition.xhtml").contains("样稿 v1.0"));
    let audited = fs::read_to_string(result.quality_audit.unwrap()).unwrap();
    let audited: serde_json::Value = serde_json::from_str(&audited).unwrap();
    assert_eq!(audited["whole_book"]["note_placement"], "book_endnotes");
    assert_eq!(audited["whole_book"]["candidate_profile_id"], "illustration-lead");
    assert_eq!(audited["whole_book"]["figure_selected"], true);
    assert!(audited["review"].is_object() && audited["mechanical"].is_object());
    let next = build_whole_book(&req, &BuildPresentation::default(), &recipe).unwrap();
    assert_ne!(next.epub.unwrap(), epub);
    let mut changed = req.clone();
    changed.out_dir = root.0.join("stale-after-nfc");
    changed.book.chapters[0].blocks[index].text = "Cafe\u{301} 明日再提。".into();
    let stale_positions = [FigurePlacement {
        block_fingerprint: figure_block_fingerprint(&changed.book.chapters[0].blocks[index]),
        ..positions[0].clone()
    }];
    let stale_figure = MetFigureEdition { bytes: PLATE, placements: &stale_positions };
    let stale = WholeBookEdition { figures: Some(&stale_figure), ..recipe };
    assert!(build_whole_book(&changed, &BuildPresentation::default(), &stale).is_err());
    assert!(!changed.out_dir.exists(), "NFC-stale figure must never be remapped or create output");
    let unsafe_output = root.0.join("rejected");
    let invalid = WholeBookEdition { figures: None, ..recipe };
    assert!(build_whole_book(&BuildRequest { out_dir: unsafe_output.clone(), ..req }, &BuildPresentation::default(), &invalid).is_err());
    assert!(!unsafe_output.exists());
}

