//! User-selected local art recipe; no default lookup, network, or generated images.
use std::path::{Path, PathBuf};

use abf_export::{
    figure_block_fingerprint, met_figure_asset_key, validate_met_figure_edition,
    ApprovedChapterOpener, ChapterOpenerAsset, FigurePlacement, MetFigureEdition,
    MET_54400_SOURCE_SHA256, MIN_ZHEN_PRINT_BYTES, MIN_ZHEN_PRINT_SOURCE_SHA256, CHURCH_FERN_SCREEN_BYTES, CHURCH_FERN_SCREEN_SHA256,
};
use abf_ir::Book;
use abf_layout::LayoutSettings;
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

pub(crate) struct LocalFigures {
    asset_key: &'static str,
    pub(super) placements: Vec<FigurePlacement>,
    pub(super) bytes: Vec<u8>,
    pub(super) root: PathBuf,
}

impl LocalFigures {
    pub(crate) fn selection(&self) -> MetFigureEdition<'_> {
        MetFigureEdition {
            bytes: &self.bytes,
            placements: &self.placements,
        }
    }

    pub(super) fn openers(&self) -> Result<ApprovedChapterOpener<'_>> {
        let asset = ChapterOpenerAsset::from_key(self.asset_key)
            .ok_or("unknown approved opener asset key")?;
        Ok(ApprovedChapterOpener {
            asset,
            bytes: &self.bytes,
            placements: &self.placements,
        })
    }

    pub(super) fn read_texture(&self, relative: &str) -> Result<Vec<u8>> {
        read_paper_texture(&self.root, relative)
    }

    pub(super) fn report(&self) -> Value {
        json!({
            "asset_key":self.asset_key,
            "source_sha256":if self.asset_key == "met-54400" { Some(MET_54400_SOURCE_SHA256) } else if self.asset_key == "cma-1985.71.4" { Some(MIN_ZHEN_PRINT_SOURCE_SHA256) } else if self.asset_key == "smithsonian-1917-4-431-b-screen" { Some(CHURCH_FERN_SCREEN_SHA256) } else { ChapterOpenerAsset::from_key(self.asset_key).map(ChapterOpenerAsset::source_sha256) },
            "rights":"CC0-1.0",
            "placements":self.placements
        })
    }
}

pub(super) fn read(
    path: &Path,
    digest: &str,
    book: &Book,
    settings: &LayoutSettings,
) -> Result<LocalFigures> {
    read_checked(path, digest, book, settings, Role::EditorialBody)
}

pub(crate) fn read_for_whole_book(
    path: &Path,
    digest: &str,
    book: &Book,
    settings: &LayoutSettings,
) -> Result<LocalFigures> {
    read_checked(path, digest, book, settings, Role::WholeBody)
}

pub(super) fn read_for_chapter_openers(
    path: &Path,
    digest: &str,
    book: &Book,
    settings: &LayoutSettings,
) -> Result<LocalFigures> {
    read_checked(path, digest, book, settings, Role::ChapterOpener)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    EditorialBody,
    WholeBody,
    ChapterOpener,
}

pub(super) fn read_paper_texture(root: &Path, relative: &str) -> Result<Vec<u8>> {
    let path = relative_input(root, relative, &["png"])?;
    let bytes = io::bounded(&path, 128 * 1024)?;
    abf_export::validate_editorial_texture(&bytes)?;
    Ok(bytes)
}

fn read_checked(
    path: &Path,
    digest: &str,
    book: &Book,
    settings: &LayoutSettings,
    role: Role,
) -> Result<LocalFigures> {
    let manifest = local_input(path)?;
    let v: Value = serde_json::from_slice(&io::bounded(&manifest, 128 * 1024)?)?;
    io::object(
        &v,
        &[
            "schema_version",
            "source_fingerprint_blake3",
            "asset_key",
            "image",
            "placements",
        ],
    )?;
    if v["schema_version"].as_u64() != Some(1) {
        return Err("expected figure schema_version 1".into());
    }
    if v["source_fingerprint_blake3"].as_str() != Some(digest) {
        return Err(
            "figures have a stale or invalid source fingerprint; inspect the revised anchors"
                .into(),
        );
    }
    let key = v["asset_key"]
        .as_str()
        .ok_or("asset_key must be an explicit approved ID")?;
    let (declared, limit) = if role == Role::ChapterOpener {
        let asset = ChapterOpenerAsset::from_key(key)
            .ok_or("unknown opener asset key; choose an exact registered chapter opener")?;
        (asset.key(), asset.input_limit())
    } else {
        match key {
            "met-70033" => ("met-70033", 768_168),
            "met-54400" if role == Role::WholeBody => ("met-54400", 3_507_546),
            "cma-1985.71.4" if role == Role::WholeBody => ("cma-1985.71.4", MIN_ZHEN_PRINT_BYTES),
            "smithsonian-1917-4-431-b-screen" if role == Role::WholeBody => ("smithsonian-1917-4-431-b-screen", CHURCH_FERN_SCREEN_BYTES),
            _ if role == Role::EditorialBody => {
                return Err("unknown figure asset key; expected met-70033".into())
            }
            _ => return Err("unknown whole-book body figure key; choose an exact registered asset".into()),
        }
    };
    let rows = v["placements"]
        .as_array()
        .filter(|rows| (1..=64).contains(&rows.len()))
        .ok_or("provide 1–64 explicit figure placements")?;
    let mut placements = Vec::with_capacity(rows.len());
    for row in rows {
        io::object(
            row,
            &[
                "chapter_id",
                "block_index",
                "block_fingerprint",
                "alt",
                "caption",
            ],
        )?;
        let caption = &row["caption"];
        if caption.as_str() != Some("omitted") {
            io::object(caption, &["text"])?;
        }
        placements.push(serde_json::from_value(row.clone())?);
    }
    let relative = v["image"]
        .as_str()
        .ok_or("image must be a safe relative filename string")?;
    let parent = manifest
        .parent()
        .ok_or("figure manifest parent is missing")?;
    let asset_path = relative_input(parent, relative, &["jpg", "jpeg"])?;
    let bytes = io::bounded(&asset_path, limit)?;
    let asset_key = if role == Role::ChapterOpener {
        declared
    } else if role == Role::WholeBody {
        abf_export::whole_book_figure_asset_key(&bytes)?
    } else {
        met_figure_asset_key(&bytes)?
    };
    if asset_key != declared {
        return Err("declared figure asset key does not match exact verified local image".into());
    }
    let figures = LocalFigures {
        asset_key,
        bytes,
        placements,
        root: parent.to_path_buf(),
    };
    if role == Role::ChapterOpener {
        abf_export::validate_approved_chapter_openers(book, settings, &figures.openers()?)?;
    } else if role == Role::WholeBody {
        abf_export::validate_whole_book_figures(book, settings, &figures.selection())?;
    } else {
        validate_met_figure_edition(book, settings, &figures.selection())?;
    }
    Ok(figures)
}

pub(super) fn relative_input(root: &Path, relative: &str, extensions: &[&str]) -> Result<PathBuf> {
    if relative.len() > 1024
        || !relative.split('/').all(io::safe_part)
        || !Path::new(relative)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                extensions
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
    {
        return Err(
            "asset must be a supported filename safely relative to the figure manifest".into(),
        );
    }
    let joined = local_input(&root.join(relative))?;
    if !joined.starts_with(root) {
        return Err("asset escapes the figure manifest folder".into());
    }
    Ok(joined)
}

fn local_input(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    local_drive(&absolute)?;
    let canonical = io::input(&absolute)?;
    local_drive(&canonical)?;
    Ok(canonical)
}

#[cfg(windows)]
fn local_drive(path: &Path) -> Result<()> {
    use std::path::{Component, Prefix};
    let disk = match path.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(disk) | Prefix::VerbatimDisk(disk) => disk,
            _ => {
                return Err("figure files must be on a local drive, not UNC or device paths".into())
            }
        },
        _ => return Err("figure files must be on a local drive".into()),
    };
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let root = [u16::from(disk), u16::from(b':'), 92, 0];
    // Fixed, removable, optical and RAM drives are local. No mapped network drive.
    if matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
        Ok(())
    } else {
        Err("figure files must be on a local drive, not UNC or a mapped network drive".into())
    }
}

#[cfg(not(windows))]
fn local_drive(_path: &Path) -> Result<()> {
    Ok(())
}

pub(super) fn anchors(book: &Book, settings: &LayoutSettings, chapter_id: &str) -> Result<Value> {
    anchors_for_asset(book, settings, chapter_id, "met-70033")
}

pub(super) fn anchors_for_asset(
    book: &Book,
    settings: &LayoutSettings,
    chapter_id: &str,
    asset_key: &str,
) -> Result<Value> {
    let chapter = book
        .chapters
        .iter()
        .find(|chapter| chapter.id == chapter_id)
        .ok_or("unknown anchor chapter ID")?;
    if chapter.blocks.len() > 4096 {
        return Err("anchor chapter exceeds the 4096 block listing limit".into());
    }
    let candidates = match asset_key {
        "met-70033" => abf_export::figure_anchor_candidates(chapter, settings),
        "met-54400" => abf_export::scene_figure_anchor_candidates(chapter, settings),
        "cma-1985.71.4" | "smithsonian-1917-4-431-b-screen" => abf_export::archival_figure_anchor_candidates(chapter, settings),
        _ => return Err("unknown body figure anchor key; choose an exact registered asset".into()),
    };
    let rows = candidates
        .into_iter()
        .map(|(index, block)| {
            json!({
                "block_index":index,"block_fingerprint":figure_block_fingerprint(block),
                "excerpt":block.text.chars().take(64).collect::<String>()
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"chapter_id":chapter.id,"entries":rows}))
}
