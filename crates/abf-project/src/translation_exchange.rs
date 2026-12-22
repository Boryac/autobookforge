//! Local reviewer exchange. Keep the original handoff in trusted publisher custody.
//! A returned file is data only, never a source of approved status or baselines.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

use super::{language, Translation, TranslationError, TranslationMemory};

const VERSION: u32 = 1;
const MAX_ROWS: usize = 512;
const MAX_TEXT: usize = 256 * 1024;
const MAX_CONTENT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeKey {
    pub id: String,
    pub target: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeSelection {
    pub key: ExchangeKey,
    /// Optional explicitly supplied source excerpt. When present, it must be
    /// the full exact text registered for this anchor/revision.
    pub source_text: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeHandoff {
    version: u32,
    handoff_id: String,
    entries: Vec<HandoffEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HandoffEntry {
    key: ExchangeKey,
    source_language: String,
    source_revision: u64,
    source_fingerprint: String,
    source_text: Option<String>,
    existing_target: Option<Translation>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeReturn {
    pub version: u32,
    pub handoff_id: String,
    pub edits: Vec<ExchangeEdit>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeEdit {
    pub key: ExchangeKey,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ExchangePreview {
    handoff_id: String,
    entries: Vec<ExchangePreviewEntry>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ExchangePreviewEntry {
    key: ExchangeKey,
    source_revision: u64,
    source_fingerprint: String,
    before_revision: Option<u64>,
    before_reviewed: Option<bool>,
    before: Option<String>,
    after: String,
    writes_draft: bool,
}

#[derive(Debug, Error)]
pub enum ExchangeError {
    #[error("translation exchange: {0}")]
    Invalid(&'static str),
    #[error("translation exchange: {reason} ({key:?})")]
    Conflict {
        key: ExchangeKey,
        reason: &'static str,
    },
    #[error(transparent)]
    Translation(#[from] TranslationError),
}

fn conflict(key: &ExchangeKey, reason: &'static str) -> ExchangeError {
    ExchangeError::Conflict {
        key: key.clone(),
        reason,
    }
}

fn key(key: &ExchangeKey) -> Result<ExchangeKey, ExchangeError> {
    if key.id.trim().is_empty()
        || key.id.len() > 256
        || key.id.chars().any(char::is_control)
        || key.target.len() > 64
    {
        return Err(ExchangeError::Invalid(
            "invalid paragraph ID or target tag length",
        ));
    }
    Ok(ExchangeKey {
        id: key.id.clone(),
        target: language(&key.target)?,
    })
}

impl ExchangeHandoff {
    /// Match an explicitly returned source snapshot to the selected original.
    /// Live target/source validation still belongs to preview_exchange_return.
    pub fn matches_returned_source(
        &self, wanted: &ExchangeKey, source_language: &str, revision: u64, digest: &str,
    ) -> Result<bool, ExchangeError> {
        let wanted = key(wanted)?;
        let source_language = language(source_language)?;
        if self.version != VERSION || !valid_handoff_id(&self.handoff_id)
            || !(1..=MAX_ROWS).contains(&self.entries.len()) {
            return Err(ExchangeError::Invalid("invalid trusted handoff"));
        }
        Ok(self.entries.iter().any(|entry| {
            key(&entry.key).is_ok_and(|actual| actual == wanted)
                && entry.source_language == source_language
                && entry.source_revision == revision
                && entry.source_fingerprint == digest
        }))
    }

    pub fn return_batch(&self, edits: Vec<ExchangeEdit>) -> ExchangeReturn {
        ExchangeReturn { version: VERSION, handoff_id: self.handoff_id.clone(), edits }
    }
}

fn valid_handoff_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 256 && !id.chars().any(char::is_control)
}

fn size(total: &mut usize, text: Option<&str>) -> Result<(), ExchangeError> {
    if let Some(text) = text {
        *total = total.saturating_add(text.len());
        if text.len() > MAX_TEXT || *total > MAX_CONTENT {
            return Err(ExchangeError::Invalid(
                "translation text exceeds exchange limits",
            ));
        }
    }
    Ok(())
}

fn fingerprint(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

impl TranslationMemory {
    pub fn create_exchange_handoff(
        &self,
        handoff_id: &str,
        selection: Vec<ExchangeSelection>,
    ) -> Result<ExchangeHandoff, ExchangeError> {
        if !valid_handoff_id(handoff_id) || !(1..=MAX_ROWS).contains(&selection.len()) {
            return Err(ExchangeError::Invalid(
                "invalid handoff ID or selection size",
            ));
        }
        let mut entries = BTreeMap::new();
        let mut total = 0;
        for item in selection {
            let key = key(&item.key)?;
            let p = self
                .paragraphs
                .get(&key.id)
                .ok_or_else(|| conflict(&key, "paragraph is not registered"))?;
            if key.target == p.source_language {
                return Err(conflict(&key, "target matches source language"));
            }
            size(&mut total, item.source_text.as_deref())?;
            if item
                .source_text
                .as_ref()
                .is_some_and(|text| fingerprint(text) != p.fingerprint)
            {
                return Err(conflict(
                    &key,
                    "provided source does not match registered revision",
                ));
            }
            let existing = p.translations.get(&key.target);
            size(&mut total, existing.map(|draft| draft.text.as_str()))?;
            if entries
                .insert(
                    key.clone(),
                    HandoffEntry {
                        key: key.clone(),
                        source_language: p.source_language.clone(),
                        source_revision: p.source_revision,
                        source_fingerprint: p.fingerprint.clone(),
                        source_text: item.source_text,
                        existing_target: existing.cloned(),
                    },
                )
                .is_some()
            {
                return Err(conflict(&key, "duplicate handoff selection"));
            }
        }
        Ok(ExchangeHandoff {
            version: VERSION,
            handoff_id: handoff_id.to_owned(),
            entries: entries.into_values().collect(),
        })
    }

    pub fn preview_exchange_return(
        &self,
        handoff: &ExchangeHandoff,
        returned: &ExchangeReturn,
    ) -> Result<ExchangePreview, ExchangeError> {
        if handoff.version != VERSION || returned.version != VERSION {
            return Err(ExchangeError::Invalid("unsupported exchange version"));
        }
        if !valid_handoff_id(&handoff.handoff_id) || handoff.handoff_id != returned.handoff_id {
            return Err(ExchangeError::Invalid(
                "return does not match the trusted handoff",
            ));
        }
        if !(1..=MAX_ROWS).contains(&handoff.entries.len()) || returned.edits.len() > MAX_ROWS {
            return Err(ExchangeError::Invalid("invalid exchange row count"));
        }
        let mut expected = BTreeMap::new();
        let mut total = 0;
        for baseline in &handoff.entries {
            let key = key(&baseline.key)?;
            size(&mut total, baseline.source_text.as_deref())?;
            size(
                &mut total,
                baseline.existing_target.as_ref().map(|t| t.text.as_str()),
            )?;
            if expected.insert(key.clone(), baseline).is_some() {
                return Err(conflict(&key, "duplicate handoff selection"));
            }
        }
        let mut total = 0;
        let mut preview = BTreeMap::new();
        for edit in &returned.edits {
            let key = key(&edit.key)?;
            size(&mut total, Some(&edit.text))?;
            if edit.text.trim().is_empty() {
                return Err(conflict(&key, "returned text is blank"));
            }
            let baseline = expected
                .get(&key)
                .ok_or_else(|| conflict(&key, "anchor and language were not selected"))?;
            let p = self
                .paragraphs
                .get(&key.id)
                .ok_or_else(|| conflict(&key, "source paragraph disappeared"))?;
            if baseline.source_revision != p.source_revision
                || baseline.source_fingerprint != p.fingerprint
                || baseline.source_language != p.source_language
                || key.target == p.source_language
            {
                return Err(conflict(&key, "source changed after handoff"));
            }
            let live = p.translations.get(&key.target);
            let baseline = baseline.existing_target.as_ref();
            let identity = |t: &Translation| (t.source_revision, t.reviewed);
            if live.map(identity) != baseline.map(identity)
                || live.map(|t| t.text.as_str()) != baseline.map(|t| t.text.as_str())
            {
                return Err(conflict(
                    &key,
                    "target draft or review changed after handoff",
                ));
            }
            let entry = ExchangePreviewEntry {
                key: key.clone(),
                source_revision: p.source_revision,
                source_fingerprint: p.fingerprint.clone(),
                before_revision: live.map(|t| t.source_revision),
                before_reviewed: live.map(|t| t.reviewed),
                before: live.map(|t| t.text.clone()),
                after: edit.text.clone(),
                writes_draft: live
                    .is_none_or(|t| t.source_revision != p.source_revision || t.text != edit.text),
            };
            if preview.insert(key.clone(), entry).is_some() {
                return Err(conflict(&key, "duplicate return edit"));
            }
        }
        Ok(ExchangePreview {
            handoff_id: handoff.handoff_id.clone(),
            entries: preview.into_values().collect(),
        })
    }

    /// Explicitly accept the exact preview. Revalidate every edit before any
    /// mutation. Returned text never creates or inherits a review approval.
    pub fn apply_exchange_return(
        &mut self,
        handoff: &ExchangeHandoff,
        returned: &ExchangeReturn,
        accepted: &ExchangePreview,
    ) -> Result<usize, ExchangeError> {
        let fresh = self.preview_exchange_return(handoff, returned)?;
        if &fresh != accepted {
            return Err(ExchangeError::Invalid(
                "preview changed; inspect the return again",
            ));
        }
        let mut count = 0;
        for entry in fresh.entries.into_iter().filter(|entry| entry.writes_draft) {
            // The immutable validation pass above checked this exact map key.
            self.paragraphs
                .get_mut(&entry.key.id)
                .expect("validated paragraph")
                .translations
                .insert(
                    entry.key.target,
                    Translation {
                        text: entry.after,
                        source_revision: entry.source_revision,
                        reviewed: false,
                    },
                );
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::TranslationStatus;

    fn key(id: &str, target: &str) -> ExchangeKey {
        ExchangeKey {
            id: id.into(),
            target: target.into(),
        }
    }
    fn selection(id: &str) -> ExchangeSelection {
        ExchangeSelection {
            key: key(id, "JA"),
            source_text: None,
        }
    }
    fn edit(id: &str, text: &str) -> ExchangeEdit {
        ExchangeEdit {
            key: key(id, "JA"),
            text: text.into(),
        }
    }
    fn returned(edits: Vec<ExchangeEdit>) -> ExchangeReturn {
        ExchangeReturn {
            version: 1,
            handoff_id: "book-a/send-1".into(),
            edits,
        }
    }
    fn memory() -> TranslationMemory {
        let mut m = TranslationMemory::default();
        m.set_source("p1", "en", 1, "source one").unwrap();
        m.set_source("p2", "en", 1, "source two").unwrap();
        m.set_draft("p2", "ja", 1, "Translation").unwrap();
        m.review("p2", "ja", 1, "Translation").unwrap();
        m
    }
    fn handoff(m: &TranslationMemory) -> ExchangeHandoff {
        let packet = m
            .create_exchange_handoff("book-a/send-1", vec![selection("p2"), selection("p1")])
            .unwrap();
        let json = serde_json::to_string(&packet).unwrap();
        assert!(!json.contains("source one"));
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn edits_round_trip_as_drafts_and_unchanged_review_survives() {
        let mut m = memory();
        let packet = handoff(&m);
        let r = returned(vec![
            edit("p2", "Translation"),
            edit("p1", "New translation"),
        ]);
        let preview = m.preview_exchange_return(&packet, &r).unwrap();
        assert_eq!(preview.entries[0].key, key("p1", "ja"));
        assert!(!preview.entries[1].writes_draft);
        assert!(m.get("p1", "ja").is_none());
        assert_eq!(m.apply_exchange_return(&packet, &r, &preview).unwrap(), 1);
        assert_eq!(m.get("p1", "ja").unwrap().status, TranslationStatus::Draft);
        assert_eq!(m.reviewed_for_export("p2", "ja"), Some("Translation"));
        let replacement = m
            .create_exchange_handoff("book-a/send-1", vec![selection("p2")])
            .unwrap();
        let r = returned(vec![edit("p2", "Changed translation")]);
        let preview = m.preview_exchange_return(&replacement, &r).unwrap();
        assert_eq!(
            m.apply_exchange_return(&replacement, &r, &preview).unwrap(),
            1
        );
        assert_eq!(m.get("p2", "ja").unwrap().status, TranslationStatus::Draft);
        assert!(m.reviewed_for_export("p2", "ja").is_none());
    }

    #[test]
    fn stale_source_or_same_revision_target_rejects_entire_return() {
        for stale_source in [false, true] {
            let mut m = memory();
            let packet = handoff(&m);
            let r = returned(vec![edit("p1", "New"), edit("p2", "Returned")]);
            let preview = m.preview_exchange_return(&packet, &r).unwrap();
            if stale_source {
                m.set_source("p2", "en", 2, "updated").unwrap();
            } else {
                m.set_draft("p2", "ja", 1, "New local draft").unwrap();
            }
            let err = m.apply_exchange_return(&packet, &r, &preview).unwrap_err();
            assert!(err.to_string().contains(if stale_source {
                "source changed"
            } else {
                "target draft"
            }));
            assert!(m.get("p1", "ja").is_none());
        }
    }

    #[test]
    fn rejects_ambiguous_returns_and_only_discloses_exact_opt_in_source() {
        let m = memory();
        let packet = handoff(&m);
        for edits in [
            vec![edit("p3", "text")],
            vec![edit("p1", "one"), edit("p1", "two")],
            vec![edit("p1", " ")],
        ] {
            assert!(m
                .preview_exchange_return(&packet, &returned(edits))
                .is_err());
        }
        let mut wrong = returned(vec![]);
        wrong.handoff_id = "book-b/send-1".into();
        assert!(m.preview_exchange_return(&packet, &wrong).is_err());
        assert!(m
            .create_exchange_handoff("book-a/send-1", vec![selection("p1"), selection("p1")])
            .is_err());
        let mut opted_in = selection("p1");
        opted_in.source_text = Some("wrong source".into());
        assert!(m
            .create_exchange_handoff("book-a/send-1", vec![opted_in])
            .is_err());
        let mut opted_in = selection("p1");
        opted_in.source_text = Some("source one".into());
        let packet = m
            .create_exchange_handoff("book-a/send-1", vec![opted_in])
            .unwrap();
        assert!(serde_json::to_string(&packet)
            .unwrap()
            .contains("source one"));
        assert!(serde_json::from_str::<ExchangeReturn>(r#"{"version":1,"handoff_id":"book-a/send-1","edits":[{"key":{"id":"p1","target":"ja"},"text":"Translation","reviewed":true}]}"#).is_err());
    }

    #[test]
    fn verifies_exact_preview_again_and_stale_rebind_needs_new_review() {
        let mut m = memory();
        m.set_source("p2", "en", 2, "revised source").unwrap();
        let packet = handoff(&m);
        let r = returned(vec![edit("p2", "Translation")]);
        let preview = m.preview_exchange_return(&packet, &r).unwrap();
        assert!(preview.entries[0].writes_draft);
        let changed_return = returned(vec![edit("p2", "Other text")]);
        assert!(m
            .apply_exchange_return(&packet, &changed_return, &preview)
            .is_err());
        assert_eq!(m.get("p2", "ja").unwrap().status, TranslationStatus::Stale);
        assert_eq!(m.apply_exchange_return(&packet, &r, &preview).unwrap(), 1);
        assert_eq!(m.get("p2", "ja").unwrap().source_revision, 2);
        assert_eq!(m.get("p2", "ja").unwrap().status, TranslationStatus::Draft);
    }
}
