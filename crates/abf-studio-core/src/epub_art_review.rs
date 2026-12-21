//! Read-only Studio projection of one opted-in EPUB archive read.
use abf_ingest::epub::{read_epub_art, EpubArtManifest};
use serde::Serialize;
use std::{collections::BTreeMap, path::{Component, Path}};

use crate::{book_to_ast, BookAst};

const PREVIEW_ROWS: usize = 24;
const ALT_CHARS: usize = 120;
const CAPTION_CHARS: usize = 160;

#[derive(Serialize)]
pub struct EpubIntake {
    pub manuscript: BookAst,
    pub artwork: ArtworkInventory,
}

#[derive(Serialize)]
pub struct ArtworkInventory {
    pub cover: Option<String>,
    pub image_count: usize,
    pub placement_count: usize,
    pub omissions: BTreeMap<&'static str, usize>,
    pub images: Vec<ArtworkImage>,
    pub placements: Vec<ArtworkPlacement>,
}

#[derive(Serialize)]
pub struct ArtworkImage {
    pub name: String,
    pub media_type: &'static str,
    pub size_bytes: usize,
}

#[derive(Serialize)]
pub struct ArtworkPlacement {
    pub name: String,
    pub spine_position: usize,
    pub body_image_position: usize,
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_caption: Option<String>,
}

fn caption_preview(text: String) -> Option<String> {
    let mut safe = text.chars().filter(|c| !c.is_control() && !matches!(c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    let filtered: String = safe.by_ref().take(CAPTION_CHARS).collect();
    let truncated = safe.next().is_some();
    let lower = filtered.to_ascii_lowercase();
    if filtered.trim().is_empty() || ["://", "www.", "data:", "file:", "mailto:", "src=", "href="]
        .iter().any(|marker| lower.contains(marker)) {
        return None;
    }
    let mut preview = filtered;
    if truncated { preview.push('\u{2026}'); }
    Some(preview)
}

fn project(manifest: EpubArtManifest) -> ArtworkInventory {
    let mut captions = BTreeMap::<(usize, usize), Option<String>>::new();
    for caption in manifest.captions {
        let key = (caption.spine_index, caption.image_index);
        let value = if caption.status == "source_declared_unverified" {
            caption_preview(caption.source_text)
        } else { None };
        // A duplicate sidecar address is ambiguous; never silently choose one.
        captions.entry(key).and_modify(|text| *text = None).or_insert(value);
    }
    ArtworkInventory {
        cover: manifest.cover,
        image_count: manifest.images.len(),
        placement_count: manifest.placements.len(),
        omissions: manifest.omitted,
        images: manifest.images.into_iter().take(PREVIEW_ROWS).map(|image| ArtworkImage {
            name: image.filename, media_type: image.media_type, size_bytes: image.bytes,
        }).collect(),
        placements: manifest.placements.into_iter().take(PREVIEW_ROWS).map(|item| ArtworkPlacement {
            name: item.filename,
            spine_position: item.spine_index + 1,
            body_image_position: item.image_index + 1,
            source_caption: captions.remove(&(item.spine_index, item.image_index)).flatten(),
            alt: item.alt.filter(|alt| {
                let lower = alt.to_ascii_lowercase();
                !["://", "www.", "data:", "file:", "mailto:", "src=", "href="].iter().any(|marker| lower.contains(marker))
            }).map(|alt| {
                let mut chars = alt.chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
                let mut preview: String = chars.by_ref().take(ALT_CHARS).collect();
                if chars.next().is_some() { preview.push('\u{2026}'); }
                preview
            }),
        }).collect(),
    }
}

pub fn inspect_epub_art(path: &str) -> Result<EpubIntake, String> {
    let path = Path::new(path);
    if !path.is_absolute()
        || path.components().any(|part| matches!(part, Component::ParentDir))
        || !path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
    {
        return Err("Choose an absolute path to a local .epub file.".into());
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))) {
        return Err("Artwork inventory requires a local drive path, not a network or device path.".into());
    }
    let meta = std::fs::symlink_metadata(path).map_err(|_| "Could not open the selected EPUB file.")?;
    if !meta.is_file() {
        return Err("Choose an ordinary .epub file.".into());
    }
    let bundle = read_epub_art(path).map_err(|_| "Could not inspect EPUB artwork. Retry without the artwork option to import text only.")?;
    Ok(EpubIntake {
        manuscript: book_to_ast(&bundle.book, "epub", None, None),
        artwork: project(bundle.manifest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_archive_yields_same_manuscript_and_path_free_artwork() {
        // Preserve native drive syntax while avoiding lexical traversal in the command argument.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .join("abf-cli/tests/fixtures/local-raster-fixture.epub");
        let intake = inspect_epub_art(path.to_str().unwrap()).unwrap();
        let ordinary = crate::ingest_book(path.to_str().unwrap()).unwrap();
        assert_eq!(serde_json::to_value(ordinary).unwrap(), serde_json::to_value(&intake.manuscript).unwrap());
        assert_eq!(intake.manuscript.title, "Local raster fixture");
        assert_eq!(intake.artwork.cover.as_deref(), Some("image-0001.png"));
        assert_eq!(intake.artwork.image_count, 1);
        assert_eq!(intake.artwork.placement_count, 2);
        assert_eq!(intake.artwork.placements[0].spine_position, 1);
        let data = serde_json::to_value(&intake.artwork).unwrap();
        assert!(data["placements"][0].get("source_member").is_none());
        assert!(data["placements"][0].get("source_caption").is_none());
        assert!(data["images"][0].get("manifest_id").is_none());
        assert!(!data.to_string().contains("https://"));
        assert!(inspect_epub_art("https://example.com/book.epub").is_err());
    }

    #[test]
    fn captions_join_only_by_exact_occurrence_and_remain_bounded_unverified_text() {
        use abf_ingest::epub::{EpubArtCaption, EpubArtPlacement};
        let caption = |spine_index, image_index, source_text: String| EpubArtCaption {
            spine_index, image_index, source_text, status: "source_declared_unverified",
        };
        let manifest = EpubArtManifest {
            placements: (0..30).map(|image_index| EpubArtPlacement {
                filename: "image-0001.png".into(), source_member: "private.html".into(),
                spine_index: 1, image_index, source_id: None, alt: Some("Original alt".into()),
            }).collect(),
            captions: vec![
                caption(1, 1, "\u{56fe}\u{6ce8}\u{ff1a}\u{300a}\u{7b80}\u{62a5}\u{300b}\u{202e} <em>\u{539f}\u{523b}</em>\u{1f642}".into()),
                caption(1, 2, "\u{56fe}".repeat(300)),
                caption(1, 3, "Source at https://example.invalid/private".into()),
                caption(1, 4, "Ambiguous first".into()),
                caption(1, 4, "Ambiguous second".into()),
                caption(999, 0, "Unmatched same occurrence".into()),
                caption(1, 26, "Offscreen caption not returned".into()),
            ],
            ..EpubArtManifest::default()
        };
        let inventory = project(manifest);
        assert_eq!(inventory.placement_count, 30);
        assert_eq!(inventory.placements.len(), 24);
        assert!(inventory.placements[0].source_caption.is_none());
        assert_eq!(inventory.placements[1].source_caption.as_deref(), Some("\u{56fe}\u{6ce8}\u{ff1a}\u{300a}\u{7b80}\u{62a5}\u{300b} <em>\u{539f}\u{523b}</em>\u{1f642}"));
        assert_eq!(inventory.placements[1].alt.as_deref(), Some("Original alt"));
        assert_eq!(inventory.placements[2].source_caption.as_deref().unwrap().chars().count(), CAPTION_CHARS + 1);
        assert!(inventory.placements[2].source_caption.as_deref().unwrap().ends_with('\u{2026}'));
        assert!(inventory.placements[3].source_caption.is_none());
        assert!(inventory.placements[4].source_caption.is_none());
        let data = serde_json::to_string(&inventory).unwrap();
        assert!(!data.contains("private") && !data.contains("Offscreen"));
    }

    #[test]
    fn preview_bounds_do_not_change_totals() {
        use abf_ingest::epub::{EpubArtImage, EpubArtPlacement};
        let manifest = EpubArtManifest {
            images: (0..30).map(|_| EpubArtImage { filename: "image-0001.png".into(), source_member: "private.png".into(),
                manifest_id: "private-id".into(), media_type: "image/png", bytes: 42, blake3: String::new() }).collect(),
            placements: (0..40).map(|_| EpubArtPlacement { filename: "image-0001.png".into(), source_member: "private.html".into(),
                spine_index: 42, image_index: 1, source_id: None, alt: Some(format!("{}\u{202e}", "x".repeat(300))) }).collect(),
            omitted: BTreeMap::from([("remote_or_unsafe", 7)]), ..EpubArtManifest::default()
        };
        let inventory = project(manifest);
        assert_eq!((inventory.image_count, inventory.images.len()), (30, 24));
        assert_eq!((inventory.placement_count, inventory.placements.len()), (40, 24));
        assert_eq!(inventory.placements[0].spine_position, 43);
        assert_eq!(inventory.placements[0].alt.as_ref().unwrap().chars().count(), 121);
        assert_eq!(inventory.omissions["remote_or_unsafe"], 7);
    }
}
