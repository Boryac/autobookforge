use super::{read_export_history, ExportRecoveryHost};
use abf_project::history::{record_export, HistoryEntry, HISTORY_FILE};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static SEQ: AtomicUsize = AtomicUsize::new(0);
const SNAPSHOT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "abf_studio_recovery_{}_{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

#[cfg(windows)]
#[test]
fn studio_recovers_an_explicit_registered_epub_to_a_verified_new_sibling_once() {
    use abf_ir::{Block, Book, BookMeta, Chapter};
    use abf_project::history::SNAPSHOT_DIR;
    let root = Fixture::new();
    let out = root.0.join("output");
    fs::create_dir(&out).unwrap();
    let out_dir = out.to_str().unwrap();
    let current = out.join("book.epub");
    let new = root.0.join("new.epub");
    let export = |text: &str, path: &std::path::Path| {
        let mut book = Book::new(BookMeta {
            title: "Proof".into(),
            ..Default::default()
        });
        let mut chapter = Chapter::new("ch-1", "Proof");
        chapter.push(Block::paragraph(text));
        book.push(chapter);
        abf_export::EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en")
            .export(&book, None, path)
            .unwrap();
    };
    export("The exact historic version.", &current);
    let original_bytes = fs::read(&current).unwrap();
    record_export(
        &out,
        HistoryEntry {
            snapshot: SNAPSHOT.into(),
            timestamp: 0,
            title: "Proof".into(),
            formats: vec!["epub".into()],
            files: vec!["book.epub".into()],
            chapters: 1,
            blocks: 1,
            elapsed_ms: 1,
        },
        std::slice::from_ref(&current),
    )
    .unwrap();
    export("The later successor, which is not changed.", &new);
    let current_bytes = fs::read(&new).unwrap();
    fs::write(&current, &current_bytes).unwrap();
    let archived = out.join(SNAPSHOT_DIR).join(SNAPSHOT).join("book.epub");
    let retained_history = fs::read(out.join(HISTORY_FILE)).unwrap();
    assert_eq!(read_export_history(out_dir).unwrap().len(), 1);
    let host = ExportRecoveryHost::default();
    assert!(host.recover(out_dir, SNAPSHOT, 1, &"0".repeat(64)).is_err());
    let preview = host.preview(out_dir, SNAPSHOT).unwrap();
    let destination = root.0.join(&preview.folder_name);
    assert!(!destination.exists());
    assert!(preview.can_audit_epub);
    assert!(host.audit_epub(preview.review_id + 1).is_err());
    let report = host.audit_epub(preview.review_id).unwrap();
    assert_eq!(report.spine_documents, 1);
    assert!(!report.publication_approved);
    assert!(!destination.exists());
    assert_eq!(fs::read(&current).unwrap(), current_bytes);
    assert_eq!(fs::read(&archived).unwrap(), original_bytes);
    assert_eq!(fs::read(out.join(HISTORY_FILE)).unwrap(), retained_history);
    host.cancel(preview.review_id);
    assert!(host.audit_epub(preview.review_id).is_err());
    assert!(host
        .recover(
            out_dir,
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3
        )
        .is_err());
    let preview = host.preview(out_dir, SNAPSHOT).unwrap();
    assert!(host
        .recover(
            root.path(),
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3
        )
        .is_err());
    assert!(host
        .recover(
            out_dir,
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3
        )
        .is_err());
    let preview = host.preview(out_dir, SNAPSHOT).unwrap();
    let mut changed = original_bytes.clone();
    *changed.last_mut().unwrap() ^= 1;
    fs::write(&archived, changed).unwrap();
    assert!(host.audit_epub(preview.review_id).is_err());
    assert!(host
        .recover(
            out_dir,
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3
        )
        .is_err());
    assert!(!destination.exists());
    fs::write(&archived, &original_bytes).unwrap();
    let preview = host.preview(out_dir, SNAPSHOT).unwrap();
    let restored = host
        .recover(
            out_dir,
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3,
        )
        .unwrap();
    assert_eq!(
        PathBuf::from(restored.folder).canonicalize().unwrap(),
        destination.canonicalize().unwrap()
    );
    assert_eq!(restored.files, ["book.epub"]);
    assert_eq!(
        fs::read(destination.join("book.epub")).unwrap(),
        original_bytes
    );
    assert_eq!(fs::read(&current).unwrap(), current_bytes);
    assert_eq!(fs::read(&archived).unwrap(), original_bytes);
    assert_eq!(fs::read(out.join(HISTORY_FILE)).unwrap(), retained_history);
    assert!(host
        .recover(
            out_dir,
            SNAPSHOT,
            preview.review_id,
            &preview.snapshot_blake3
        )
        .is_err());
    assert!(host.preview(out_dir, SNAPSHOT).is_err());
}

#[test]
fn invalid_history_is_reported_instead_of_claiming_no_exports() {
    let out = Fixture::new();
    assert!(read_export_history(out.path()).unwrap().is_empty());
    fs::write(out.0.join(HISTORY_FILE), b"bad json").unwrap();
    assert!(read_export_history(out.path()).is_err());
}

#[test]
fn missing_files_stop_before_recovery_folder_is_created() {
    let out = Fixture::new();
    record_export(
        &out.0,
        HistoryEntry {
            snapshot: SNAPSHOT.into(),
            timestamp: 0,
            title: "书稿".into(),
            formats: vec!["pdf".into()],
            files: vec!["missing.pdf".into()],
            chapters: 1,
            blocks: 2,
            elapsed_ms: 20,
        },
        &[],
    )
    .unwrap();
    assert!(ExportRecoveryHost::default()
        .preview(out.path(), SNAPSHOT)
        .is_err());
    assert!(!fs::read_dir(&out.0)
        .unwrap()
        .flatten()
        .any(|item| item.file_name().to_string_lossy().starts_with("recovered-")));
}

#[cfg(windows)]
#[test]
fn registered_lineage_shows_real_branches_without_opening_archives() {
    use abf_project::editions::{Edition, EditionKind, EditionLineage, EDITIONS_FILE};
    use abf_project::history::{ExportHistory, SNAPSHOT_DIR};

    let root = Fixture::new();
    let archive = root.0.join(SNAPSHOT_DIR);
    let first = "1".repeat(64);
    let branch_a = "2".repeat(64);
    let branch_b = "3".repeat(64);
    for name in [&first, &branch_a, &branch_b] {
        fs::create_dir_all(archive.join(name)).unwrap();
    }
    let mut graph = EditionLineage::default();
    for (id, parent, kind, snapshot) in [
        ("original", None, EditionKind::First, &first),
        ("revised", Some("original"), EditionKind::Revised, &branch_a),
        (
            "expanded",
            Some("original"),
            EditionKind::Expanded,
            &branch_b,
        ),
    ] {
        graph
            .record(
                &root.0,
                Edition {
                    id: id.into(),
                    title: "Untouched registered fixture".into(),
                    kind,
                    parent: parent.map(str::to_owned),
                    snapshot: snapshot.clone(),
                    changes: vec![],
                    manifest_blake3: (id == "revised").then(|| "4".repeat(64)),
                },
            )
            .unwrap();
    }
    graph.save(&root.0).unwrap();
    for name in [&first, &branch_a, &branch_b] {
        fs::remove_dir(archive.join(name)).unwrap();
    }
    fs::remove_dir(&archive).unwrap();
    let history_row = |snapshot: &str| HistoryEntry {
        snapshot: snapshot.to_owned(),
        timestamp: 1,
        title: "Local history row".into(),
        formats: vec!["epub".into()],
        files: vec!["never-opened.epub".into()],
        chapters: 1,
        blocks: 1,
        elapsed_ms: 10,
    };
    let history = ExportHistory {
        entries: vec![
            history_row(&first),
            history_row(&branch_a),
            history_row(&branch_a),
        ],
    };
    let history_bytes = serde_json::to_vec(&history).unwrap();
    let history_file = root.0.join(HISTORY_FILE);
    fs::write(&history_file, &history_bytes).unwrap();
    let lineage_file = root.0.join(EDITIONS_FILE);
    let edition_bytes = fs::read(&lineage_file).unwrap();
    let host = super::EditionHistoryHost::default();
    assert!(host.lineage(root.path()).is_err());
    assert_eq!(host.history(root.path()).unwrap().len(), 3);
    assert_eq!(host.lineage(root.path()).unwrap().nodes.len(), 3);
    let alternative = root.0.join("another-output");
    fs::create_dir(&alternative).unwrap();
    let other = alternative.to_str().unwrap();
    assert!(host.lineage(other).is_err());
    assert!(host.history(other).unwrap().is_empty());
    assert!(host.lineage(other).unwrap().nodes.is_empty());
    assert!(host.lineage(root.path()).is_err());

    let view =
        serde_json::to_value(super::read_registered_edition_lineage(root.path()).unwrap()).unwrap();
    assert_eq!(view["archive_files_read"], false);
    assert_eq!(view["publication_approved"], false);
    let nodes = view["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0]["id"], "original");
    assert_eq!(nodes[0]["depth"], 0);
    assert_eq!(nodes[0]["history_record"], "listed");
    assert_eq!(nodes[0]["history_snapshot"], first);
    assert_eq!(nodes[1]["id"], "expanded");
    assert_eq!(nodes[1]["parent"], "original");
    assert_eq!(nodes[1]["history_record"], "not_listed");
    assert!(nodes[1].get("history_snapshot").is_none());
    assert_eq!(nodes[2]["id"], "revised");
    assert_eq!(nodes[2]["parent"], "original");
    assert_eq!(nodes[2]["depth"], 1);
    assert_eq!(nodes[2]["manifest_bound"], true);
    assert_eq!(nodes[2]["history_record"], "ambiguous");
    assert!(nodes[2].get("history_snapshot").is_none());
    assert!(!archive.exists());
    assert_eq!(fs::read(&lineage_file).unwrap(), edition_bytes);
    assert_eq!(fs::read(&history_file).unwrap(), history_bytes);
    let mut cyclic: serde_json::Value = serde_json::from_slice(&edition_bytes).unwrap();
    cyclic["editions"]["original"]["parent"] = "revised".into();
    fs::write(&lineage_file, serde_json::to_vec(&cyclic).unwrap()).unwrap();
    assert!(super::read_registered_edition_lineage(root.path()).is_err());
    fs::remove_file(&lineage_file).unwrap();
    let empty = super::read_registered_edition_lineage(root.path()).unwrap();
    assert!(empty.nodes.is_empty());
    assert_eq!(fs::read(&history_file).unwrap(), history_bytes);
}
