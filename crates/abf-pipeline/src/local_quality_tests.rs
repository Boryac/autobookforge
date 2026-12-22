//! Real EPUB + audit outputs; fixtures never import or touch user manuscripts.
use std::{fs, io::Read, path::{Path, PathBuf}};
use abf_export::EpubVolume;
use abf_ir::{Block, Book, BookMeta, Chapter};
use super::{build_book, build_book_with_local_quality, BuildPresentation, BuildRequest};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        loop {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("abf-local-quality-{}-{stamp}-{seq}", std::process::id()));
            match fs::create_dir(&d) {
                Ok(()) => return Self(d),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not allocate private test fixture: {error}"),
            }
        }
    }
}
impl Drop for Folder { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn request(out_dir: PathBuf) -> BuildRequest {
    let mut book = Book::new(BookMeta { title: "Fixture".into(), author: Some("Test Author".into()),
        language: Some("en".into()), rights: Some("Test rights".into()), ..Default::default() });
    for id in ["a","b","c"] {
        let mut ch = Chapter::new(id, format!("Chapter {id}"));
        ch.push(Block::paragraph("Cafe\u{301} local body. 他迫不急待地出发。"));
        ch.push(Block::paragraph("https://example.com/Cafe\u{301}"));
        ch.push(Block::paragraph("Referenced [^1]."));
        ch.push(Block::paragraph("[^1]: Test note."));
        book.push(ch);
    }
    BuildRequest { book, out_dir, language: "en".into(), emit_artwork: false, title_page: Some(true), colophon: true, ..Default::default() }
}

fn entry(epub: &Path, path: &str) -> String {
    let mut out = String::new();
    let mut archive = zip::ZipArchive::new(fs::File::open(epub).unwrap()).unwrap();
    archive.by_name(path).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn local_quality_real_edition_isolated_exact_and_auditable() {
    let root = Folder::new();
    let req = request(root.0.clone());
    let source = req.book.clone();
    let standard = build_book(&req).unwrap();
    let standard_epub = standard.epub.unwrap();
    let before = fs::read(&standard_epub).unwrap();
    assert!(standard.local_quality.is_none());
    assert!(entry(&standard_epub, "OEBPS/text/chapter-000.xhtml").contains("Cafe\u{301} local body."));
    let volumes = [EpubVolume { id: "a-c".into(), name: "Volume A".into(), chapter_ids: vec!["a".into(), "c".into()] }];
    let presentation = BuildPresentation { epub_volumes: &volumes, ..Default::default() };
    let first = build_book_with_local_quality(&req, &presentation).unwrap();
    let second = build_book_with_local_quality(&req, &presentation).unwrap();
    let parent = root.0.join("local-quality").canonicalize().unwrap();
    assert_eq!(first.output_dir.parent(), Some(parent.as_path()));
    assert_ne!(first.output_dir, second.output_dir);
    assert!(!first.cache_hit && !second.cache_hit);
    assert_eq!(fs::read(&standard_epub).unwrap(), before);
    assert_eq!(req.book, source);
    assert!(!first.output_dir.join("INCOMPLETE").exists());
    let epub = first.epub.unwrap();
    for (index, motif) in ["linen", "ledger", "orbit"].iter().enumerate() {
        let xhtml = entry(&epub, &format!("OEBPS/text/chapter-{index:03}.xhtml"));
        assert!(xhtml.contains(&format!("abf-editorial-{motif}")));
        assert!(xhtml.contains("Café local body. 他迫不急待地出发。"));
        assert!(!xhtml.contains("迫不及待"));
        assert!(xhtml.contains("https://example.com/Cafe\u{301}"));
        assert!(xhtml.contains("fn-ch") && xhtml.contains("Test note."));
    }
    let nav = entry(&epub, "OEBPS/nav.xhtml");
    assert!(nav.contains("<span>Volume A</span>") && nav.contains("<span>Volume A (continued)</span>"));
    let opf = entry(&epub, "OEBPS/content.opf");
    assert_eq!(opf, entry(&standard_epub, "OEBPS/content.opf"));
    let report = first.local_quality.unwrap();
    assert_eq!(report.mechanical.changes.len(), 3);
    let audit_file = first.quality_audit.unwrap();
    let raw = fs::read_to_string(audit_file).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(saved["version"], "abf-local-quality-v2");
    assert_eq!(saved["review_anchor_space"], "derived_export_body_utf8");
    assert_eq!(saved["mechanical"]["changes"].as_array().unwrap().len(), 3);
    assert_eq!(saved["review"]["by_rule"]["idiom_typo"], 3);
    assert_eq!(saved["review"]["total"], 3);
    let item = saved["review"]["items"].as_array().unwrap().first().unwrap();
    assert_eq!(item["rule"], "idiom_typo");
    assert_eq!(item["chapter_id"], "a");
    assert_eq!(item["chapter_index"], 0);
    assert_eq!(item["block_index"], 0);
    let derived = "Café local body. 他迫不急待地出发。";
    let start = item["span"]["start"].as_u64().unwrap() as usize;
    let end = item["span"]["end"].as_u64().unwrap() as usize;
    assert_eq!(derived.get(start..end), Some("迫不急待"));
    assert_eq!(item["block_blake3"].as_str().unwrap(), abf_ir::content_fingerprint(derived.as_bytes()));
    assert_eq!(saved["review"]["coverage_limited"], false);
    assert_eq!(saved["review"]["items_truncated"], false);
    assert!(saved["review"]["skipped"]["structured_or_ambiguous"].as_u64().unwrap() > 0);
    assert!(!raw.contains("迫不急待") && !raw.contains("迫不及待"));
    assert!(!raw.contains("local body") && !raw.contains("example.com") && !raw.contains("Test note."));
    assert_eq!(fs::read_to_string(second.quality_audit.unwrap()).unwrap(), raw);
    let snapshots = |dir: &Path| abf_project::history::load_history(dir).entries[0].snapshot.clone();
    assert_eq!(snapshots(&first.output_dir), snapshots(&second.output_dir));
    assert_ne!(snapshots(&first.output_dir), snapshots(&root.0));
}

#[test]
fn local_quality_fails_closed_before_output_and_failed_fresh_run_stays_marked() {
    let root = Folder::new();
    let mut req = request(root.0.join("absent"));
    req.book.meta.title.clear();
    assert!(build_book_with_local_quality(&req, &BuildPresentation::default()).is_err());
    assert!(!req.out_dir.exists());
    req.book.meta.title = "x".repeat(520); // exceeds one output filename component, not manuscript validity
    req.out_dir = root.0.clone();
    let occupied = root.0.join("source.epub");
    fs::write(&occupied, b"original fixture").unwrap();
    assert!(build_book_with_local_quality(&req, &BuildPresentation::default()).is_err());
    let runs = fs::read_dir(root.0.join("local-quality")).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].path().join("INCOMPLETE").is_file());
    assert!(!runs[0].path().join("quality-audit.json").exists());
    assert_eq!(fs::read(occupied).unwrap(), b"original fixture");
}

