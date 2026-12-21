//! Integration through the actual artifact and cache, using only synthetic data.
use std::{fs, io::Read, path::{Path, PathBuf}};
use abf_export::{AnnotationPlacement, EpubVolume, ExportFormat};
use abf_ir::{Block, Book, BookMeta, Chapter};
use super::{build_book, build_book_with_epub_volumes, build_book_with_presentation, BuildPresentation, BuildRequest};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        loop {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("abf-epub-volumes-{}-{stamp}-{seq}", std::process::id()));
            match fs::create_dir(&d) {
                Ok(()) => return Self(d),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not allocate private test fixture: {error}"),
            }
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn entry(epub: &Path, name: &str) -> String {
    let mut zip = zip::ZipArchive::new(fs::File::open(epub).unwrap()).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

fn request(dir: PathBuf) -> BuildRequest {
    let mut book = Book::new(BookMeta {
        title: "Volume Test".into(), author: Some("Fixture Author".into()),
        rights: Some("Fixture original".into()), ..Default::default()
    });
    for id in ["a1", "b1", "a2", "plain"] {
        // Deliberately use the same heading to establish chapter-ID rather than label mapping.
        let mut chapter = Chapter::new(id, "Identical heading");
        chapter.push(Block::paragraph(format!("Unique body {id}")));
        book.push(chapter);
    }
    BuildRequest { book, out_dir: dir, language: "en".into(), title_page: Some(true),
        colophon: true, emit_artwork: false, ..Default::default() }
}

fn volumes() -> Vec<EpubVolume> {
    vec![
        EpubVolume { id: "vol-a".into(), name: "A & <Author>".into(), chapter_ids: vec!["a2".into(), "a1".into()] },
        EpubVolume { id: "vol-b".into(), name: "B".into(), chapter_ids: vec!["b1".into()] },
        EpubVolume { id: "empty".into(), name: "Unused Volume".into(), chapter_ids: vec![] },
    ]
}

#[test]
fn grouped_epub_preserves_spine_and_continues_noncontiguous_runs_and_invalidates_cache() {
    let root = TestDir::new();
    let req = request(root.0.join("out"));
    let flat = build_book(&req).unwrap().epub.unwrap();
    let original_nav = entry(&flat, "OEBPS/nav.xhtml");
    let opf = entry(&flat, "OEBPS/content.opf");
    assert!(opf.contains("titlepage"));
    assert!(opf.contains("colophon"));
    assert!(!original_nav.contains("(continued)"));
    let grouped = build_book_with_epub_volumes(&req, &volumes()).unwrap();
    assert!(!grouped.cache_hit);
    let path = grouped.epub.unwrap();
    assert_eq!(opf, entry(&path, "OEBPS/content.opf"));
    let nav = entry(&path, "OEBPS/nav.xhtml");
    let a = nav.find("<span>A &amp; &lt;Author&gt;</span><ol>").unwrap();
    let b = nav.find("<span>B</span><ol>").unwrap();
    let continued = nav.find("<span>A &amp; &lt;Author&gt; (continued)</span><ol>").unwrap();
    let links: Vec<_> = (0..4).map(|i| {
        let link = format!("href=\"text/chapter-{i:03}.xhtml\"");
        assert_eq!(nav.matches(&link).count(), 1);
        assert!(entry(&path, &format!("OEBPS/text/chapter-{i:03}.xhtml")).contains("Unique body"));
        nav.find(&link).unwrap()
    }).collect();
    assert!(a < links[0] && links[0] < b && b < links[1] && links[1] < continued
        && continued < links[2] && links[2] < links[3]);
    assert!(nav.contains("        </ol></li>\n      <li><a href=\"text/chapter-003.xhtml\""));
    assert!(!nav.contains("Unused Volume") && !nav.contains("text/titlepage.xhtml") && !nav.contains("text/colophon.xhtml"));
    assert!(build_book_with_epub_volumes(&req, &volumes()).unwrap().cache_hit);
    let mut renamed = volumes();
    renamed[0].name = "A renamed".into();
    assert!(!build_book_with_epub_volumes(&req, &renamed).unwrap().cache_hit);
    assert!(entry(&path, "OEBPS/nav.xhtml").contains("<span>A renamed (continued)</span>"));
    assert_eq!(entry(&build_book(&req).unwrap().epub.unwrap(), "OEBPS/nav.xhtml"), original_nav);
}

#[test]
fn validates_original_members_before_creating_output_and_projects_sample_known_members_only() {
    let root = TestDir::new();
    let mut req = request(root.0.join("rejected"));
    let mut invalid = volumes();
    invalid[1].chapter_ids.push("a1".into());
    assert!(build_book_with_epub_volumes(&req, &invalid).is_err());
    assert!(!req.out_dir.exists());
    invalid[1].chapter_ids = vec!["unknown".into()];
    assert!(build_book_with_epub_volumes(&req, &invalid).is_err());
    assert!(!req.out_dir.exists());
    let original = req.book.clone();
    req.book.chapters[1].id = "a1".into();
    assert!(build_book_with_epub_volumes(&req, &volumes()).is_err());
    assert!(!req.out_dir.exists());
    req.book = original;
    req.sample_chapters = Some(1);
    req.out_dir = root.0.join("sample");
    let out = build_book_with_epub_volumes(&req, &volumes()).unwrap().epub.unwrap();
    let nav = entry(&out, "OEBPS/nav.xhtml");
    assert!(nav.contains("<span>A &amp; &lt;Author&gt;</span><ol>"));
    assert!(!nav.contains("<span>B</span>"));
    assert!(nav.contains("        </ol></li>\n      <li><a href=\"text/chapter-001.xhtml\">试读结束"));
}

#[test]
fn pdf_endnotes_is_typst_only_and_composes_with_grouped_epub_without_changing_it() {
    let root = TestDir::new();
    let mut req = request(root.0.join("out"));
    req.book.chapters[0].push(Block::paragraph("A body citation [^1]."));
    req.book.chapters[0].push(Block::paragraph("[^1]: A book endnote fixture."));
    let groups = volumes();
    let presentation = BuildPresentation { epub_volumes: &groups, pdf_annotations: AnnotationPlacement::BookEndnotes };

    // A PDF preference must not change an EPUB-only artifact or invalidate its key.
    let flat_pdf_preference = build_book_with_epub_volumes(&req, &groups).unwrap();
    let epub = flat_pdf_preference.epub.unwrap();
    let grouped_nav = entry(&epub, "OEBPS/nav.xhtml");
    let epub_only = build_book_with_presentation(&req, &presentation).unwrap();
    assert!(epub_only.cache_hit);
    assert_eq!(entry(&epub, "OEBPS/nav.xhtml"), grouped_nav);
    assert!(epub_only.pdf.is_none());

    req.formats.push(ExportFormat::Pdf);
    if !abf_export::typst_on_path() {
        req.out_dir = root.0.join("must-not-be-created");
        let failure = build_book_with_presentation(&req, &presentation).unwrap_err();
        assert!(failure.to_string().contains("Typst"));
        assert!(!req.out_dir.exists());
        return;
    }

    // Real Typst in the environment, not mocked; endnotes change the pipeline key.
    let ordinary = build_book_with_epub_volumes(&req, &groups).unwrap();
    assert!(!ordinary.cache_hit);
    let pdf = ordinary.pdf.unwrap();
    let ordinary_bytes = fs::read(&pdf).unwrap();
    let annotated = build_book_with_presentation(&req, &presentation).unwrap();
    assert!(!annotated.cache_hit);
    assert_eq!(annotated.pdf.as_deref(), Some(pdf.as_path()));
    let annotated_bytes = fs::read(&pdf).unwrap();
    let tail = &annotated_bytes[annotated_bytes.len().saturating_sub(1024)..];
    assert!(annotated_bytes.starts_with(b"%PDF-") && tail.windows(5).any(|w| w == b"%%EOF"));
    assert_ne!(annotated_bytes, ordinary_bytes);
    assert_eq!(entry(&epub, "OEBPS/nav.xhtml"), grouped_nav);
    assert!(build_book_with_presentation(&req, &presentation).unwrap().cache_hit);
}

