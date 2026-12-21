//! Durable local paragraph translation memory (one sidecar per book).
//! Only current, explicitly reviewed translations are ready for export;
//! source revisions never silently promote an older translation.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[path = "translation_exchange.rs"]
mod exchange;
pub use exchange::{
    ExchangeEdit, ExchangeError, ExchangeHandoff, ExchangeKey, ExchangePreview, ExchangeReturn,
    ExchangeSelection,
};

#[path = "translation_reuse.rs"]
mod reuse;
pub use reuse::{suggest_exact_translation_reuse, TranslationReuseQuery, TranslationReuseResult, TranslationReuseRow, TranslationReuseQueryFile, MAX_REUSE_SNAPSHOT_BYTES};

#[path = "translation_tmx.rs"]
mod tmx;
pub use tmx::{export_reviewed_tmx, ReviewedTmx, TmxSelection, TmxUnit};

#[path = "translation_projection.rs"]
mod projection;
pub use projection::{project_reviewed_bilingual, BilingualSelection, BilingualUnit};

pub const TRANSLATION_MEMORY_FILE: &str = ".abf-translation-memory.json";

#[derive(Debug, Error)]
pub enum TranslationError {
    #[error("translation memory I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid translation memory JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid translation memory operation: {0}")]
    Invalid(&'static str),
    #[error("unknown paragraph: {0}")]
    MissingParagraph(String),
    #[error("source revision changed; refresh the paragraph before editing or reviewing")]
    StaleRevision,
    #[error("the exact draft being reviewed changed")]
    DraftChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationStatus {
    Draft,
    Reviewed,
    Stale,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TranslationView<'a> {
    pub text: &'a str,
    pub source_revision: u64,
    pub status: TranslationStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Translation {
    text: String,
    source_revision: u64,
    reviewed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Paragraph {
    source_language: String,
    source_revision: u64,
    fingerprint: String,
    #[serde(deserialize_with = "reuse::unique_map")]
    translations: BTreeMap<String, Translation>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationMemory {
    #[serde(deserialize_with = "reuse::unique_map")]
    paragraphs: BTreeMap<String, Paragraph>,
}

impl TranslationMemory {
    pub fn load(project_dir: &Path) -> Result<Self, TranslationError> {
        let bytes = match fs::read(project_dir.join(TRANSLATION_MEMORY_FILE)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let memory: Self = serde_json::from_slice(&bytes)?;
        memory.validate()?;
        Ok(memory)
    }

    /// Atomically replace the single-writer sidecar; never writes manuscripts.
    pub fn save(&self, project_dir: &Path) -> Result<(), TranslationError> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let tmp = project_dir.join(format!(
            "{TRANSLATION_MEMORY_FILE}.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let written = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let result =
            written.and_then(|_| fs::rename(&tmp, project_dir.join(TRANSLATION_MEMORY_FILE)));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(Into::into)
    }

    /// Register an opaque stable paragraph ID and a monotonically increasing
    /// source revision. Stores a content fingerprint instead of source prose.
    pub fn set_source(
        &mut self,
        id: &str,
        source_language: &str,
        revision: u64,
        source_text: &str,
    ) -> Result<(), TranslationError> {
        if id.trim().is_empty() || revision == 0 {
            return Err(TranslationError::Invalid(
                "blank paragraph ID or zero source revision",
            ));
        }
        let source_language = language(source_language)?;
        let fingerprint = blake3::hash(source_text.as_bytes()).to_hex().to_string();
        if let Some(paragraph) = self.paragraphs.get_mut(id) {
            if revision < paragraph.source_revision
                || (revision == paragraph.source_revision
                    && (paragraph.fingerprint != fingerprint
                        || paragraph.source_language != source_language))
            {
                return Err(TranslationError::StaleRevision);
            }
            if paragraph.translations.contains_key(&source_language) {
                return Err(TranslationError::Invalid(
                    "source language matches an existing target",
                ));
            }
            paragraph.source_language = source_language;
            paragraph.source_revision = revision;
            paragraph.fingerprint = fingerprint;
        } else {
            self.paragraphs.insert(
                id.to_owned(),
                Paragraph {
                    source_language,
                    source_revision: revision,
                    fingerprint,
                    translations: BTreeMap::new(),
                },
            );
        }
        Ok(())
    }

    pub fn set_draft(
        &mut self,
        id: &str,
        target: &str,
        revision: u64,
        text: &str,
    ) -> Result<(), TranslationError> {
        let target = language(target)?;
        let paragraph = self.current_mut(id, revision)?;
        if text.trim().is_empty() || target == paragraph.source_language {
            return Err(TranslationError::Invalid(
                "blank translation or target matches source",
            ));
        }
        if paragraph
            .translations
            .get(&target)
            .is_some_and(|draft| draft.text == text && draft.source_revision == revision)
        {
            return Ok(());
        }
        paragraph.translations.insert(
            target,
            Translation {
                text: text.to_owned(),
                source_revision: revision,
                reviewed: false,
            },
        );
        Ok(())
    }

    /// Approves exactly the current source revision and draft the editor saw.
    pub fn review(
        &mut self,
        id: &str,
        target: &str,
        revision: u64,
        expected_text: &str,
    ) -> Result<(), TranslationError> {
        let target = language(target)?;
        let paragraph = self.current_mut(id, revision)?;
        let draft = paragraph
            .translations
            .get_mut(&target)
            .filter(|draft| draft.source_revision == revision && draft.text == expected_text)
            .ok_or(TranslationError::DraftChanged)?;
        draft.reviewed = true;
        Ok(())
    }

    pub fn get(&self, id: &str, target: &str) -> Option<TranslationView<'_>> {
        let paragraph = self.paragraphs.get(id)?;
        let entry = paragraph.translations.get(&language(target).ok()?)?;
        Some(TranslationView {
            text: &entry.text,
            source_revision: entry.source_revision,
            status: if entry.source_revision != paragraph.source_revision {
                TranslationStatus::Stale
            } else if entry.reviewed {
                TranslationStatus::Reviewed
            } else {
                TranslationStatus::Draft
            },
        })
    }

    /// None means no such locally registered paragraph. No translation is written or approved.
    pub fn exact_source_matches(
        &self, id: &str, source_language: &str, revision: u64, digest: &str,
    ) -> Result<Option<bool>, TranslationError> {
        let source_language = language(source_language)?;
        Ok(self.paragraphs.get(id).map(|p| {
            p.source_language == source_language && p.source_revision == revision && p.fingerprint == digest
        }))
    }

    pub fn reviewed_for_export(&self, id: &str, target: &str) -> Option<&str> {
        let entry = self.get(id, target)?;
        (entry.status == TranslationStatus::Reviewed).then_some(entry.text)
    }

    fn current_mut(&mut self, id: &str, revision: u64) -> Result<&mut Paragraph, TranslationError> {
        let paragraph = self
            .paragraphs
            .get_mut(id)
            .ok_or_else(|| TranslationError::MissingParagraph(id.to_owned()))?;
        if revision != paragraph.source_revision {
            return Err(TranslationError::StaleRevision);
        }
        Ok(paragraph)
    }

    fn validate(&self) -> Result<(), TranslationError> {
        for (id, paragraph) in &self.paragraphs {
            if id.trim().is_empty()
                || paragraph.source_revision == 0
                || language(&paragraph.source_language)? != paragraph.source_language
                || paragraph.fingerprint.len() != 64
                || !paragraph.fingerprint.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(TranslationError::Invalid("invalid paragraph metadata"));
            }
            for (target, entry) in &paragraph.translations {
                if language(target)? != *target
                    || *target == paragraph.source_language
                    || entry.source_revision == 0
                    || entry.source_revision > paragraph.source_revision
                    || entry.text.trim().is_empty()
                {
                    return Err(TranslationError::Invalid("invalid translation entry"));
                }
            }
        }
        Ok(())
    }
}

fn language(tag: &str) -> Result<String, TranslationError> {
    // A conservative language-tag shape check, not full BCP 47 validation.
    let mut parts = tag.split('-');
    let base = parts.next().unwrap_or_default();
    if !(2..=8).contains(&base.len())
        || !base.bytes().all(|b| b.is_ascii_alphabetic())
        || !parts
            .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(TranslationError::Invalid("invalid language tag"));
    }
    Ok(tag.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separately_reviews_languages_and_marks_prior_revisions_stale() {
        let mut memory = TranslationMemory::default();
        memory
            .set_source("chapter-a:paragraph-1", "zh-CN", 1, "Original source")
            .unwrap();
        let id = "chapter-a:paragraph-1";
        memory.set_draft(id, "en", 1, "English").unwrap();
        memory.set_draft(id, "fr", 1, "French").unwrap();
        assert_eq!(
            memory.get(id, "EN").unwrap().status,
            TranslationStatus::Draft
        );
        assert!(matches!(
            memory.review(id, "en", 1, "not the draft"),
            Err(TranslationError::DraftChanged)
        ));
        memory.review(id, "EN", 1, "English").unwrap();
        assert_eq!(memory.reviewed_for_export(id, "en"), Some("English"));
        assert!(memory.reviewed_for_export(id, "fr").is_none());
        assert!(matches!(
            memory.set_source(id, "zh-CN", 1, "Changed"),
            Err(TranslationError::StaleRevision)
        ));
        memory.set_source(id, "zh-CN", 2, "Changed").unwrap();
        assert_eq!(
            memory.get(id, "en").unwrap().status,
            TranslationStatus::Stale
        );
        assert!(matches!(
            memory.review(id, "en", 1, "English"),
            Err(TranslationError::StaleRevision)
        ));
        assert!(memory.reviewed_for_export(id, "en").is_none());
        memory.set_draft(id, "en", 2, "Edited English").unwrap();
        assert_eq!(
            memory.get(id, "en").unwrap().status,
            TranslationStatus::Draft
        );
        assert_eq!(
            memory.get(id, "fr").unwrap().status,
            TranslationStatus::Stale
        );
        memory.review(id, "en", 2, "Edited English").unwrap();
        memory.set_draft(id, "en", 2, "New draft").unwrap();
        assert!(memory.reviewed_for_export(id, "en").is_none());
    }

    #[test]
    fn saves_and_reloads_status_without_persisting_source_prose() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("abf-tm-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let mut memory = TranslationMemory::load(&path).unwrap();
        memory
            .set_source("p1", "en", 1, "SOURCE_PROSE_MARKER")
            .unwrap();
        memory.set_draft("p1", "ja", 1, "Target").unwrap();
        memory.save(&path).unwrap();
        memory.review("p1", "ja", 1, "Target").unwrap();
        memory.save(&path).unwrap();
        let bytes = fs::read_to_string(path.join(TRANSLATION_MEMORY_FILE)).unwrap();
        assert!(!bytes.contains("SOURCE_PROSE_MARKER"));
        assert_eq!(
            TranslationMemory::load(&path)
                .unwrap()
                .reviewed_for_export("p1", "ja"),
            Some("Target")
        );
        fs::write(path.join(TRANSLATION_MEMORY_FILE), b"{ corrupt").unwrap();
        assert!(matches!(
            TranslationMemory::load(&path),
            Err(TranslationError::Json(_))
        ));
        fs::remove_dir_all(path).unwrap();
    }
}
