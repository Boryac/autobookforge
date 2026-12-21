//! Shared offline-only quality floor; owns only newly allocated output folders.
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}};
use std::sync::atomic::{AtomicU64, Ordering};
use abf_export::{ChapterEditorialOverride, DialoguePresentation, EditorialEdition, OpenerMotif, SystemPresentation};
use abf_ir::{BlockKind, Book};
use abf_preflight::{PreflightCenter, PreflightOptions, Severity};
use abf_proofread::{derive_mechanical_edition, scan_offline_review, MechanicalAudit, OfflineReviewSummary};
use serde::Serialize;

pub const LOCAL_QUALITY_VERSION: &str = "abf-local-quality-v2";
static RUN_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalQualityReport {
    pub version: &'static str,
    pub source_fingerprint: String,
    pub mechanical: MechanicalAudit,
    pub review: OfflineReviewSummary,
    /// Review locations are in the unformatted derivative, never source-file offsets.
    pub review_anchor_space: &'static str,
    pub preflight_errors: Vec<String>,
    pub preflight_warning_count: usize,
    pub presentation: LocalQualityPresentation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole_book: Option<WholeBookAudit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WholeBookAudit {
    pub layout_version: &'static str,
    pub candidate_profile_id: String,
    pub cover_page: bool,
    pub half_title: bool,
    pub note_placement: abf_export::WholeBookNotes,
    pub figure_selected: bool,
    pub edition_note_present: bool,
    /// Bind source-approved figure bytes, exact anchors, and literal options without publishing raw text.
    pub recipe_blake3: String,
}

pub(crate) fn whole_book_audit(edition: &abf_export::WholeBookEdition<'_>) -> Result<WholeBookAudit, serde_json::Error> {
    let figures = edition.figures.map(|f| (abf_ir::content_fingerprint(f.bytes), f.placements));
    let recipe = serde_json::to_vec(&(edition.profile_id, edition.options, &figures))?;
    Ok(WholeBookAudit {
        layout_version: "abf-whole-book-epub-v1",
        candidate_profile_id: edition.profile_id.into(),
        cover_page: edition.options.cover_page,
        half_title: edition.options.half_title,
        note_placement: edition.options.notes,
        figure_selected: figures.is_some(),
        edition_note_present: edition.options.edition_note.is_some(),
        recipe_blake3: abf_ir::content_fingerprint(&recipe),
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LocalQualityPresentation {
    pub epub_editorial: bool,
    pub pdf_standard_layout: bool,
    pub chapters: Vec<LocalQualityChapter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalQualityChapter {
    pub index: usize,
    pub chapter_id: Option<String>,
    pub motif: OpenerMotif,
}

pub(crate) fn create_fresh_output(requested: &Path, fingerprint: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(requested)?;
    let parent = fs::canonicalize(requested)?;
    let namespace = parent.join("local-quality");
    match fs::create_dir(&namespace) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&namespace)?;
            let mut redirected = meta.file_type().is_symlink();
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                redirected |= meta.file_attributes() & 0x400 != 0;
            }
            if redirected || !meta.is_dir() || fs::canonicalize(&namespace)? != namespace {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists,
                    "local-quality output namespace is not a regular directory; choose another output folder"));
            }
        }
        Err(e) => return Err(e),
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?.as_nanos();
    let seq = RUN_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let digest = fingerprint.get(..12).filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or("book");
    let child = namespace.join(format!("{digest}-{stamp:x}-{:x}-{seq:x}", std::process::id()));
    fs::create_dir(&child)?;
    Ok(child)
}

pub(crate) fn prepare_author(book: &Book) -> abf_proofread::MechanicalEdition {
    // All work occurs on a derived clone, and source BlockKind and text guards
    // in the mechanical helper also apply when external protected spans are absent.
    derive_mechanical_edition(book, &[])
}

pub(crate) fn make_plan(book: &Book, epub_editorial: bool, pdf_standard_layout: bool) -> (LocalQualityPresentation, Option<EditorialEdition>) {
    let mut presentation = LocalQualityPresentation { epub_editorial, pdf_standard_layout, chapters: Vec::new() };
    if !epub_editorial { return (presentation, None); }
    let mut id_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for chapter in &book.chapters { *id_counts.entry(chapter.id.as_str()).or_default() += 1; }
    let motifs = [OpenerMotif::Linen, OpenerMotif::Ledger, OpenerMotif::Orbit];
    // Sorted unique identifiers make quiet decoration stable across manuscript
    // reordering; malformed or duplicate IDs get the plain default, never a guess.
    let ordinary: BTreeMap<&str, OpenerMotif> = id_counts.iter()
        .filter(|(id, count)| **count == 1 && !id.trim().is_empty() && id.len() <= 256)
        .enumerate().map(|(rank, (id, _))| (*id, motifs[rank % motifs.len()])).collect();
    let mut edition = EditorialEdition {
        motif: OpenerMotif::Linen, dialogue: DialoguePresentation::Bubbles,
        system: SystemPresentation::Panel, chapters: Vec::new(),
    };
    for (index, chapter) in book.chapters.iter().enumerate() {
        let choice = ordinary.get(chapter.id.as_str()).copied();
        let motif = choice.map(|base| {
            if chapter.blocks.iter().any(|b| b.kind == BlockKind::Paragraph &&
                (b.text.starts_with("[SYSTEM]") || b.text.starts_with("【系统】"))) { OpenerMotif::Orbit }
            else if chapter.blocks.iter().any(|b| matches!(b.kind, BlockKind::Exercise | BlockKind::KnowledgeBox)) { OpenerMotif::Ledger }
            else { base }
        }).unwrap_or_default();
        let chapter_id = choice.map(|_| chapter.id.clone());
        if let Some(chapter_id) = &chapter_id { edition.chapters.push(ChapterEditorialOverride { chapter_id: chapter_id.clone(), motif }); }
        presentation.chapters.push(LocalQualityChapter { index, chapter_id, motif });
    }
    (presentation, Some(edition))
}

pub(crate) fn make_report(
    source: &Book, effective: &Book, mechanical: MechanicalAudit, presentation: LocalQualityPresentation,
    commercial: bool,
) -> Result<LocalQualityReport, serde_json::Error> {
    let gate = PreflightCenter::run(effective, &PreflightOptions {
        commercial, run_proofread: false, ..Default::default()
    });
    let mut preflight_errors: Vec<_> = gate.diagnostics.iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error).map(|diagnostic| diagnostic.code.clone()).collect();
    preflight_errors.sort(); preflight_errors.dedup();
    Ok(LocalQualityReport {
        version: LOCAL_QUALITY_VERSION,
        source_fingerprint: abf_ir::content_fingerprint(&serde_json::to_vec(source)?),
        mechanical,
        review: scan_offline_review(effective, &[]),
        review_anchor_space: "derived_export_body_utf8",
        preflight_errors, preflight_warning_count: gate.summary.warnings, presentation, whole_book: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    #[test]
    fn offline_plan_is_stable_ambiguous_ids_use_default_and_protected_text_survives() {
        let mut source = Book::new(BookMeta { title: "Fixture".into(), ..Default::default() });
        for name in ["beta", "gamma", "alpha", "dup", "dup"] {
            let mut ch = Chapter::new(name, name);
            ch.push(Block::paragraph("Cafe\u{301} livre."));
            ch.push(Block::verse(["De\u{301}liberate verse"]));
            ch.push(Block::paragraph("https://example.com/Cafe\u{301}"));
            source.push(ch);
        }
        let prepared = prepare_author(&source);
        assert_eq!(prepared.audit.changes.len(), 5);
        assert_eq!(source.chapters[0].blocks[0].text, "Cafe\u{301} livre.");
        assert_eq!(prepared.book.chapters[0].blocks[0].text, "Café livre.");
        for (original, revised) in source.chapters.iter().zip(&prepared.book.chapters) {
            assert_eq!(&original.blocks[1..], &revised.blocks[1..]);
        }
        let (design, edition) = make_plan(&prepared.book, true, true);
        let edition = edition.unwrap();
        assert_eq!(edition.chapters.len(), 3);
        assert_eq!(design.chapters.iter().map(|chapter| chapter.motif).collect::<Vec<_>>(),
            [OpenerMotif::Ledger, OpenerMotif::Orbit, OpenerMotif::Linen, OpenerMotif::Linen, OpenerMotif::Linen]);
        assert_eq!(design.chapters[3].chapter_id, None);
        let report = make_report(&source, &prepared.book, prepared.audit, design, false).unwrap();
        let serial = serde_json::to_string(&report).unwrap();
        assert!(report.preflight_errors.is_empty() && report.presentation.pdf_standard_layout);
        assert!(!serial.contains("Café") && !serial.contains("example.com"));
        assert!(make_plan(&source, false, true).1.is_none());
    }
}

