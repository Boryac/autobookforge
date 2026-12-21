//! Versioned standalone Studio draft handoff. No project/asset references are opened.

use crate::BookAst;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const FORMAT: &str = "autobookforge.studio-draft";
const VERSION: u32 = 1;
const EXTENSION: &str = "abfstudio";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_CHAPTERS: usize = 10_000;
const MAX_BLOCKS: usize = 100_000;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredDraftStyle {
    pub preset: String,
    pub category: String,
    pub template: Option<String>,
    pub base_font_size: Option<u16>,
    pub vertical: bool,
    pub enable_ruby: bool,
    pub enable_bilingual: bool,
    pub palette: usize,
    pub colophon: bool,
    pub title_page: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioDraft {
    format: String,
    version: u32,
    pub manuscript: BookAst,
    pub style: StoredDraftStyle,
}

fn draft_path(value: &str) -> Result<&Path, String> {
    let path = Path::new(value);
    if !path.is_absolute()
        || !path.extension().and_then(|part| part.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
        || path.components().any(|part| matches!(part, Component::ParentDir))
    {
        return Err("use an absolute path ending in .abfstudio".into());
    }
    let name = path.file_name().and_then(|value| value.to_str()).unwrap_or_default();
    if name.is_empty() || name.contains(':') || name.chars().any(char::is_control) {
        return Err("invalid draft filename".into());
    }
    reject_unc(path)?;
    Ok(path)
}

fn reject_unc(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if matches!(path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::UNC(_, _) | std::path::Prefix::VerbatimUNC(_, _))
    ) {
        return Err("choose a local folder, not a network share".into());
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

fn validate(draft: &StudioDraft) -> Result<(), String> {
    if draft.version != VERSION || draft.format != FORMAT {
        return Err("unsupported Studio draft format or version".into());
    }
    let book = &draft.manuscript;
    if book.title.trim().is_empty() || book.chapters.is_empty() || book.chapters.len() > MAX_CHAPTERS {
        return Err("draft must contain a title and a supported chapter count".into());
    }
    let mut ids = HashSet::new();
    let mut count = 0usize;
    let mut text = book.title.len();
    for chapter in &book.chapters {
        if chapter.id.trim().is_empty() || !ids.insert(&chapter.id) || chapter.title.trim().is_empty() {
            return Err("chapter IDs must be unique and all chapters need a title".into());
        }
        count = count.saturating_add(chapter.blocks.len());
        text = text.saturating_add(chapter.id.len()).saturating_add(chapter.title.len());
        for block in &chapter.blocks {
            text = text.saturating_add(block.text.len()).saturating_add(block.translation.as_deref().unwrap_or_default().len());
        }
        if count > MAX_BLOCKS || text as u64 > MAX_BYTES {
            return Err("draft exceeds Studio size limits".into());
        }
    }
    let mut volume_ids = HashSet::new();
    let mut members = HashSet::new();
    if book.studio_volumes.len() > 200 {
        return Err("draft has too many Studio volumes".into());
    }
    for volume in &book.studio_volumes {
        if volume.id.is_empty() || volume.id.len() > 48 || !volume.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !volume_ids.insert(&volume.id) || volume.name.trim().is_empty() || volume.name.len() > 400
            || volume.name.chars().any(char::is_control)
            || volume.chapter_ids.iter().any(|id| !ids.contains(id) || !members.insert(id))
        {
            return Err("invalid Studio volume or chapter membership".into());
        }
    }
    let identifier = |name: &str| name.len() <= 120 && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    let style = &draft.style;
    if !identifier(&style.preset) || style.preset.is_empty() || !identifier(&style.category)
        || style.template.as_deref().is_some_and(|value| !identifier(value))
        || style.base_font_size.is_some_and(|size| !(6..=72).contains(&size))
        || style.palette > 5
    {
        return Err("unsupported Studio layout settings in draft".into());
    }
    Ok(())
}

struct OwnTemporaryFile(PathBuf);
impl Drop for OwnTemporaryFile {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

pub fn save_studio_draft(path: &str, manuscript: BookAst, style: StoredDraftStyle) -> Result<String, String> {
    let target = draft_path(path)?;
    let draft = StudioDraft { format: FORMAT.into(), version: VERSION, manuscript, style };
    validate(&draft)?;
    let bytes = serde_json::to_vec(&draft).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES { return Err("draft exceeds Studio size limits".into()); }
    let dir = fs::canonicalize(target.parent().ok_or("choose an existing destination folder")?)
        .map_err(|error| error.to_string())?;
    reject_unc(&dir)?;
    let destination = dir.join(target.file_name().ok_or("missing destination filename")?);
    let number = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = dir.join(format!(".abf-studio-draft-{}-{number}.tmp", std::process::id()));
    let mut out = OpenOptions::new().write(true).create_new(true).open(&temporary)
        .map_err(|error| error.to_string())?;
    let temporary = OwnTemporaryFile(temporary);
    let flushed = out.write_all(&bytes).and_then(|()| out.sync_all());
    drop(out);
    flushed.map_err(|error| error.to_string())?;
    // A synced sibling hard link publishes the complete file in one create-only step.
    // Do not fall back to rename or copy: rename can clobber; copy exposes a partial file.
    fs::hard_link(&temporary.0, &destination).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            "destination already exists; choose a new name".to_owned()
        } else {
            format!("could not save atomically; choose a local folder on a supported filesystem: {error}")
        }
    })?;
    Ok(target.display().to_string())
}

pub fn open_studio_draft(path: &str) -> Result<StudioDraft, String> {
    let target = draft_path(path)?;
    let metadata = fs::symlink_metadata(target).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > MAX_BYTES {
        return Err("invalid or oversized Studio draft file".into());
    }
    reject_unc(&fs::canonicalize(target).map_err(|error| error.to_string())?)?;
    let mut bytes = Vec::new();
    File::open(target).map_err(|error| error.to_string())?.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES { return Err("draft exceeds Studio size limits".into()); }
    let draft = serde_json::from_slice::<StudioDraft>(&bytes).map_err(|error| error.to_string())?;
    validate(&draft)?;
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockDto, ChapterDto};

    #[test]
    fn studio_draft_round_trip_is_atomic_and_no_clobber() {
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("abf_studio_draft_test_{}-{seq}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let fixture = Fixture(dir);
        let source = fixture.0.join("source.epub");
        let bookfile = fixture.0.join("Bookfile.toml");
        fs::write(&source, b"original-publication-fixture").unwrap();
        fs::write(&bookfile, b"project-fixture").unwrap();
        let target = fixture.0.join("reviewed.abfstudio");
        let path = target.to_str().unwrap();
        let book = BookAst {
            studio_volumes: vec![crate::StudioVolume { id: "volume-1".into(), name: "Volume A".into(), chapter_ids: vec!["stable-chapter".into()] }],
            title: "已核对书稿".into(), rights: Some("Fixture owner".into()), source_kind: "epub".into(), total_blocks: 1, word_count: 4,
            chapters: vec![ChapterDto { id: "stable-chapter".into(), title: "已改目录".into(), word_count: 4, blocks: vec![BlockDto {
                kind: "paragraph".into(), text: "试排正文".into(), level: None, translation: Some("Translated sample".into()),
            }]}],
            ..Default::default()
        };
        let style = StoredDraftStyle {
            preset: "classic".into(), category: "novel".into(), template: Some("light-novel".into()), base_font_size: Some(16),
            vertical: false, enable_ruby: true, enable_bilingual: true, palette: 1, colophon: true, title_page: None,
        };
        save_studio_draft(path, book.clone(), style.clone()).unwrap();
        let restored = open_studio_draft(path).unwrap();
        assert_eq!(restored.manuscript, book);
        assert_eq!(restored.style, style);
        let mut legacy = serde_json::to_value(&restored).unwrap();
        legacy["manuscript"].as_object_mut().unwrap().remove("studio_volumes");
        let original_v1: StudioDraft = serde_json::from_value(legacy).unwrap();
        assert!(validate(&original_v1).is_ok());
        assert!(original_v1.manuscript.studio_volumes.is_empty());
        let mut invalid = restored.clone();
        invalid.manuscript.studio_volumes.push(crate::StudioVolume { id: "volume-2".into(), name: "Other".into(), chapter_ids: vec!["stable-chapter".into()] });
        assert!(validate(&invalid).is_err());
        invalid.manuscript.studio_volumes[1].chapter_ids[0] = "unknown".into();
        assert!(validate(&invalid).is_err());
        assert_eq!(crate::ast_to_book(&book), crate::ast_to_book(&original_v1.manuscript));
        let mut changed = book.clone();
        changed.title = "Do not overwrite".into();
        assert!(save_studio_draft(path, changed, style.clone()).is_err());
        assert_eq!(open_studio_draft(path).unwrap().manuscript, book);
        assert!(save_studio_draft(source.to_str().unwrap(), book.clone(), style.clone()).is_err());
        assert!(save_studio_draft(bookfile.to_str().unwrap(), book, style).is_err());
        assert_eq!(fs::read(source).unwrap(), b"original-publication-fixture");
        assert_eq!(fs::read(bookfile).unwrap(), b"project-fixture");
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 3);
        let draft = open_studio_draft(path).unwrap();
        let mut opts = crate::BuildOptions { emit_artwork: false,
            out_dir: fixture.0.join("export").to_string_lossy().into_owned(), ..Default::default() };
        let normal = crate::build_from_ast(&draft.manuscript, &opts).unwrap();
        let epub = normal.epub.unwrap();
        let flat_bytes = fs::read(&epub).unwrap();
        opts.epub_volume_toc = true;
        let nested = crate::build_from_ast(&draft.manuscript, &opts).unwrap();
        assert!(!nested.cache_hit);
        assert_eq!(nested.epub.as_deref(), Some(epub.as_str()));
        assert_ne!(fs::read(&epub).unwrap(), flat_bytes);
        assert!(crate::build_from_ast(&draft.manuscript, &opts).unwrap().cache_hit);
        assert_eq!(open_studio_draft(path).unwrap().manuscript, draft.manuscript);
    }
}
