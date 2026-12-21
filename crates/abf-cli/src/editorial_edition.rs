//! Opt-in editorial recipes; preview and apply share the same bounded source and routing.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use abf_export::{
    premium_candidate_ids, validate_premium_candidate, EditorialEdition, EpubExporter,
};
use abf_ir::Book;
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

#[path = "editorial_figures.rs"]
pub(crate) mod editorial_figures;

#[path = "whole_book.rs"]
pub(crate) mod whole_book;

#[derive(clap::Subcommand)]
pub(crate) enum Action {
    /// List only implemented local chapter-preview profile IDs, not the entire catalog.
    Profiles,
    /// List exact chapter IDs and the digest, or preview how a recipe applies. Writes nothing.
    Plan {
        input: PathBuf,
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// List eligible figure anchors for one exact chapter ID (no output).
        #[arg(long)]
        anchor_chapter: Option<String>,
        /// Verify selected approved local figures; requires a recipe.
        #[arg(long, requires = "recipe")]
        figures: Option<PathBuf>,
        /// Verified paper PNG path, relative to the figures manifest. Requires figures.
        #[arg(long, requires = "figures")]
        texture: Option<String>,
        /// Apply a registered chapter-preview profile in place of the recipe styling.
        #[arg(long, requires = "recipe", conflicts_with = "texture")]
        layout_profile: Option<String>,
    },
    /// Apply one reviewed recipe to the exact manuscript bytes and export a new EPUB.
    Build {
        input: PathBuf,
        #[arg(long)]
        recipe: PathBuf,
        /// Publish only explicitly placed, locally verified figures.
        #[arg(long)]
        figures: Option<PathBuf>,
        /// Verified paper PNG path, relative to the figures manifest. Requires figures.
        #[arg(long, requires = "figures")]
        texture: Option<String>,
        /// Apply a registered chapter-preview profile in place of the recipe styling.
        #[arg(long, conflicts_with = "texture")]
        layout_profile: Option<String>,
        #[arg(long)]
        out: PathBuf,
    },
}

pub(crate) fn run(args: Action) -> Result<()> {
    let (input, recipe, out, figures, anchor_chapter, texture, layout_profile) = match args {
        Action::Profiles => {
            let rows = premium_candidate_ids()
                .iter()
                .map(|&id| profile_preview(id))
                .collect::<Vec<_>>();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "schema_version":1,"profiles":rows,"publication_approved":false
                }))?
            );
            return Ok(());
        }
        Action::Plan {
            input,
            recipe,
            figures,
            anchor_chapter,
            texture,
            layout_profile,
        } => (
            input,
            recipe,
            None,
            figures,
            anchor_chapter,
            texture,
            layout_profile,
        ),
        Action::Build {
            input,
            recipe,
            figures,
            out,
            texture,
            layout_profile,
        } => (
            input,
            Some(recipe),
            Some(out),
            figures,
            None,
            texture,
            layout_profile,
        ),
    };
    if let Some(id) = &layout_profile {
        if !premium_candidate_ids().contains(&id.as_str()) {
            return Err("profile has no implemented premium preview mapping; see editorial-edition profiles".into());
        }
    }
    let source = io::input(&input)?;
    if !source
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            ["md", "markdown", "txt", "text"]
                .iter()
                .any(|extension| e.eq_ignore_ascii_case(extension))
        })
    {
        return Err("editorial-edition expects local Markdown or TXT".into());
    }
    let bytes = io::bounded(&source, 8 * 1024 * 1024)?;
    let fingerprint = abf_ir::content_fingerprint(&bytes);
    let (text, _) = abf_ingest::decode(&bytes);
    if text.trim().is_empty() {
        return Err("editorial manuscript is empty".into());
    }
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid source filename")?;
    let (book, _) = abf_ingest::structure::reconstruct(&text, stem);
    if book.chapters.is_empty() || book.chapters.len() > 4096 {
        return Err("editorial manuscript needs 1–4096 chapters".into());
    }
    let (edition, routing) = match recipe {
        Some(recipe) => {
            let (recipe, mapping) = parse_recipe(&recipe, &fingerprint, &book)?;
            (Some(recipe), mapping)
        }
        None => {
            let rows = book
                .chapters
                .iter()
                .map(|chapter| {
                    json!({
                        "chapter_id":chapter.id, "title":chapter.title
                    })
                })
                .collect::<Vec<_>>();
            (None, json!({"chapters":rows}))
        }
    };
    let settings = LayoutSettings::default();
    let figures = figures
        .as_deref()
        .map(|path| editorial_figures::read(path, &fingerprint, &book, &settings))
        .transpose()?;
    let texture = texture
        .as_deref()
        .map(|path| {
            figures
                .as_ref()
                .ok_or("texture requires a figures manifest")?
                .read_texture(path)
        })
        .transpose()?;
    let mut report = json!({
        "schema_version":1,"source_fingerprint_blake3":fingerprint,
        "source_title":book.meta.title,"routing":routing,"status":if out.is_some(){"built"}else{"plan"}
    });
    if let Some(id) = &layout_profile {
        validate_premium_candidate(id, figures.is_some())?;
        report["editorial_baseline_routing"] = report["routing"].take();
        let chapters = book
            .chapters
            .iter()
            .map(|chapter| {
                json!({
                    "chapter_id":chapter.id, "title":chapter.title, "layout_profile":id,
                })
            })
            .collect::<Vec<_>>();
        report["routing"] = json!({"chapters":chapters});
        report["premium_profile"] = profile_preview(id);
    }
    if let Some(chapter_id) = anchor_chapter {
        report["figure_anchors"] = editorial_figures::anchors(&book, &settings, &chapter_id)?;
    }
    if let Some(figures) = &figures {
        report["figures"] = figures.report();
    }
    if let Some(texture) = &texture {
        report["texture"] = json!({
            "asset_key":"paper-fiber-neutral", "rights":"CC0-1.0",
            "blake3":abf_ir::content_fingerprint(texture), "placement":"chapter_opener"
        });
    }
    if let Some(out) = out {
        let out = io::out(&out, "epub")?;
        let style = StyleCompiler
            .compile(&DesignTokens::default_simple(), &settings)
            .map_err(|errors| format!("cannot compile default styles: {errors:?}"))?;
        let language = book.meta.language.as_deref().unwrap_or("zh-CN");
        let exporter = EpubExporter::new(style.css, style.body_class, settings, language);
        let stage = Stage::new(out.parent().ok_or("missing EPUB parent")?)?;
        let file = stage.path();
        let edition = edition.ok_or("build requires a recipe")?;
        if let Some(id) = layout_profile.as_deref() {
            let selection = figures.as_ref().map(|figures| figures.selection());
            exporter.export_with_premium_candidate(
                &book,
                None,
                &[],
                &[],
                id,
                selection.as_ref(),
                &file,
            )?;
        } else {
            match (&figures, &texture) {
                (Some(figures), Some(texture)) => {
                    exporter.export_with_editorial_figures_and_texture(
                        &book,
                        None,
                        &edition,
                        &figures.selection(),
                        texture,
                        &file,
                    )?;
                }
                (Some(figures), None) => {
                    exporter.export_with_editorial_and_figures(
                        &book,
                        None,
                        &edition,
                        &figures.selection(),
                        &file,
                    )?;
                }
                (None, None) => {
                    exporter.export_with_editorial(&book, None, &edition, &file)?;
                }
                (None, Some(_)) => return Err("texture requires figures".into()),
            }
        }
        let written = fs::metadata(&file)?.len();
        fs::hard_link(&file, &out)?;
        report["epub"] = json!(out);
        report["bytes"] = json!(written);
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn requires_figure(id: &str) -> bool {
    validate_premium_candidate(id, false).is_err()
}

fn profile_preview(id: &str) -> Value {
    let catalog = abf_layout::premium_profiles::premium_profile(id);
    json!({
        "id":id, "name_zh":catalog.map(|p| p.name_zh), "name_en":catalog.map(|p| p.name_en),
        "coverage":"chapter_epub_preview", "publication_approved":false,
        "requires_verified_figure":requires_figure(id),
    })
}

fn parse_recipe(path: &Path, digest: &str, book: &Book) -> Result<(EditorialEdition, Value)> {
    let path = io::input(path)?;
    let v: Value = serde_json::from_slice(&io::bounded(&path, 128 * 1024)?)?;
    io::object(
        &v,
        &["schema_version", "source_fingerprint_blake3", "edition"],
    )?;
    if v["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version 1".into());
    }
    if v["source_fingerprint_blake3"].as_str() != Some(digest) {
        return Err("recipe has a stale or invalid source fingerprint; run plan again and review chapter IDs".into());
    }
    let raw = &v["edition"];
    io::object(raw, &["motif", "dialogue", "system", "chapters"])?;
    let rows = raw["chapters"]
        .as_array()
        .filter(|rows| rows.len() <= book.chapters.len())
        .ok_or("chapter overrides must be an array with at most one entry per chapter")?;
    let chapters: BTreeMap<_, _> = book
        .chapters
        .iter()
        .map(|chapter| (chapter.id.as_str(), chapter))
        .collect();
    let mut overrides = BTreeMap::new();
    for row in rows {
        io::object(row, &["chapter_id", "motif"])?;
        let id = row["chapter_id"]
            .as_str()
            .ok_or("chapter_id must be a string")?;
        if !chapters.contains_key(id) {
            return Err(format!("unknown chapter override: {id}").into());
        }
        if overrides.insert(id, &row["motif"]).is_some() {
            return Err(format!("duplicate chapter override: {id}").into());
        }
    }
    let edition: EditorialEdition = serde_json::from_value(raw.clone())?;
    let mapped = book
        .chapters
        .iter()
        .map(|chapter| {
            let override_motif = overrides.get(chapter.id.as_str());
            json!({
                "chapter_id":chapter.id,"title":chapter.title,
                "motif":override_motif.copied().unwrap_or(&raw["motif"]),
                "overridden":override_motif.is_some(),
            })
        })
        .collect::<Vec<_>>();
    Ok((
        edition,
        json!({"dialogue":raw["dialogue"],"system":raw["system"],"chapters":mapped}),
    ))
}

struct Stage(PathBuf);

impl Stage {
    fn new(parent: &Path) -> Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let path = parent.join(format!(
                ".abf-editorial-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err("unable to reserve editorial EPUB staging directory".into())
    }
    fn path(&self) -> PathBuf {
        self.0.join("edition.epub")
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path());
        let _ = fs::remove_dir(&self.0);
    }
}
