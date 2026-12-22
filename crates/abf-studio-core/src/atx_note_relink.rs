//! Pinned, read-only verification for a single ATX note correction.
use abf_export::{eligible_note_relink_targets, prepare_exact_note_relink, ExactNoteRelinkRequest};
use abf_ir::{content_fingerprint, Chapter, Span};
use abf_layout::LayoutSettings;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Mutex, time::{Duration, Instant}};

use crate::{block_dto, ChapterDto};

pub(crate) const MAX_PINNED: usize = 8;
const TTL: Duration = Duration::from_secs(180);
const MAX_CHAPTER_BYTES: usize = 64 * 1024;
const MAX_BLOCKS: usize = 128;
const STALE: &str = "The selected note review expired or changed. Reimport the Markdown and review it again.";

#[derive(Default)]
pub struct AtxNoteRelinkHost(Mutex<Host>);
#[derive(Default)]
struct Host {
    generation: u32,
    preview: u32,
    active: Option<Session>,
}
struct Session {
    created: Instant,
    chapters: BTreeMap<usize, Chapter>,
    selected: Option<Selected>,
}
struct Selected {
    choice: NoteRelinkChoice,
    preview: NoteRelinkPreview,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteRelinkChoice {
    pub source_chapter_index: usize,
    pub block_index: usize,
    pub normalized_block_utf8: Span,
    pub expected_marker: String,
    pub unresolved_note_id: u32,
    pub target_note_id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteRelinkPreview {
    pub preview_id: u32,
    pub source_chapter_index: usize,
    pub chapter_id: String,
    pub block_index: usize,
    pub normalized_block_utf8: Span,
    pub old_marker: String,
    pub replacement_marker: String,
    pub target_note_id: u32,
    pub block_after_blake3: String,
}

#[derive(Debug, Serialize)]
pub struct NoteRelinkConfirmation {
    pub preview: NoteRelinkPreview,
    pub after_text: String,
}

fn checked_source(chapter: &Chapter, current: &ChapterDto) -> Result<(), String> {
    let size = current.blocks.iter().take(MAX_BLOCKS + 1).fold(
        current.id.len().saturating_add(current.title.len()),
        |size, block| size.saturating_add(block.text.len())
            .saturating_add(block.translation.as_ref().map_or(0, String::len))
            .saturating_add(block.kind.len()),
    );
    if current.blocks.len() > MAX_BLOCKS || size > MAX_CHAPTER_BYTES + 2048
        || chapter.id != current.id || chapter.title != current.title
        || chapter.word_count() != current.word_count || chapter.blocks.len() != current.blocks.len()
        || !chapter.blocks.iter().zip(&current.blocks).all(|(a, b)| block_dto(a) == *b)
    { return Err(STALE.into()); }
    Ok(())
}

fn verify(
    chapter: &Chapter, current: &ChapterDto, choice: &NoteRelinkChoice, preview_id: u32,
) -> Result<(NoteRelinkPreview, String), String> {
    checked_source(chapter, current)?;
    let settings = LayoutSettings::default();
    let eligible = eligible_note_relink_targets(chapter, &settings)
        .map_err(|_| "The selected chapter does not have unambiguous explicit note definitions.".to_string())?;
    let candidate = prepare_exact_note_relink(chapter, &settings, &ExactNoteRelinkRequest {
        expected_chapter_blake3: &eligible.chapter_blake3,
        block_index: choice.block_index,
        normalized_block_utf8: choice.normalized_block_utf8,
        expected_marker: &choice.expected_marker,
        unresolved_note_id: choice.unresolved_note_id,
        selected_target_note_id: choice.target_note_id,
    }).map_err(|_| "This exact marker or target is not eligible for a same-chapter relink.".to_string())?;
    let mut after_text = chapter.blocks[choice.block_index].text.clone();
    let span = candidate.normalized_block_utf8;
    after_text.replace_range(span.start..span.end, &candidate.replacement_marker);
    if content_fingerprint(after_text.as_bytes()) != candidate.block_after_blake3 {
        return Err(STALE.into());
    }
    Ok((NoteRelinkPreview {
        preview_id,
        source_chapter_index: choice.source_chapter_index,
        chapter_id: chapter.id.clone(),
        block_index: candidate.block_index,
        normalized_block_utf8: span,
        old_marker: candidate.old_marker,
        replacement_marker: candidate.replacement_marker,
        target_note_id: choice.target_note_id,
        block_after_blake3: candidate.block_after_blake3,
    }, after_text))
}

impl AtxNoteRelinkHost {
    /// All book imports invalidate any earlier exact correction.
    pub fn begin_import(&self) -> Result<u32, String> {
        let mut host = self.0.lock().map_err(|_| STALE.to_string())?;
        host.active = None;
        host.generation = host.generation.checked_add(1).ok_or(STALE)?;
        Ok(host.generation)
    }

    pub(crate) fn pin(&self, generation: u32, chapters: BTreeMap<usize, Chapter>) -> Result<(), String> {
        if chapters.len() > MAX_PINNED { return Err(STALE.into()); }
        let mut host = self.0.lock().map_err(|_| STALE.to_string())?;
        if host.generation != generation { return Err(STALE.into()); }
        if !chapters.is_empty() {
            host.active = Some(Session { created: Instant::now(), chapters, selected: None });
        }
        Ok(())
    }

    pub fn preview(&self, generation: u32, choice: NoteRelinkChoice, current: &ChapterDto) -> Result<NoteRelinkPreview, String> {
        let mut host = self.0.lock().map_err(|_| STALE.to_string())?;
        if host.generation != generation { return Err(STALE.into()); }
        if host.active.as_ref().is_some_and(|s| s.created.elapsed() >= TTL) { host.active = None; }
        host.preview = host.preview.checked_add(1).ok_or(STALE)?;
        let sequence = host.preview;
        let session = host.active.as_mut().ok_or(STALE)?;
        session.selected = None;
        let chapter = session.chapters.get(&choice.source_chapter_index).ok_or(STALE)?;
        let (preview, _) = verify(chapter, current, &choice, sequence)?;
        session.selected = Some(Selected { choice, preview: preview.clone() });
        Ok(preview)
    }

    pub fn confirm(&self, generation: u32, preview_id: u32, current: &ChapterDto) -> Result<NoteRelinkConfirmation, String> {
        let mut host = self.0.lock().map_err(|_| STALE.to_string())?;
        if host.generation != generation { return Err(STALE.into()); }
        if host.active.as_ref().is_some_and(|s| s.created.elapsed() >= TTL) { host.active = None; }
        let session = host.active.as_mut().ok_or(STALE)?;
        if session.selected.as_ref().is_none_or(|wanted| wanted.preview.preview_id != preview_id) {
            return Err(STALE.into());
        }
        let selected = session.selected.take().ok_or(STALE)?;
        let chapter = session.chapters.get(&selected.choice.source_chapter_index).ok_or(STALE)?;
        let (preview, after_text) = verify(chapter, current, &selected.choice, preview_id)?;
        if preview != selected.preview { return Err(STALE.into()); }
        host.active = None;
        Ok(NoteRelinkConfirmation { preview, after_text })
    }
}