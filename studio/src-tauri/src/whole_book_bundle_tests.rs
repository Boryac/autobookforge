use super::*;
use std::{
    fs,
    os::windows::ffi::OsStrExt,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::System::IO::DeviceIoControl;

const NOTE_SOURCE: &[u8] =
    b"# First\n\nA reference.[^1]\n\n## Subsection\n\n[^1]: Only a synthetic note.\n";
const TILE: &[u8] = include_bytes!("../../../assets/premium-textures/paper-fiber-neutral.png");

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "abf-private-p34-bundle-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn path(&self, slot: &str) -> PathBuf {
        self.0.join(slot)
    }
    fn fixture_manifest(&self, source: &[u8]) -> serde_json::Value {
        fs::write(self.path(SOURCE), source).unwrap();
        serde_json::json!({
            "schema_version": 1, "profile_id":"folio-quiet",
            "source":{"schema_version":1,"title":"Private synthetic proof","language":"en",
                "manuscript_blake3":abf_ir::content_fingerprint(source)},
            "heading_policy":"markdown_atx_hierarchy",
            "options":{"cover_page":false,"half_title":true,"notes":"chapter_notes"},
            "paper_texture":true
        })
    }
    fn write(&self, manifest: &serde_json::Value) {
        fs::write(self.path(MANIFEST), serde_json::to_vec(manifest).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Clean only the files and leaf directories created by these tests.
        for slot in [SOURCE, MANIFEST, BODY, OPENER, PAPER, MOON_PLUM, "separate.md", "review.epub", "linked.epub", "large.epub"] {
            let _ = fs::remove_file(self.path(slot));
        }
        for slot in ["redirect", "vault"] {
            let _ = fs::remove_dir(self.path(slot));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn capture_error(f: &Fixture) -> BundleError {
    match PickedWholeBookBundle::open(&f.0).unwrap().capture() {
        Err(error) => error,
        Ok(_) => panic!("unsafe synthetic bundle was accepted"),
    }
}

#[test]
fn opened_bundle_builds_real_memory_epub_and_ignores_undeclared_slots() {
    let f = Fixture::new();
    f.write(&f.fixture_manifest(NOTE_SOURCE));
    fs::write(f.path(PAPER), TILE).unwrap();
    fs::write(f.path(OPENER), b"undeclared; not read").unwrap();
    let chosen = PickedWholeBookBundle::open(&f.0)
        .unwrap()
        .capture()
        .unwrap();
    assert_eq!(chosen.manuscript.as_ref(), NOTE_SOURCE);
    assert!(chosen.chapter_openers.is_none());
    let mut session = abf_studio_core::whole_book_preview::WholeBookPreviewSession::default();
    let reviewed = session.plan(chosen).unwrap();
    assert_eq!(reviewed.plan.heading_policy, "markdown_atx_hierarchy");
    assert_eq!(reviewed.plan.chapters, 1);
    let build = session
        .begin_preview(&reviewed.ticket, &reviewed.plan.plan_blake3)
        .unwrap();
    let packaged = session.finish_preview(build.render().unwrap()).unwrap();
    assert!(packaged.epub.starts_with(b"PK"));
    assert!(packaged
        .epub
        .windows(TILE.len())
        .any(|window| window == TILE));
    assert!(!packaged.publication_approved);
    assert_eq!(fs::read(f.path(SOURCE)).unwrap(), NOTE_SOURCE);
}

#[test]
fn unknown_names_stale_bytes_and_oversized_slots_are_refused() {
    let f = Fixture::new();
    let mut manifest = f.fixture_manifest(NOTE_SOURCE);
    fs::write(f.path(PAPER), TILE).unwrap();
    manifest["source"]["path"] = serde_json::json!("..\\outside.md");
    f.write(&manifest);
    assert_eq!(capture_error(&f), BundleError::InvalidManifest);
    let manifest = f.fixture_manifest(NOTE_SOURCE);
    f.write(&manifest);
    fs::write(f.path(SOURCE), b"stale but still an ordinary local file").unwrap();
    assert_eq!(capture_error(&f), BundleError::InvalidSource);
    let oversized = File::create(f.path(MANIFEST)).unwrap();
    oversized.set_len(MAX_JSON as u64 + 1).unwrap();
    drop(oversized);
    assert_eq!(capture_error(&f), BundleError::Oversized(MANIFEST));
    assert!(local_components(Path::new(r"\\server\share\book")).is_err());
    assert!(local_components(Path::new(r"\\?\GLOBALROOT\Device\HarddiskVolume1\book")).is_err());
    assert!(local_components(Path::new(r"C:\bundle\manuscript.md:another")).is_err());
    assert!(local_components(Path::new(r"C:\bundle\..\vault")).is_err());
}

#[test]
fn opened_leaf_rejects_a_real_ntfs_hard_link() {
    let f = Fixture::new();
    let manifest = f.fixture_manifest(NOTE_SOURCE);
    f.write(&manifest);
    fs::rename(f.path(SOURCE), f.path("separate.md")).unwrap();
    fs::hard_link(f.path("separate.md"), f.path(SOURCE)).unwrap();
    fs::write(f.path(PAPER), TILE).unwrap();
    assert_eq!(capture_error(&f), BundleError::UnsafeSlot(SOURCE));
    assert_eq!(fs::read(f.path("separate.md")).unwrap(), NOTE_SOURCE);
}

#[test]
fn opened_ancestor_rejects_a_real_ntfs_mount_point() {
    let f = Fixture::new();
    let vault = f.path("vault");
    let redirect = f.path("redirect");
    fs::create_dir(&vault).unwrap();
    fs::create_dir(&redirect).unwrap();
    // Create an actual junction only within our new synthetic fixture. The
    // documented REPARSE_DATA_BUFFER mount-point arm is encoded as LE bytes.
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA0000003;
    const FSCTL_SET_REPARSE_POINT: u32 = 589988;
    let target = format!(r"\??\{}", vault.display());
    let target: Vec<u16> = target.encode_utf16().collect();
    let print: Vec<_> = vault.as_os_str().encode_wide().collect();
    let mut data = Vec::new();
    data.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    data.extend(((8 + 2 * (target.len() + print.len() + 2)) as u16).to_le_bytes());
    data.extend(0u16.to_le_bytes());
    data.extend(0u16.to_le_bytes());
    data.extend(((target.len() * 2) as u16).to_le_bytes());
    data.extend((((target.len() + 1) * 2) as u16).to_le_bytes());
    data.extend(((print.len() * 2) as u16).to_le_bytes());
    for c in target.into_iter().chain([0]).chain(print).chain([0]) {
        data.extend(c.to_le_bytes());
    }
    let link = OpenOptions::new()
        .write(true)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(&redirect)
        .unwrap();
    let mut output_len = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(link.as_raw_handle()),
            FSCTL_SET_REPARSE_POINT,
            Some(data.as_ptr().cast()),
            data.len() as u32,
            None,
            0,
            Some(&mut output_len),
            None,
        )
    }
    .unwrap();
    drop(link);
    assert!(fs::metadata(&redirect).unwrap().is_dir());
    assert!(matches!(
        PickedWholeBookBundle::open(&redirect),
        Err(BundleError::UnsafeSelection)
    ));
    assert!(vault.is_dir());
}

#[test]
fn exact_quickstart_passes_native_ingress_and_rejects_a_relineended_copy() {
    const QUICKSTART_SOURCE: &[u8] =
        include_bytes!("../../../samples/studio-local-epub/manuscript.md");
    const QUICKSTART_EDITION: &[u8] =
        include_bytes!("../../../samples/studio-local-epub/edition.json");
    let f = Fixture::new();
    fs::write(f.path(SOURCE), QUICKSTART_SOURCE).unwrap();
    fs::write(f.path(MANIFEST), QUICKSTART_EDITION).unwrap();
    let captured = PickedWholeBookBundle::open(&f.0)
        .unwrap()
        .capture()
        .unwrap();
    assert_eq!(captured.manuscript.as_ref(), QUICKSTART_SOURCE);
    assert_eq!(captured.source.title, "Harbor Notes");
    let mut session = abf_studio_core::whole_book_preview::WholeBookPreviewSession::default();
    let reviewed = session.plan(captured).unwrap();
    assert_eq!(
        reviewed.plan.source_blake3,
        "691739c6a709d0776af79f628e8eb01c8d133df800ccab6a711a25d69b408545"
    );
    assert_eq!(reviewed.plan.chapters, 2);
    assert_eq!(reviewed.plan.heading_policy, "markdown_atx_hierarchy");
    assert_eq!(reviewed.plan.profile_id, "folio-quiet");
    assert!(reviewed.plan.half_title_requested);
    assert_eq!(
        reviewed.plan.notes,
        abf_export::WholeBookNotes::BookEndnotes
    );
    assert!(!reviewed.plan.publication_approved && reviewed.plan.assets.is_empty());
    let prepared = session
        .begin_preview(&reviewed.ticket, &reviewed.plan.plan_blake3)
        .unwrap();
    let proof = session.finish_preview(prepared.render().unwrap()).unwrap();
    assert_eq!(proof.epub_blake3, abf_ir::content_fingerprint(&proof.epub));
    assert_eq!(proof.plan_blake3, reviewed.plan.plan_blake3);
    assert!(!proof.publication_approved);
    for entry in [
        b"OEBPS/content.opf".as_slice(),
        b"OEBPS/nav.xhtml",
        b"OEBPS/text/half-title.xhtml",
        b"OEBPS/text/chapter-000.xhtml",
        b"OEBPS/text/chapter-001.xhtml",
        b"OEBPS/text/endnotes.xhtml",
    ] {
        assert!(
            proof
                .epub
                .windows(entry.len())
                .any(|window| window == entry),
            "missing {}",
            String::from_utf8_lossy(entry)
        );
    }
    assert!(!proof
        .epub
        .windows(b"OEBPS/text/chapter-002.xhtml".len())
        .any(|window| window == b"OEBPS/text/chapter-002.xhtml"));
    assert_eq!(f.0.read_dir().unwrap().count(), 2);
    assert_eq!(fs::read(f.path(SOURCE)).unwrap(), QUICKSTART_SOURCE);
    assert_eq!(fs::read(f.path(MANIFEST)).unwrap(), QUICKSTART_EDITION);
    println!("native quick-start: source_blake3={} plan_blake3={} epub_blake3={} epub_bytes={} publication_approved=false",
        reviewed.plan.source_blake3, proof.plan_blake3, proof.epub_blake3, proof.epub.len());

    assert!(!QUICKSTART_SOURCE.contains(&b'\r'));
    let converted = std::str::from_utf8(QUICKSTART_SOURCE)
        .unwrap()
        .replace('\n', "\r\n");
    fs::write(f.path(SOURCE), converted).unwrap();
    assert_eq!(capture_error(&f), BundleError::InvalidSource);
    assert_eq!(fs::read(f.path(MANIFEST)).unwrap(), QUICKSTART_EDITION);
}

#[test]
fn moon_plum_bundle_opt_in_refuses_missing_tampered_and_path_choices() {
    let f = Fixture::new();
    let mut manifest = f.fixture_manifest(NOTE_SOURCE);
    manifest["paper_texture"] = serde_json::json!(false);
    manifest["moon_plum_half_title"] = serde_json::json!(true);
    f.write(&manifest);
    assert_eq!(capture_error(&f), BundleError::SlotUnavailable(MOON_PLUM));
    fs::write(f.path(MOON_PLUM), vec![0u8; EpubExporter::MOON_PLUM_HALF_TITLE_BYTES as usize]).unwrap();
    assert_eq!(capture_error(&f), BundleError::InvalidAsset(MOON_PLUM));
    manifest["moon_plum_half_title"] = serde_json::json!("../not-a-permitted-path.jpg");
    f.write(&manifest);
    assert_eq!(capture_error(&f), BundleError::InvalidManifest);
    manifest.as_object_mut().unwrap().remove("moon_plum_half_title");
    f.write(&manifest);
    let chosen = PickedWholeBookBundle::open(&f.0).unwrap().capture().unwrap();
    assert!(chosen.moon_plum_half_title.is_none());
}

#[test]
#[ignore = "requires the authorized exact local CC0 derivative via ABF_MOON_PLUM_PROOF_JPEG"]
fn exact_moon_plum_native_bundle_reaches_review_and_memory_epub() {
    let input = std::env::var_os("ABF_MOON_PLUM_PROOF_JPEG").expect("exact proof fixture");
    let asset = fs::read(input).unwrap();
    let f = Fixture::new();
    let mut manifest = f.fixture_manifest(NOTE_SOURCE);
    manifest["paper_texture"] = serde_json::json!(false);
    manifest["moon_plum_half_title"] = serde_json::json!(true);
    f.write(&manifest);
    fs::write(f.path(MOON_PLUM), &asset).unwrap();
    let chosen = PickedWholeBookBundle::open(&f.0).unwrap().capture().unwrap();
    let mut session = abf_studio_core::whole_book_preview::WholeBookPreviewSession::default();
    let reviewed = session.plan(chosen).unwrap();
    assert!(reviewed.has_moon_plum_half_title());
    assert_eq!(reviewed.plan.assets[0].blake3, abf_ir::content_fingerprint(&asset));
    let permit = session.begin_preview(&reviewed.ticket, &reviewed.plan.plan_blake3).unwrap();
    let out = session.finish_preview(permit.render().unwrap()).unwrap();
    assert!(out.epub.windows(asset.len()).any(|window| window == asset));
    assert!(!out.publication_approved);
    assert_eq!(fs::read(f.path(SOURCE)).unwrap(), NOTE_SOURCE);

    manifest["options"]["half_title"] = serde_json::json!(false);
    f.write(&manifest);
    assert_eq!(capture_error(&f), BundleError::InvalidAsset(MOON_PLUM));
    manifest["options"]["half_title"] = serde_json::json!(true);
    manifest["system_message_panels"] = serde_json::json!(true);
    f.write(&manifest);
    let incompatible = PickedWholeBookBundle::open(&f.0).unwrap().capture().unwrap();
    assert!(abf_studio_core::whole_book_preview::WholeBookPreviewSession::default().plan(incompatible).is_err());
}

#[test]
fn epub_note_review_uses_the_protected_archive_only_and_rejects_unsafe_files() {
    let f = Fixture::new();
    let bytes = include_bytes!("../../../crates/abf-cli/tests/fixtures/local-raster-fixture.epub");
    let path = f.path("review.epub");
    fs::write(&path, bytes).unwrap();
    let review = inspect_epub_duplicate_notes(path.to_str().unwrap()).unwrap();
    assert_eq!(review.manuscript.title, "Local raster fixture");
    assert_eq!(review.epub_note_review.literal_fallbacks, 0);
    assert!(review.epub_note_review.locations.is_empty());
    let json = serde_json::to_value(&review.epub_note_review).unwrap();
    assert_eq!(json, serde_json::json!({
        "literal_fallbacks": 0, "locations": [], "locations_truncated": false, "unassessed_note_members": 0
    }));
    assert_eq!(fs::read(&path).unwrap(), bytes);

    assert!(inspect_epub_duplicate_notes("relative.epub").is_err());
    assert!(inspect_epub_duplicate_notes(r"\\example.invalid\remote\book.epub").is_err());
    assert!(inspect_epub_duplicate_notes(&format!("{}:other.epub", path.display())).is_err());
    let too_large = f.path("large.epub");
    File::create(&too_large).unwrap().set_len(32 * 1024 * 1024 + 1).unwrap();
    assert!(inspect_epub_duplicate_notes(too_large.to_str().unwrap()).is_err());
    let linked = f.path("linked.epub");
    fs::hard_link(&path, &linked).unwrap();
    assert!(inspect_epub_duplicate_notes(linked.to_str().unwrap()).is_err());
}
