//! Local opt-in whole-book EPUB; source metadata and resource choices are explicit.
use std::fs;
use std::path::{Path, PathBuf};

use abf_export::{
    chapter_opener_anchor_candidate, figure_block_fingerprint,
    validate_whole_book_approved_opened_edition, validate_whole_book_edition, ChapterOpenerAsset,
    ChapterPaperAssignment, ChapterPaperPlan, EpubExporter, WholeBookEdition, WholeBookOptions, WholeBookSource,
};
use abf_ir::BookMeta;
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
use abf_visual::offline_cover::{
    render_offline_cover, CoverArtReceipt, CoverDirection, NarrativeArtwork,
};
use abf_visual::{render_cover, CoverOptions, CoverPalette};
use serde_json::{json, Value};

use super::{editorial_figures, Stage};
use crate::authoring_io::{self as io, Result};

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum SpecimenFlow {
    CompactLinear,
}

#[derive(clap::Subcommand)]
pub(crate) enum Action {
    /// Read closed source fingerprint and eligible anchors, or verify one authored edition.
    Plan {
        input: PathBuf,
        #[arg(long)]
        manifest: Option<PathBuf>,
        #[arg(long)]
        anchor_chapter: Option<String>,
        /// List valid anchors for one registered body figure.
        #[arg(long, requires = "anchor_chapter")]
        anchor_asset: Option<String>,
        /// Identify the exact first authored heading eligible for an approved opener image.
        #[arg(long)]
        opener_chapter: Option<String>,
        /// Choose the exact opener asset for heading inspection (default met-70033).
        #[arg(long, requires = "opener_chapter")]
        opener_asset: Option<String>,
        #[arg(long, requires = "manifest")]
        figures: Option<PathBuf>,
        /// Separate approved artwork manifest with exact opening-heading anchors.
        #[arg(long, requires = "manifest")]
        openers: Option<PathBuf>,
        /// Versioned local chapter paper sidecar (explicit none/Paper001/Paper003).
        #[arg(long, requires = "manifest")]
        chapter_papers: Option<PathBuf>,
        /// Exact verified Moon Plum JPEG, relative to the whole-book manifest.
        #[arg(long, requires = "manifest")]
        moon_plum_half_title: Option<String>,
        /// Use the linear figure/caption/label screen layout for specimen-catalog only.
        #[arg(long, value_enum, requires = "manifest", conflicts_with = "moon_plum_half_title")]
        specimen_flow: Option<SpecimenFlow>,
    },
    /// Export an explicitly reviewed edition to a fresh local EPUB.
    Build {
        input: PathBuf,
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        figures: Option<PathBuf>,
        /// Separate approved artwork manifest with exact opening-heading anchors.
        #[arg(long)]
        openers: Option<PathBuf>,
        /// Versioned local chapter paper sidecar (explicit none/Paper001/Paper003).
        #[arg(long)]
        chapter_papers: Option<PathBuf>,
        /// Exact verified Moon Plum JPEG, relative to the whole-book manifest.
        #[arg(long, requires = "manifest")]
        moon_plum_half_title: Option<String>,
        /// Use the linear figure/caption/label screen layout for specimen-catalog only.
        #[arg(long, value_enum, requires = "manifest", conflicts_with = "moon_plum_half_title")]
        specimen_flow: Option<SpecimenFlow>,
        #[arg(long)]
        out: PathBuf,
    },
}

use abf_ingest::structure::{reconstruct_with_heading_policy, HeadingPolicy};

struct Manifest {
    heading_policy: HeadingPolicy,
    source: WholeBookSource,
    profile_id: String,
    options: WholeBookOptions,
    cover_direction: Option<CoverDirection>,
    paper_texture: Option<String>,
    classical_chapters: Option<abf_layout::classical_plan::ClassicalChapterPlan>,
    system_message_panels: bool,
    compact_waves_credit: bool,
    compact_scene_credit: bool,
    hanging_verse_lines: bool,
    plate_commentary: Option<abf_export::EditorialPlateCommentary>,
    public_edition_history: Option<Vec<abf_export::PublicEditionHistoryEntry>>,
    dialogue_reading_turns: Option<Vec<abf_export::DialogueReadingTurn>>,
    parent: PathBuf,
}

fn read_manifest(path: &Path) -> Result<Manifest> {
    let path = io::input(path)?;
    let v: Value = serde_json::from_slice(&io::bounded(&path, 128 * 1024)?)?;
    let mut keys = vec!["source", "profile_id", "options"];
    for optional in ["cover_direction", "paper_texture", "classical_chapters", "system_message_panels", "heading_policy", "figure_credit_display", "verse_line_flow", "plate_commentary", "public_edition_history", "dialogue_reading_turns"] {
        if v.get(optional).is_some() {
            keys.push(optional);
        }
    }
    io::object(&v, &keys)?;
    let cover_direction = match v.get("cover_direction") {
        None => None,
        Some(direction) => Some(match direction.as_str() {
            Some("classical_spare") => CoverDirection::ClassicalSpare,
            Some("narrative_window") => CoverDirection::NarrativeWindow,
            _ => return Err("cover_direction must be classical_spare or narrative_window".into()),
        }),
    };
    let system_message_panels = v.get("system_message_panels")
        .map(|value| value.as_bool().ok_or("system_message_panels must be a boolean"))
        .transpose()?.unwrap_or(false);
    if system_message_panels && (cover_direction != Some(CoverDirection::NarrativeWindow)
        || v.get("classical_chapters").is_some()) {
        return Err("system_message_panels requires narrative_window and cannot be combined with classical_chapters".into());
    }
    let (compact_waves_credit, compact_scene_credit) = match v.get("figure_credit_display") {
        None => (false, false),
        Some(value) if value.as_str() == Some("compact-waves") => (true, false),
        Some(value) if value.as_str() == Some("compact-scene-met54400") => (false, true),
        Some(_) => return Err("figure_credit_display must be compact-waves, compact-scene-met54400 or omitted".into()),
    };
    let hanging_verse_lines = match v.get("verse_line_flow") {
        None => false,
        Some(value) if value.as_str() == Some("hanging-continuations") => true,
        Some(_) => return Err("verse_line_flow must be hanging-continuations or omitted".into()),
    };
    let paper_texture = v
        .get("paper_texture")
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or("paper_texture must be a relative path to the verified Paper001 PNG")
        })
        .transpose()?;
    io::object(
        &v["source"],
        &[
            "schema_version",
            "manuscript_blake3",
            "title",
            "subtitle",
            "rights",
            "language",
        ],
    )?;
    io::object(
        &v["options"],
        &[
            "cover_page",
            "half_title",
            "notes",
            "rear_rights",
            "edition_note",
        ],
    )?;
    let profile_id = v["profile_id"]
        .as_str()
        .ok_or("profile_id must be an exact implemented profile ID")?
        .to_owned();
    let heading_policy = match v.get("heading_policy") {
        None => HeadingPolicy::Legacy,
        Some(value) if value.as_str() == Some(HeadingPolicy::MarkdownAtxHierarchy.key()) => {
            HeadingPolicy::MarkdownAtxHierarchy
        }
        Some(_) => return Err("heading_policy must be markdown_atx_hierarchy or omitted".into()),
    };
    Ok(Manifest {
        heading_policy,
        source: serde_json::from_value(v["source"].clone())?,
        profile_id,
        options: serde_json::from_value(v["options"].clone())?,
        cover_direction,
        paper_texture,
        classical_chapters: v.get("classical_chapters").cloned().map(serde_json::from_value).transpose()?,
        system_message_panels,
        compact_waves_credit,
        compact_scene_credit,
        hanging_verse_lines,
        plate_commentary: v.get("plate_commentary").cloned().map(serde_json::from_value).transpose()?,
        public_edition_history: v.get("public_edition_history").cloned().map(serde_json::from_value).transpose()?,
        dialogue_reading_turns: v.get("dialogue_reading_turns").cloned().map(serde_json::from_value).transpose()?,
        parent: path
            .parent()
            .ok_or("missing whole-book manifest parent")?
            .to_path_buf(),
    })
}

struct ChapterPapersSidecar {
    manuscript_blake3: String,
    assignments: Vec<ChapterPaperAssignment>,
    paper001: Option<String>,
    paper003: Option<String>,
}

struct LocalChapterPapers {
    manifest: ChapterPapersSidecar,
    paper001: Option<Vec<u8>>,
    paper003: Option<Vec<u8>>,
}

impl LocalChapterPapers {
    fn read(path: &Path, manuscript_blake3: &str) -> Result<Self> {
        let sidecar = io::input(path)?;
        let value: Value = serde_json::from_slice(&io::bounded(&sidecar, 64 * 1024)?)?;
        let mut keys = vec!["schema_version", "manuscript_blake3", "assignments"];
        for key in ["paper001", "paper003"] {
            if value.get(key).is_some() { keys.push(key); }
        }
        io::object(&value, &keys)?;
        if value["schema_version"].as_u64() != Some(1)
            || value["manuscript_blake3"].as_str() != Some(manuscript_blake3)
        {
            return Err("chapter paper sidecar schema must be 1 and its manuscript fingerprint must match".into());
        }
        let assignments = value["assignments"].as_array()
            .filter(|rows| (1..=64).contains(&rows.len()))
            .ok_or("chapter paper sidecar requires 1–64 explicit assignments")?;
        let asset = |key: &str| -> Result<Option<String>> {
            value.get(key).map(|v| v.as_str().map(str::to_owned)
                .ok_or("chapter paper asset must be a safe relative PNG filename".into())).transpose()
        };
        let manifest = ChapterPapersSidecar {
            manuscript_blake3: manuscript_blake3.to_owned(),
            assignments: assignments.iter().map(|row| serde_json::from_value(row.clone()))
                .collect::<std::result::Result<_, _>>()?,
            paper001: asset("paper001")?,
            paper003: asset("paper003")?,
        };
        let root = sidecar.parent().ok_or("missing chapter paper sidecar parent")?;
        let read = |relative: Option<&str>, limit| -> Result<Option<Vec<u8>>> {
            relative.map(|relative| {
                let path = editorial_figures::relative_input(root, relative, &["png"])?;
                io::bounded(&path, limit)
            }).transpose()
        };
        let paper001 = read(manifest.paper001.as_deref(), 76_850)?;
        let paper003 = read(manifest.paper003.as_deref(), 49_278)?;
        Ok(Self { manifest, paper001, paper003 })
    }

    fn selection(&self) -> ChapterPaperPlan<'_> {
        ChapterPaperPlan {
            source_blake3: &self.manifest.manuscript_blake3,
            assignments: &self.manifest.assignments,
            paper001: self.paper001.as_deref(),
            paper003: self.paper003.as_deref(),
        }
    }

    fn report(&self) -> Value {
        let assets = [("Paper001", self.paper001.as_deref()), ("Paper003", self.paper003.as_deref())]
            .into_iter().filter_map(|(id, bytes)| bytes.map(|bytes| json!({
                "asset_id":id, "rights":"CC0-1.0", "blake3":abf_ir::content_fingerprint(bytes)
            }))).collect::<Vec<_>>();
        json!({
            "schema_version":1, "manuscript_blake3":self.manifest.manuscript_blake3,
            "placement":"chapter_opener_background", "assignments":self.manifest.assignments,
            "assets":assets
        })
    }
}

pub(crate) fn run(action: Action) -> Result<()> {
    let (
        input,
        manifest,
        anchor,
        anchor_asset,
        opener_chapter,
        opener_asset,
        figures,
        openers,
        chapter_papers,
        moon_plum_half_title,
        specimen_flow,
        out,
    ) = match action {
        Action::Plan {
            input,
            manifest,
            anchor_chapter,
            anchor_asset,
            opener_chapter,
            opener_asset,
            figures,
            openers,
            chapter_papers,
            moon_plum_half_title,
            specimen_flow,
        } => (
            input,
            manifest,
            anchor_chapter,
            anchor_asset,
            opener_chapter,
            opener_asset,
            figures,
            openers,
            chapter_papers,
            moon_plum_half_title,
            specimen_flow,
            None,
        ),
        Action::Build {
            input,
            manifest,
            figures,
            openers,
            chapter_papers,
            moon_plum_half_title,
            specimen_flow,
            out,
        } => (
            input,
            Some(manifest),
            None,
            None,
            None,
            None,
            figures,
            openers,
            chapter_papers,
            moon_plum_half_title,
            specimen_flow,
            Some(out),
        ),
    };
    let path = io::input(&input)?;
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["md", "markdown", "txt", "text"]
                .iter()
                .any(|value| ext.eq_ignore_ascii_case(value))
        })
    {
        return Err("whole-book expects local Markdown or TXT".into());
    }
    let bytes = io::bounded(&path, 8 * 1024 * 1024)?;
    let digest = abf_ir::content_fingerprint(&bytes);
    let manifest = manifest.as_deref().map(read_manifest).transpose()?;
    if moon_plum_half_title.is_some() {
        let recipe = manifest.as_ref().ok_or("Moon Plum requires a whole-book manifest")?;
        if recipe.profile_id != "folio-quiet" || !recipe.options.half_title {
            return Err("Moon Plum requires folio-quiet with an explicitly enabled half-title".into());
        }
        if openers.is_some() || chapter_papers.is_some() || recipe.paper_texture.is_some()
            || recipe.classical_chapters.is_some() || recipe.system_message_panels
        {
            return Err("Moon Plum cannot be combined with chapter openers, chapter papers, global paper texture, classical chapters or system messages".into());
        }
    }
    if chapter_papers.is_some() {
        let manifest = manifest.as_ref().ok_or("chapter papers require a whole-book manifest")?;
        if manifest.heading_policy != HeadingPolicy::Legacy {
            return Err("chapter papers currently require the default manuscript heading policy".into());
        }
        if manifest.paper_texture.is_some() {
            return Err("chapter papers cannot be combined with the legacy global paper_texture".into());
        }
        if manifest.classical_chapters.is_some() || manifest.system_message_panels {
            return Err("chapter papers cannot currently be combined with classical_chapters or system_message_panels".into());
        }
    }
    let metadata = match &manifest {
        Some(manifest) => manifest
            .source
            .metadata_for_bytes(&bytes, &BookMeta::default())?,
        None => BookMeta::default(),
    };
    let (text, _) = abf_ingest::decode(&bytes);
    if text.trim().is_empty() {
        return Err("whole-book manuscript is empty".into());
    }
    let heading_policy = manifest.as_ref().map_or(HeadingPolicy::Legacy, |m| m.heading_policy);
    if heading_policy == HeadingPolicy::MarkdownAtxHierarchy
        && (figures.is_some() || openers.is_some()
            || manifest.as_ref().is_some_and(|m| m.classical_chapters.is_some()))
    {
        return Err("markdown_atx_hierarchy cannot use position-bound figures, openers, or classical selections until anchors are bound to the heading policy; remove these selections or omit heading_policy to keep the original chapter map".into());
    }
    let (book, _) = reconstruct_with_heading_policy(&text, metadata, heading_policy)?;
    if book.chapters.is_empty() || book.chapters.len() > 4096 {
        return Err("whole-book manuscript needs 1–4096 chapters".into());
    }
    let settings = LayoutSettings::default();
    let chapter_papers = chapter_papers.as_deref()
        .map(|path| LocalChapterPapers::read(path, &digest)).transpose()?;
    if let Some(papers) = &chapter_papers {
        abf_export::validate_chapter_papers(&book, &settings, &bytes, &papers.selection())?;
    }
    let figures = figures
        .as_deref()
        .map(|path| editorial_figures::read_for_whole_book(path, &digest, &book, &settings))
        .transpose()?;
    let openers = openers
        .as_deref()
        .map(|path| editorial_figures::read_for_chapter_openers(path, &digest, &book, &settings))
        .transpose()?;
    let mut report = json!({
        "schema_version":1,"manuscript_blake3":digest,"status":"source_map","publication_approved":false,
        "chapters":book.chapters.iter().map(|ch|json!({"chapter_id":ch.id,"title":ch.title})).collect::<Vec<_>>()
    });
    if heading_policy != HeadingPolicy::Legacy {
        report["heading_policy"] = json!(heading_policy.key());
    }
    if let Some(chapter) = anchor {
        if manifest.as_ref().is_some_and(|m| m.profile_id == "ribbon-romance") {
            if let Some(ch) = book.chapters.iter().find(|ch| ch.id == chapter) {
                if ch.blocks.len() > 4096 { return Err("dialogue anchor chapter exceeds the 4096 block listing limit".into()); }
                let entries = abf_export::dialogue_reading_turn_candidates(ch, &settings).into_iter().map(|(index, block)| {
                    json!({"block_index":index,"block_fingerprint":figure_block_fingerprint(block),
                        "excerpt":block.text.chars().take(64).collect::<String>()})
                }).collect::<Vec<_>>();
                report["dialogue_anchors"] = json!({"chapter_id":ch.id,"entries":entries});
            }
        }
        report["figure_anchors"] = match anchor_asset {
            Some(asset_key) => {
                let mut rows =
                    editorial_figures::anchors_for_asset(&book, &settings, &chapter, &asset_key)?;
                rows["asset_key"] = json!(asset_key);
                rows
            }
            None => editorial_figures::anchors(&book, &settings, &chapter)?,
        };
    }
    if let Some(id) = opener_chapter {
        let permit = ChapterOpenerAsset::from_key(opener_asset.as_deref().unwrap_or("met-70033"))
            .ok_or("unknown opener asset key; choose an exact registered chapter opener")?;
        let chapter = book
            .chapters
            .iter()
            .find(|chapter| chapter.id == id)
            .ok_or("unknown opener chapter ID")?;
        let anchor = chapter_opener_anchor_candidate(chapter, &settings).map(|(index, block)| {
            json!({
                "block_index":index,"block_fingerprint":figure_block_fingerprint(block),
                "excerpt":block.text.chars().take(64).collect::<String>()
            })
        });
        report["opener_anchor"] = json!({
            "chapter_id":chapter.id,"asset_key":permit.key(),"placement":"before_live_heading","anchor":anchor
        });
    }
    if let Some(manifest) = manifest {
        if let Some(plan) = &manifest.classical_chapters {
            if manifest.profile_id != "folio-quiet" {
                return Err("classical_chapters requires the folio-quiet profile".into());
            }
            let slots = plan.resolve(&bytes, &book)?;
            report["classical_chapters"] = json!({
                "recipe_blake3": abf_ir::content_fingerprint(&serde_json::to_vec(plan)?),
                "selected_chapters": slots.iter().flatten().count(),
                "selected_stanzas": slots.iter().flatten().filter(|role| role.stanza_block_index.is_some()).count()
            });
        }
        let (cover, cover_method, cover_design) = make_cover(&book.meta, &manifest)?;
        let figure_selection = figures.as_ref().map(|figures| figures.selection());
        let rendition = WholeBookEdition {
            profile_id: &manifest.profile_id,
            options: &manifest.options,
            figures: figure_selection.as_ref(),
        };
        if manifest.compact_waves_credit {
            EpubExporter::validate_compact_waves_caption_credit(&settings, &rendition)?;
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
                || moon_plum_half_title.is_some() || specimen_flow.is_some()
            {
                return Err("compact-waves cannot be combined with chapter openers, paper textures, classical chapters, system messages, Moon Plum or specimen flow".into());
            }
            report["figure_credit_display"] = json!({
                "mode": "compact-waves",
                "asset_key": "met-70033",
                "full_credit": "text/figure-credits.xhtml"
            });
        }
        if let Some(SpecimenFlow::CompactLinear) = specimen_flow {
            EpubExporter::validate_compact_linear_specimen(&settings, &rendition)?;
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
            {
                return Err("compact-linear cannot be combined with chapter openers, paper textures, classical chapters or system messages".into());
            }
            report["specimen_flow"] = json!("compact-linear");
        }
        let moon_plum = moon_plum_half_title.as_deref().map(|relative| {
            let input = editorial_figures::relative_input(&manifest.parent, relative, &["jpg", "jpeg"])?;
            if fs::metadata(&input)?.len() != EpubExporter::MOON_PLUM_HALF_TITLE_BYTES {
                return Err("Moon Plum requires the exact verified local JPEG byte count".into());
            }
            let image = io::bounded(&input, EpubExporter::MOON_PLUM_HALF_TITLE_BYTES)?;
            EpubExporter::validate_moon_plum_half_title(&rendition, &image)?;
            Ok::<_, Box<dyn std::error::Error>>(image)
        }).transpose()?;
        if let Some(image) = &moon_plum {
            report["half_title_artwork"] = json!({
                "asset_key": "cma-1978.49",
                "placement": "after_live_half_title",
                "rights": "CC0-1.0",
                "blake3": abf_ir::content_fingerprint(image)
            });
        }
        let opener_selection = openers
            .as_ref()
            .map(|openers| openers.openers())
            .transpose()?;
        if let Some(selection) = &opener_selection {
            validate_whole_book_approved_opened_edition(
                &book,
                &settings,
                &rendition,
                cover.is_some(),
                selection,
            )?;
        } else {
            validate_whole_book_edition(&book, &settings, &rendition, cover.is_some())?;
        }
        if manifest.compact_scene_credit {
            if chapter_papers.is_some() || manifest.paper_texture.is_some() || manifest.classical_chapters.is_some()
                || moon_plum.is_some() || specimen_flow.is_some()
            {
                return Err("compact-scene-met54400 cannot be combined with paper treatments, classical chapters, Moon Plum or specimen flow".into());
            }
            EpubExporter::validate_compact_scene_caption_credit(&settings, &rendition, opener_selection.as_ref())?;
            report["figure_credit_display"] = json!({
                "mode": "compact-scene-met54400",
                "asset_key": "met-54400",
                "full_credit": "text/figure-credits.xhtml"
            });
        }
        if manifest.hanging_verse_lines {
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
                || moon_plum.is_some() || specimen_flow.is_some()
                || manifest.compact_waves_credit || manifest.compact_scene_credit
            {
                return Err("hanging-continuations requires the text-only centered-gate route without other presentation options".into());
            }
            EpubExporter::validate_hanging_verse_continuations(&book, &settings, &rendition)?;
            report["verse_line_flow"] = json!("hanging-continuations");
        }
        if let Some(pair) = &manifest.plate_commentary {
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
                || moon_plum.is_some() || specimen_flow.is_some() || manifest.hanging_verse_lines
                || manifest.compact_waves_credit || manifest.compact_scene_credit
            {
                return Err("Editorial plate commentary requires plain editorial-spread with an exact archival plate, without other presentation options".into());
            }
            EpubExporter::validate_editorial_plate_commentary(&book, &settings, &rendition, pair)?;
            report["plate_commentary"] = json!({
                "chapter_id": pair.chapter_id, "block_index": pair.block_index,
                "block_fingerprint": pair.block_fingerprint, "asset_key": "cma-1985.71.4"
            });
        }
        if let Some(turns) = &manifest.dialogue_reading_turns {
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
                || moon_plum.is_some() || specimen_flow.is_some() || manifest.hanging_verse_lines
                || manifest.compact_waves_credit || manifest.compact_scene_credit || manifest.plate_commentary.is_some()
                || manifest.public_edition_history.is_some()
            {
                return Err("Dialogue reading width does not combine with alternate whole-book presentation routes".into());
            }
            abf_export::validate_dialogue_reading_turns(&book, &settings, &manifest.profile_id, turns)?;
            report["dialogue_reading_turns"] = json!({
                "selected":turns.len(),"treatment":"reading-width"
            });
        }
        if let Some(history) = &manifest.public_edition_history {
            if openers.is_some() || chapter_papers.is_some() || manifest.paper_texture.is_some()
                || manifest.classical_chapters.is_some() || manifest.system_message_panels
                || moon_plum.is_some() || specimen_flow.is_some() || manifest.hanging_verse_lines
                || manifest.compact_waves_credit || manifest.compact_scene_credit || manifest.plate_commentary.is_some()
            {
                return Err("Public edition history does not combine with alternate whole-book presentation routes".into());
            }
            abf_export::validate_public_edition_history(history)?;
            report["public_edition_history"] = json!({
                "entry_ids": history.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>(),
                "leaf": "text/edition-history.xhtml"
            });
        }
        let paper = manifest
            .paper_texture
            .as_deref()
            .map(|relative| editorial_figures::read_paper_texture(&manifest.parent, relative))
            .transpose()?;
        if let Some(openers) = &openers {
            let mut section = openers.report();
            section["placement"] = json!("before_live_heading");
            report["chapter_openers"] = section;
        }
        if let Some(paper) = &paper {
            report["paper_texture"] = json!({
                "asset_key":"paper-fiber-neutral","source":"ambientCG Paper001","rights":"CC0-1.0",
                "blake3":abf_ir::content_fingerprint(paper),"placement":"chapter_opener_background"
            });
        }
        if let Some(papers) = &chapter_papers { report["chapter_papers"] = papers.report(); }
        report["status"] = json!("plan");
        report["metadata"] = json!(book.meta);
        report["profile_id"] = json!(manifest.profile_id);
        report["requested_roles"] = json!(manifest.options);
        if manifest.system_message_panels { report["system_message_panels"] = json!(true); }
        report["cover_method"] = json!(cover_method);
        if let Some(cover_design) = cover_design {
            report["cover_design"] = cover_design;
        }
        if let Some(figures) = &figures {
            report["figures"] = figures.report();
        }
        if let Some(out) = out {
            let out = io::out(&out, "epub")?;
            let style = StyleCompiler
                .compile(&DesignTokens::default_simple(), &settings)
                .map_err(|errors| format!("cannot compile default styles: {errors:?}"))?;
            let language = book.meta.language.as_deref().unwrap_or("und");
            let exp = EpubExporter::new(style.css, style.body_class, settings, language);
            let stage = Stage::new(out.parent().ok_or("missing whole-book EPUB parent")?)?;
            let file = stage.path();
            if let Some(turns) = &manifest.dialogue_reading_turns {
                exp.export_with_dialogue_reading_turns(&book, cover.as_deref(), &rendition, turns, &file)?;
            } else if let Some(history) = &manifest.public_edition_history {
                exp.export_with_public_edition_history(&book, cover.as_deref(), &rendition, history, &file)?;
            } else if let Some(image) = &moon_plum {
                exp.export_with_moon_plum_half_title(&book, cover.as_deref(), &rendition, image, &file)?;
            } else if manifest.compact_waves_credit {
                exp.export_with_compact_waves_caption_credit(&book, cover.as_deref(), &rendition, &file)?;
            } else if manifest.compact_scene_credit {
                exp.export_with_compact_scene_caption_credit(
                    &book, cover.as_deref(), &rendition, opener_selection, manifest.system_message_panels, &file,
                )?;
            } else if manifest.hanging_verse_lines {
                exp.export_with_hanging_verse_continuations(&book, cover.as_deref(), &rendition, &file)?;
            } else if let Some(pair) = &manifest.plate_commentary {
                exp.export_editorial_plate_commentary(&book, cover.as_deref(), &rendition, pair, &file)?;
            } else if let Some(SpecimenFlow::CompactLinear) = specimen_flow {
                exp.export_with_compact_linear_specimen(&book, cover.as_deref(), &rendition, &file)?;
            } else if let Some(papers) = &chapter_papers {
                let paper_plan = papers.selection();
                if let Some(opener) = &opener_selection {
                    exp.export_with_whole_book_chapter_papers_and_openers(
                        &book, cover.as_deref(), &[], &[], &rendition, &bytes, &paper_plan, opener, &file,
                    )?;
                } else {
                    exp.export_with_whole_book_chapter_papers(
                        &book, cover.as_deref(), &[], &[], &rendition, &bytes, &paper_plan, &file,
                    )?;
                }
            } else { match (manifest.system_message_panels, manifest.classical_chapters.as_ref(), opener_selection.as_ref(), paper.as_deref()) {
                (true, _, openers, texture) => exp.export_narrative_whole_book(
                    &book, cover.as_deref(), &[], &[], &rendition, texture, openers.copied(), &file,
                )?,
                (false, Some(plan), openers, texture) => exp.export_classical_whole_book(
                    &book, cover.as_deref(), &[], &[], &rendition, plan, &bytes, texture, openers.copied(), &file,
                )?,
                (false, None, Some(openers), texture) => exp.export_with_whole_book_and_approved_openers(
                    &book,
                    cover.as_deref(),
                    &[],
                    &[],
                    &rendition,
                    openers,
                    texture,
                    &file,
                )?,
                (false, None, None, Some(texture)) => exp.export_with_whole_book_and_texture(
                    &book,
                    cover.as_deref(),
                    &[],
                    &[],
                    &rendition,
                    texture,
                    &file,
                )?,
                (false, None, None, None) => exp.export_with_whole_book_edition(
                    &book,
                    cover.as_deref(),
                    &[],
                    &[],
                    &rendition,
                    &file,
                )?,
            }; }
            let size = fs::metadata(&file)?.len();
            fs::hard_link(&file, &out)?;
            report["status"] = json!("built_preview");
            report["epub"] = json!(out);
            report["bytes"] = json!(size);
        }
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn make_cover(
    meta: &BookMeta,
    manifest: &Manifest,
) -> Result<(Option<String>, Option<&'static str>, Option<Value>)> {
    match (manifest.options.cover_page, manifest.cover_direction) {
        (false, None) => Ok((None, None, None)),
        (false, Some(_)) => Err("cover_direction requires cover_page to be true".into()),
        (true, None) => {
            if meta.title.chars().count() > 42 {
                return Err(
                    "built-in typographic cover requires a title of at most 42 characters".into(),
                );
            }
            let svg = render_cover(
                meta,
                &CoverOptions {
                    palette: CoverPalette {
                        background: "#E9EEEF".into(),
                        foreground: "#253035".into(),
                        accent: "#495E67".into(),
                    },
                    title_wrap: 8,
                    ..CoverOptions::default()
                },
            );
            Ok((Some(svg), Some("local_typographic"), None))
        }
        (true, Some(direction)) => {
            let cover = render_offline_cover(meta, direction, NarrativeArtwork::OriginalAbstract)?;
            let design = json!({
                "direction":match direction {
                    CoverDirection::ClassicalSpare=>"classical_spare",
                    CoverDirection::NarrativeWindow=>"narrative_window",
                },
                "artwork":match cover.artwork {
                    CoverArtReceipt::OriginalInkGeometry=>"original_ink_geometry",
                    CoverArtReceipt::OriginalAbstract=>"original_abstract",
                    CoverArtReceipt::Met70033=>return Err("unexpected borrowed artwork on original cover".into())
                },
                "title_is_vertical":cover.title_is_vertical,"width":cover.width,"height":cover.height
            });
            Ok((Some(cover.svg), Some("local_original"), Some(design)))
        }
    }
}
