//! Source-bound whole-book planning over already selected, immutable bytes.
//! No paths, transports, model/provider calls, output writes, or grant minting.
//! The returned digest identifies this input plan; it is never an IPC grant.
use abf_export::{
    epub::{EpubExporter, WholeBookMemoryOptions},
    met_figure_asset_key, validate_editorial_texture, validate_whole_book_approved_opened_edition,
    validate_whole_book_edition, ApprovedChapterOpener, WholeBookEdition, WholeBookNotes,
    WholeBookSource,
};
use abf_ir::{content_fingerprint, Book, BookMeta};
use abf_layout::{classical_plan::ClassicalChapterPlan, DesignTokens, LayoutSettings, StyleCompiler};
use abf_visual::offline_cover::{render_offline_cover, CoverDirection, NarrativeArtwork};
use serde::Serialize;

use crate::PipelineError;

const PLAN_VERSION: &str = "abf-source-bound-whole-book-plan-v2";
const MANUSCRIPT_CAP: usize = 8 * 1024 * 1024;

/// Constructed by a trusted caller from an explicitly selected in-memory
/// snapshot. It deliberately has no deserialization path or disk names.
/// Revalidate these same bytes during future export; do not reconstruct them
/// from an editable Studio AST (that representation has no author spans).
pub struct WholeBookPlanInput<'a> {
    pub manuscript: &'a [u8],
    pub heading_policy: abf_ingest::structure::HeadingPolicy,
    pub source: &'a WholeBookSource,
    pub edition: &'a WholeBookEdition<'a>,
    pub layout: &'a LayoutSettings,
    pub cover_direction: Option<CoverDirection>,
    pub chapter_openers: Option<ApprovedChapterOpener<'a>>,
    pub paper_texture: Option<&'a [u8]>,
    pub classical: Option<&'a ClassicalChapterPlan>,
    pub system_message_panels: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlannedWholeBookAssetRole {
    MidChapter,
    BeforeLiveHeading,
    ChapterOpenerBackground,
    AfterLiveHalfTitle,
}

/// An exact reviewed local asset, never deserialized from a path or user-supplied markup.
#[derive(Clone, Copy)]
pub enum WholeBookFrontArtwork<'a> {
    MoonPlum(&'a [u8]),
}

/// Only verified catalog IDs with bounded role/byte identity are disclosed.
/// Source paths, manuscript, alternative text, and caption are not returned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedWholeBookAsset {
    pub role: PlannedWholeBookAssetRole,
    pub asset_key: &'static str,
    pub rights: &'static str,
    pub blake3: String,
    pub selected_anchors: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WholeBookInputPlan {
    pub workflow: &'static str,
    pub source_blake3: String,
    pub effective_book_blake3: String,
    pub plan_blake3: String,
    pub heading_policy: &'static str,
    pub profile_id: String,
    pub chapters: usize,
    pub normalized_blocks: usize,
    pub cover_direction: Option<&'static str>,
    pub system_message_panels: bool,
    pub half_title_requested: bool,
    pub notes: WholeBookNotes,
    pub rear_rights_requested_and_supplied: bool,
    pub edition_note_supplied: bool,
    pub classical_chapters: usize,
    pub classical_stanzas: usize,
    pub assets: Vec<PlannedWholeBookAsset>,
    /// This is an input-validation receipt, not rendering or QA evidence.
    pub rendered: bool,
    pub publication_approved: bool,
}

/// Plan only the source-native EPUB route. The effective manuscript uses the
/// same conservative local mechanical derivation as native local-quality build.
/// Style overrides, volumes, disk grants and production artifacts are outside
/// this input-only scope and must never be inferred from a valid plan digest.
pub fn plan_whole_book_inputs(
    input: &WholeBookPlanInput<'_>,
) -> Result<WholeBookInputPlan, PipelineError> {
    plan_whole_book_inputs_with_front_artwork(input, None)
}

pub fn plan_whole_book_inputs_with_front_artwork(
    input: &WholeBookPlanInput<'_>,
    front_artwork: Option<WholeBookFrontArtwork<'_>>,
) -> Result<WholeBookInputPlan, PipelineError> {
    prepare_whole_book(input, front_artwork).map(|(plan, _)| plan)
}

/// A local preview only. Callers own these bytes; this receipt is not save,
/// publish, or IPC permission and no file is created by this function.
pub struct VerifiedWholeBookEpub {
    pub epub: Vec<u8>,
    pub epub_blake3: String,
    pub plan_blake3: String,
    pub publication_approved: bool,
}

/// Re-evaluate the same typed input and compare its identity before rendering.
/// The effective Book and borrowed inputs used to validate are the exact data
/// passed to the exporter. No paths, custom CSS, or remote resources are loaded;
/// independent volume/links and other channel-specific features are out of scope.
pub fn build_verified_whole_book_epub(
    input: &WholeBookPlanInput<'_>,
    expected_plan_blake3: &str,
) -> Result<VerifiedWholeBookEpub, PipelineError> {
    build_verified_whole_book_epub_with_front_artwork(input, None, expected_plan_blake3)
}

pub fn build_verified_whole_book_epub_with_front_artwork(
    input: &WholeBookPlanInput<'_>,
    front_artwork: Option<WholeBookFrontArtwork<'_>>,
    expected_plan_blake3: &str,
) -> Result<VerifiedWholeBookEpub, PipelineError> {
    let (plan, book) = prepare_whole_book(input, front_artwork)?;
    if plan.plan_blake3 != expected_plan_blake3 {
        return Err(PipelineError::Layout("stale plan digest; review a current plan before building".into()));
    }
    let style = StyleCompiler
        .compile(&DesignTokens::default_simple(), input.layout)
        .map_err(|errors| PipelineError::Layout(format!("cannot compile default styles: {errors:?}")))?;
    let language = book.meta.language.as_deref().unwrap_or("und");
    let exporter = EpubExporter::new(style.css, style.body_class, input.layout.clone(), language);
    let memory = WholeBookMemoryOptions {
        cover_direction: input.cover_direction,
        texture: input.paper_texture,
        openers: input.chapter_openers,
        classical: input.classical.map(|plan| (plan, input.manuscript)),
        system_message_panels: input.system_message_panels,
    };
    let epub = match front_artwork {
        None => exporter.render_whole_book_bytes(&book, input.edition, &memory),
        Some(WholeBookFrontArtwork::MoonPlum(image)) =>
            exporter.render_whole_book_bytes_with_moon_plum(&book, input.edition, &memory, image),
    }?;
    Ok(VerifiedWholeBookEpub {
        epub_blake3: content_fingerprint(&epub),
        epub,
        plan_blake3: plan.plan_blake3,
        publication_approved: false,
    })
}

fn prepare_whole_book(
    input: &WholeBookPlanInput<'_>,
    front_artwork: Option<WholeBookFrontArtwork<'_>>,
) -> Result<(WholeBookInputPlan, Book), PipelineError> {
    fn invalid(why: &str) -> PipelineError {
        PipelineError::Layout(why.into())
    }
    fn json_fingerprint<T: Serialize>(what: &T) -> Result<String, PipelineError> {
        serde_json::to_vec(what)
            .map(|v| content_fingerprint(&v))
            .map_err(|error| PipelineError::Layout(error.to_string()))
    }
    if !(1..=MANUSCRIPT_CAP).contains(&input.manuscript.len()) {
        return Err(invalid(
            "whole-book planning manuscript must be nonempty and at most 8 MiB",
        ));
    }
    let metadata = input
        .source
        .metadata_for_bytes(input.manuscript, &BookMeta::default())?;
    let (text, _) = abf_ingest::decode(input.manuscript);
    if text.trim().is_empty() {
        return Err(invalid("whole-book planning manuscript is empty"));
    }
    if input.heading_policy == abf_ingest::structure::HeadingPolicy::MarkdownAtxHierarchy
        && (input.edition.figures.is_some() || input.chapter_openers.is_some() || input.classical.is_some())
    {
        return Err(invalid("markdown_atx_hierarchy cannot use position-bound figures, openers, or classical selections until anchors are bound to the heading policy; remove these selections or omit heading_policy to keep the original chapter map"));
    }
    let (original, _) = abf_ingest::structure::reconstruct_with_heading_policy(
        &text, metadata, input.heading_policy,
    ).map_err(|error| invalid(&error.to_string()))?;
    if original.chapters.is_empty()
        || original.chapters.len() > 4096
        || original.total_blocks() > 100_000
    {
        return Err(invalid(
            "whole-book manuscript exceeds chapter or block limits",
        ));
    }
    let derived = crate::local_quality::prepare_author(&original);
    let book = &derived.book;

    if input.system_message_panels
        && (input.cover_direction != Some(CoverDirection::NarrativeWindow) || input.classical.is_some())
    {
        return Err(invalid("system_message_panels requires narrative_window and cannot be combined with classical chapters"));
    }
    let cover_direction = match (input.edition.options.cover_page, input.cover_direction) {
        (false, None) => None,
        (false, Some(_)) => {
            return Err(invalid("a cover direction requires an explicit cover page"))
        }
        (true, None) => {
            return Err(invalid(
                "source-native cover planning requires an explicit offline cover direction",
            ))
        }
        (true, Some(direction)) => {
            // Exercise the actual typed offline renderer for fit/authored
            // metadata, but do not return or save generated SVG in a plan.
            render_offline_cover(&book.meta, direction, NarrativeArtwork::OriginalAbstract)
                .map_err(|error| PipelineError::Layout(error.to_string()))?;
            Some(match direction {
                CoverDirection::ClassicalSpare => "classical_spare",
                CoverDirection::NarrativeWindow => "narrative_window",
            })
        }
    };
    if let Some(openers) = input.chapter_openers {
        validate_whole_book_approved_opened_edition(
            book,
            input.layout,
            input.edition,
            cover_direction.is_some(),
            &openers,
        )?;
    } else {
        validate_whole_book_edition(book, input.layout, input.edition, cover_direction.is_some())?;
    }
    let (classical_chapters, classical_stanzas) = if let Some(plan) = input.classical {
        if input.edition.profile_id != "folio-quiet" {
            return Err(invalid(
                "classical chapter layout requires the folio-quiet profile",
            ));
        }
        let computed = plan
            .resolve(input.manuscript, book)
            .map_err(|error| PipelineError::Layout(error.to_string()))?;
        (
            computed.iter().flatten().count(),
            computed
                .iter()
                .flatten()
                .filter(|slot| slot.stanza_block_index.is_some())
                .count(),
        )
    } else {
        (0, 0)
    };
    let mut assets = Vec::with_capacity(3);
    if let Some(figures) = input.edition.figures {
        assets.push(PlannedWholeBookAsset {
            role: PlannedWholeBookAssetRole::MidChapter,
            asset_key: met_figure_asset_key(figures.bytes)?,
            rights: "CC0-1.0",
            blake3: content_fingerprint(figures.bytes),
            selected_anchors: Some(figures.placements.len()),
        });
    }
    if let Some(openers) = input.chapter_openers {
        assets.push(PlannedWholeBookAsset {
            role: PlannedWholeBookAssetRole::BeforeLiveHeading,
            asset_key: openers.asset.key(),
            rights: "CC0-1.0",
            blake3: content_fingerprint(openers.bytes),
            selected_anchors: Some(openers.placements.len()),
        });
    }
    if let Some(texture) = input.paper_texture {
        validate_editorial_texture(texture)?;
        assets.push(PlannedWholeBookAsset {
            role: PlannedWholeBookAssetRole::ChapterOpenerBackground,
            asset_key: "paper-fiber-neutral",
            rights: "CC0-1.0",
            blake3: content_fingerprint(texture),
            selected_anchors: None,
        });
    }

    if let Some(WholeBookFrontArtwork::MoonPlum(image)) = front_artwork {
        if input.paper_texture.is_some() || input.chapter_openers.is_some() || input.classical.is_some()
            || input.system_message_panels
        {
            return Err(invalid("Moon Plum cannot be combined with chapter openers, paper textures, classical chapters or system messages"));
        }
        EpubExporter::validate_moon_plum_half_title(input.edition, image)?;
        assets.push(PlannedWholeBookAsset {
            role: PlannedWholeBookAssetRole::AfterLiveHalfTitle,
            asset_key: "cma-1978.49",
            rights: "CC0-1.0",
            blake3: content_fingerprint(image),
            selected_anchors: None,
        });
    }

    let source_blake3 = content_fingerprint(input.manuscript);
    let effective_book_blake3 = json_fingerprint(book)?;
    let plan_blake3 = json_fingerprint(&(
        PLAN_VERSION,
        &source_blake3,
        &effective_book_blake3,
        input.heading_policy.key(),
        (
            input.layout.vertical,
            input.layout.enable_ruby,
            input.layout.enable_bilingual,
        ),
        input.edition.profile_id,
        input.edition.options,
        cover_direction,
        input.system_message_panels,
        input.classical,
        input.edition.figures.map(|figures| figures.placements),
        input.chapter_openers.map(|openers| openers.placements),
        &assets,
    ))?;
    let plan = WholeBookInputPlan {
        workflow: PLAN_VERSION,
        source_blake3,
        effective_book_blake3,
        plan_blake3,
        heading_policy: input.heading_policy.key(),
        profile_id: input.edition.profile_id.into(),
        chapters: book.chapters.len(),
        normalized_blocks: derived.audit.changes.len(),
        cover_direction,
        system_message_panels: input.system_message_panels,
        half_title_requested: input.edition.options.half_title,
        notes: input.edition.options.notes,
        rear_rights_requested_and_supplied: input.edition.options.rear_rights
            && book
                .meta
                .rights
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty()),
        edition_note_supplied: input.edition.options.edition_note.is_some(),
        classical_chapters,
        classical_stanzas,
        assets,
        rendered: false,
        publication_approved: false,
    };
    Ok((plan, derived.book))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_export::{
        chapter_opener_anchor_candidate, figure_block_fingerprint, ChapterOpenerAsset,
        FigureCaption, FigurePlacement, MetFigureEdition, WholeBookOptions,
    };
    use abf_ir::{text_fingerprint, BlockKind};
    use abf_layout::classical_plan::{ClassicalChapter, ClassicalOpening, ClassicalStanza};

    const FROST: &[u8] =
        include_bytes!("../../abf-cli/examples/premium-whole-books/frost-register.md");
    const PLATE: &[u8] = include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg");
    const PAPER: &[u8] = include_bytes!("../../../assets/premium-textures/paper-fiber-neutral.png");

    fn metadata(bytes: &[u8]) -> WholeBookSource {
        WholeBookSource {
            schema_version: 1,
            manuscript_blake3: content_fingerprint(bytes),
            title: "薄霜簿".into(),
            subtitle: Some("三卷杂记".into()),
            rights: Some("本地原创校验稿".into()),
            language: Some("zh-CN".into()),
        }
    }

    fn moon_plum_input(
        source: &WholeBookSource, edition: &WholeBookEdition<'_>, layout: &LayoutSettings,
        run: impl FnOnce(&WholeBookPlanInput<'_>),
    ) {
        run(&WholeBookPlanInput {
            manuscript: FROST, source, edition, layout,
            heading_policy: abf_ingest::structure::HeadingPolicy::Legacy,
            cover_direction: Some(CoverDirection::ClassicalSpare), chapter_openers: None,
            paper_texture: None, classical: None, system_message_panels: false,
        });
    }

    #[test]
    fn half_title_artwork_rejects_invalid_bytes_and_none_preserves_default_preview() {
        let options = WholeBookOptions { cover_page: true, half_title: true, ..Default::default() };
        let edition = WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        moon_plum_input(&metadata(FROST), &edition, &LayoutSettings::default(), |input| {
            let old = plan_whole_book_inputs(input).unwrap();
            let borrow_none = plan_whole_book_inputs_with_front_artwork(input, None).unwrap();
            assert_eq!(old, borrow_none);
            let baseline = build_verified_whole_book_epub(input, &old.plan_blake3).unwrap();
            let same = build_verified_whole_book_epub_with_front_artwork(input, None, &old.plan_blake3).unwrap();
            assert_eq!(baseline.epub, same.epub);
            let bad = vec![0; EpubExporter::MOON_PLUM_HALF_TITLE_BYTES as usize];
            let requested = Some(WholeBookFrontArtwork::MoonPlum(&bad));
            assert!(plan_whole_book_inputs_with_front_artwork(input, requested).is_err());
            assert!(build_verified_whole_book_epub_with_front_artwork(input, requested, &old.plan_blake3).is_err());
        });
    }

    #[test]
    #[ignore = "requires exact local P56 JPEG"]
    fn half_title_artwork_native_zip_is_review_bound_and_repeatable() {
        use std::io::{Cursor, Read};
        let options = WholeBookOptions { cover_page: true, half_title: true, ..Default::default() };
        let edition = WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        let input_image = std::env::var_os("ABF_MOON_PLUM_PROOF_JPEG").expect("exact JPEG");
        let bytes = std::fs::read(input_image).unwrap();
        moon_plum_input(&metadata(FROST), &edition, &LayoutSettings::default(), |input| {
            let choice = Some(WholeBookFrontArtwork::MoonPlum(&bytes));
            let old = plan_whole_book_inputs(input).unwrap();
            let plan = plan_whole_book_inputs_with_front_artwork(input, choice).unwrap();
            assert_ne!(old.plan_blake3, plan.plan_blake3);
            assert_eq!(old.effective_book_blake3, plan.effective_book_blake3);
            assert_eq!(plan.assets.len(), 1);
            assert_eq!(plan.assets[0].role, PlannedWholeBookAssetRole::AfterLiveHalfTitle);
            assert_eq!(plan.assets[0].asset_key, "cma-1978.49");
            assert_eq!(plan.assets[0].blake3, content_fingerprint(&bytes));
            assert!(!plan.rendered && !plan.publication_approved);
            assert!(build_verified_whole_book_epub(input, &plan.plan_blake3).is_err());
            assert!(build_verified_whole_book_epub_with_front_artwork(input, choice, &old.plan_blake3).is_err());
            let mut tampered = bytes.clone();
            tampered[0] ^= 1;
            assert!(build_verified_whole_book_epub_with_front_artwork(input, Some(WholeBookFrontArtwork::MoonPlum(&tampered)), &plan.plan_blake3).is_err());
            let with_texture = WholeBookPlanInput { paper_texture: Some(PAPER), ..*input };
            assert!(plan_whole_book_inputs_with_front_artwork(&with_texture, choice).is_err());
            let generated = build_verified_whole_book_epub_with_front_artwork(input, choice, &plan.plan_blake3).unwrap();
            let repeated = build_verified_whole_book_epub_with_front_artwork(input, choice, &plan.plan_blake3).unwrap();
            assert_eq!(generated.epub, repeated.epub);
            let baseline = build_verified_whole_book_epub(input, &old.plan_blake3).unwrap();
            let contents = |b: &[u8], name: &str| {
                let mut z = zip::ZipArchive::new(Cursor::new(b)).unwrap();
                let mut data = Vec::new();
                z.by_name(name).unwrap().read_to_end(&mut data).unwrap();
                data
            };
            for name in ["OEBPS/images/cover.svg", "OEBPS/text/titlepage.xhtml", "OEBPS/text/chapter-000.xhtml"] {
                assert_eq!(contents(&baseline.epub, name), contents(&generated.epub, name));
            }
            assert_eq!(contents(&generated.epub, "OEBPS/images/half-title-moon-plum.jpg"), bytes);
            let half = String::from_utf8(contents(&generated.epub, "OEBPS/text/half-title.xhtml")).unwrap();
            let rights = String::from_utf8(contents(&generated.epub, "OEBPS/text/figure-credits.xhtml")).unwrap();
            assert!(half.find("</h1>").unwrap() < half.find("<figure").unwrap());
            assert!(rights.contains("https://www.clevelandart.org/art/1978.49") && rights.contains("CC0 1.0"));
            if let Some(out) = std::env::var_os("ABF_MOON_PLUM_PROOF_OUTPUT") {
                use std::io::Write;
                std::fs::File::create_new(out).unwrap().write_all(&generated.epub).unwrap();
            }
        });
    }

    #[test]
    fn exact_native_plan_is_stable_and_prints_only_allowlisted_asset_identity() {
        let source = metadata(FROST);
        let base = source
            .metadata_for_bytes(FROST, &BookMeta::default())
            .unwrap();
        let (text, _) = abf_ingest::decode(FROST);
        let (original, _) = abf_ingest::structure::reconstruct_with_meta(&text, base);
        let copy = crate::local_quality::prepare_author(&original);
        let book = &copy.book;
        let chapter = &book.chapters[0];
        let second = &book.chapters[1];
        let layout = LayoutSettings::default();
        let (heading_index, heading) = chapter_opener_anchor_candidate(chapter, &layout).unwrap();
        let (body_index, body) = chapter
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.text.starts_with("余将空窗半启"))
            .unwrap();
        let (stanza_index, stanza) = second
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.kind == BlockKind::Verse)
            .unwrap();
        let placement = |index, block| FigurePlacement {
            chapter_id: chapter.id.clone(),
            block_index: index,
            block_fingerprint: figure_block_fingerprint(block),
            alt: "只在摘要散列中保留的原图描述".into(),
            caption: FigureCaption::Text("不能在 DTO 回显的图注".into()),
        };
        let mid = [placement(body_index, body)];
        let first = [placement(heading_index, heading)];
        let body = MetFigureEdition {
            bytes: PLATE,
            placements: &mid,
        };
        let opener = ApprovedChapterOpener {
            asset: ChapterOpenerAsset::Met70033,
            bytes: PLATE,
            placements: &first,
        };
        let options = WholeBookOptions {
            cover_page: true,
            half_title: true,
            notes: WholeBookNotes::BookEndnotes,
            rear_rights: true,
            edition_note: Some("本地验收用版本说明，不得回显".into()),
        };
        let edition = WholeBookEdition {
            profile_id: "folio-quiet",
            options: &options,
            figures: Some(&body),
        };
        let rhythm = ClassicalChapterPlan {
            schema_version: 1,
            manuscript_blake3: source.manuscript_blake3.clone(),
            chapters: vec![ClassicalChapter {
                chapter_id: second.id.clone(),
                expected_title: second.title.clone(),
                opening: ClassicalOpening::Record,
                stanza: Some(ClassicalStanza {
                    block_index: stanza_index,
                    text_blake3: text_fingerprint(&stanza.text),
                }),
            }],
        };
        let input = WholeBookPlanInput {
            heading_policy: Default::default(),
            system_message_panels: false,
            manuscript: FROST,
            source: &source,
            edition: &edition,
            layout: &layout,
            cover_direction: Some(CoverDirection::ClassicalSpare),
            chapter_openers: Some(opener),
            paper_texture: Some(PAPER),
            classical: Some(&rhythm),
        };
        let planned = plan_whole_book_inputs(&input).unwrap();
        assert_eq!(planned, plan_whole_book_inputs(&input).unwrap());
        let built = build_verified_whole_book_epub(&input, &planned.plan_blake3).unwrap();
        assert_eq!(built.plan_blake3, planned.plan_blake3);
        assert_eq!(built.epub_blake3, content_fingerprint(&built.epub));
        assert!(!built.publication_approved);
        let rerun = build_verified_whole_book_epub(&input, &planned.plan_blake3).unwrap();
        assert!(built.epub == rerun.epub);

        // Compare to the pre-existing path adapter using the same fully
        // authored synthetic edition, not just two calls to the new API.
        let style = StyleCompiler.compile(&DesignTokens::default_simple(), &layout).unwrap();
        let exporter = EpubExporter::new(style.css, style.body_class, layout.clone(), book.meta.language.as_deref().unwrap());
        let cover = render_offline_cover(&book.meta, CoverDirection::ClassicalSpare, NarrativeArtwork::OriginalAbstract).unwrap();
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let legacy = std::env::temp_dir().join(format!("abf-memory-parity-{}-{nonce}.epub", std::process::id()));
        exporter.export_classical_whole_book(book, Some(&cover.svg), &[], &[], &edition, &rhythm, FROST,
            Some(PAPER), Some(opener), &legacy).unwrap();
        let legacy_bytes = std::fs::read(&legacy).unwrap();
        std::fs::remove_file(&legacy).unwrap();
        assert!(built.epub == legacy_bytes);
        let mut zipped = zip::ZipArchive::new(std::io::Cursor::new(&built.epub)).unwrap();
        let files: Vec<_> = zipped.file_names().map(str::to_owned).collect();
        assert!(files.iter().any(|path| path == "OEBPS/text/cover.xhtml"));
        assert!(files.iter().any(|path| path == "OEBPS/text/endnotes.xhtml"));
        assert!(files.iter().any(|path| path == "OEBPS/text/paper-credits.xhtml"));
        assert_eq!(files.iter().filter(|path| path.ends_with(".jpg")).count(), 1);
        let image = files.iter().find(|path| path.ends_with(".jpg")).unwrap();
        let mut read = |path| std::io::read_to_string(zipped.by_name(path).unwrap()).unwrap();
        let first = read("OEBPS/text/chapter-000.xhtml");
        assert!(first.find("abf-chapter-opener-art").unwrap() < first.find("<h1").unwrap());
        let chapter = read("OEBPS/text/chapter-001.xhtml");
        assert!(chapter.contains("abf-classical-stanza") && chapter.contains("endnotes.xhtml#fn-"));
        let nav = read("OEBPS/nav.xhtml");
        assert!(nav.contains("abf-whole-nav"));
        let mut embedded = Vec::new();
        std::io::Read::read_to_end(&mut zipped.by_name(image).unwrap(), &mut embedded).unwrap();
        assert_eq!(embedded, PLATE);
        embedded.clear();
        std::io::Read::read_to_end(&mut zipped.by_name("OEBPS/images/editorial-paper.png").unwrap(), &mut embedded).unwrap();
        assert_eq!(embedded, PAPER);
        assert!(matches!(build_verified_whole_book_epub(&input, &"0".repeat(64)),
            Err(error) if error.to_string().contains("stale plan digest")));

        assert_eq!(planned.source_blake3, source.manuscript_blake3);
        assert_eq!(
            (
                planned.chapters,
                planned.classical_chapters,
                planned.classical_stanzas
            ),
            (3, 1, 1)
        );
        assert_eq!(planned.cover_direction, Some("classical_spare"));
        assert_eq!(planned.notes, WholeBookNotes::BookEndnotes);
        assert_eq!(
            planned.assets.iter().map(|a| a.role).collect::<Vec<_>>(),
            [
                PlannedWholeBookAssetRole::MidChapter,
                PlannedWholeBookAssetRole::BeforeLiveHeading,
                PlannedWholeBookAssetRole::ChapterOpenerBackground
            ]
        );
        assert_eq!(
            (planned.assets[0].asset_key, planned.assets[2].asset_key),
            ("met-70033", "paper-fiber-neutral")
        );
        assert_eq!(planned.assets[2].blake3, content_fingerprint(PAPER));
        assert!(!planned.rendered && !planned.publication_approved);
        let serialized = serde_json::to_string(&planned).unwrap();
        assert!(
            !serialized.contains("原图描述")
                && !serialized.contains("图注")
                && !serialized.contains("版本说明")
                && !serialized.contains("余将空窗")
                && !serialized.contains("本地原创校验稿")
        );
        let changed_layout = LayoutSettings {
            enable_ruby: false,
            ..layout.clone()
        };
        let changed = plan_whole_book_inputs(&WholeBookPlanInput {
            layout: &changed_layout,
            ..input
        })
        .unwrap();
        assert_ne!(planned.plan_blake3, changed.plan_blake3);
        let changed_input = WholeBookPlanInput { layout: &changed_layout, ..input };
        assert!(matches!(build_verified_whole_book_epub(&changed_input, &planned.plan_blake3),
            Err(error) if error.to_string().contains("stale plan digest")));

        let blocked = plan_whole_book_inputs(&WholeBookPlanInput {
            heading_policy: abf_ingest::structure::HeadingPolicy::MarkdownAtxHierarchy,
            ..input
        }).unwrap_err();
        assert!(blocked.to_string().contains("anchors are bound to the heading policy"));
    }

    #[test]
    fn refuses_stale_source_classical_wrong_profile_and_paper_not_on_allowlist() {
        let source = metadata(FROST);
        let layout = LayoutSettings::default();
        let options = WholeBookOptions::default();
        let edition = WholeBookEdition {
            profile_id: "folio-quiet",
            options: &options,
            figures: None,
        };
        let input = WholeBookPlanInput {
            heading_policy: Default::default(),
            system_message_panels: false,
            manuscript: FROST,
            source: &source,
            edition: &edition,
            layout: &layout,
            cover_direction: None,
            chapter_openers: None,
            paper_texture: None,
            classical: None,
        };
        assert!(plan_whole_book_inputs(&input).unwrap().assets.is_empty());
        assert!(plan_whole_book_inputs(&WholeBookPlanInput {
            manuscript: b"edited",
            ..input
        })
        .is_err());
        let mut bad_paper = PAPER.to_vec();
        bad_paper[100] ^= 1;
        assert!(plan_whole_book_inputs(&WholeBookPlanInput {
            paper_texture: Some(&bad_paper),
            ..input
        })
        .is_err());
        assert!(plan_whole_book_inputs(&WholeBookPlanInput {
            cover_direction: Some(CoverDirection::ClassicalSpare),
            ..input
        })
        .is_err());
        let classic = ClassicalChapterPlan {
            schema_version: 1,
            manuscript_blake3: source.manuscript_blake3.clone(),
            chapters: vec![],
        };
        let wrong = WholeBookEdition {
            profile_id: "epigraph-rail",
            options: &options,
            figures: None,
        };
        let result = plan_whole_book_inputs(&WholeBookPlanInput {
            edition: &wrong,
            classical: Some(&classic),
            ..input
        })
        .unwrap_err();
        assert!(result.to_string().contains("folio-quiet"));
    }

    #[test]
    fn anchor_is_rechecked_against_the_actual_mechanical_derivative_not_retargeted() {
        const BYTES: &[u8] = b"# Chapter\n\nCafe\xcc\x81 and careful typesetting.\n";
        let source = metadata(BYTES);
        let base = source
            .metadata_for_bytes(BYTES, &BookMeta::default())
            .unwrap();
        let (text, _) = abf_ingest::decode(BYTES);
        let (original, _) = abf_ingest::structure::reconstruct_with_meta(&text, base);
        let edited = crate::local_quality::prepare_author(&original);
        assert_ne!(
            original.chapters[0].blocks[1].text,
            edited.book.chapters[0].blocks[1].text
        );
        let layout = LayoutSettings::default();
        let options = WholeBookOptions::default();
        let first = &original.chapters[0];
        let anchors = [FigurePlacement {
            chapter_id: first.id.clone(),
            block_index: 1,
            block_fingerprint: figure_block_fingerprint(&first.blocks[1]),
            alt: "波纹样板".into(),
            caption: FigureCaption::Omitted,
        }];
        let figures = MetFigureEdition {
            bytes: PLATE,
            placements: &anchors,
        };
        let edition = WholeBookEdition {
            profile_id: "folio-quiet",
            options: &options,
            figures: Some(&figures),
        };
        assert!(plan_whole_book_inputs(&WholeBookPlanInput {
            heading_policy: Default::default(),
            system_message_panels: false,
            manuscript: BYTES,
            source: &source,
            edition: &edition,
            layout: &layout,
            cover_direction: None,
            chapter_openers: None,
            paper_texture: None,
            classical: None
        })
        .is_err());
    }

    #[test]
    fn explicit_system_panel_is_plan_bound_and_readable_in_the_memory_reflow() {
        use abf_ingest::structure::HeadingPolicy;
        let manuscript = "# 第一章 悬窗\n\n【系统】车厢温度记录完成。\n\n## 小节\n\n原稿正文。\n".as_bytes();
        let source = metadata(manuscript);
        let layout = LayoutSettings::default();
        let options = WholeBookOptions { cover_page: true, ..WholeBookOptions::default() };
        let edition = WholeBookEdition { profile_id: "ribbon-romance", options: &options, figures: None };
        let base = WholeBookPlanInput {
            manuscript, source: &source, edition: &edition, layout: &layout,
            heading_policy: HeadingPolicy::MarkdownAtxHierarchy, cover_direction: Some(CoverDirection::NarrativeWindow),
            chapter_openers: None, paper_texture: None, classical: None, system_message_panels: false,
        };
        let previous = plan_whole_book_inputs(&base).unwrap();
        let panels = WholeBookPlanInput { system_message_panels: true, ..base };
        let planned = plan_whole_book_inputs(&panels).unwrap();
        assert!(planned.system_message_panels);
        assert!(matches!(build_verified_whole_book_epub(&panels, &previous.plan_blake3),
            Err(error) if error.to_string().contains("stale plan digest")));
        let epub = build_verified_whole_book_epub(&panels, &planned.plan_blake3).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(epub.epub)).unwrap();
        let html = std::io::read_to_string(zip.by_name("OEBPS/text/chapter-000.xhtml").unwrap()).unwrap();
        assert!(html.contains("abf-narrative-system") && html.contains("【系统】车厢温度记录完成。"));
        assert!(html.contains(">小节</h2>"));
        assert!(zip.by_name("OEBPS/text/chapter-001.xhtml").is_err());
        let invalid = WholeBookPlanInput { cover_direction: Some(CoverDirection::ClassicalSpare), ..panels };
        assert!(matches!(plan_whole_book_inputs(&invalid),
            Err(error) if error.to_string().contains("requires narrative_window")));
    }

    #[test]
    fn source_bound_plan_uses_the_same_explicit_atx_policy_as_the_cli() {
        use abf_ingest::structure::HeadingPolicy;
        let manuscript = b"# First\n\nInitial text.\n\n## Subsection\n\nMore text.\n\n# Second\n\nSecond body.\n";
        let source = metadata(manuscript);
        let layout = LayoutSettings::default();
        let options = WholeBookOptions::default();
        let edition = WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        let input = WholeBookPlanInput {
            manuscript, source: &source, edition: &edition, layout: &layout,
            heading_policy: HeadingPolicy::Legacy, cover_direction: None,
            chapter_openers: None, paper_texture: None, classical: None, system_message_panels: false,
        };
        let legacy = plan_whole_book_inputs(&input).unwrap();
        let explicit = plan_whole_book_inputs(&WholeBookPlanInput {
            heading_policy: HeadingPolicy::MarkdownAtxHierarchy, ..input
        }).unwrap();
        assert_eq!((legacy.chapters, explicit.chapters), (3, 2));
        assert_eq!(explicit.heading_policy, "markdown_atx_hierarchy");
        assert_eq!(explicit.source_blake3, legacy.source_blake3);
        assert_ne!(explicit.plan_blake3, legacy.plan_blake3);
        assert!(!explicit.rendered && !explicit.publication_approved);
    }

}
