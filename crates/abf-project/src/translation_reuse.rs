//! Opt-in exact reuse of previously reviewed local translations. Never writes
//! manuscripts or memory and never marks suggested text reviewed in a new book.

use super::{language, TranslationError, TranslationMemory};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_QUERY: usize = 256;
const MAX_MEMORY: usize = 8;
const MAX_PARAGRAPHS: usize = 8192;
const MAX_TEXT: usize = 16 * 1024;
const MAX_REFERENCE_TEXT: usize = 8 * 1024 * 1024;

pub const MAX_REUSE_SNAPSHOT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationReuseQueryFile {
    pub schema_version: u16,
    pub queries: Vec<TranslationReuseQuery>,
}

impl TranslationMemory {
    /// Load bytes from an explicitly selected local memory. A reviewed flag in
    /// this user-supplied snapshot is not a signature or attestation.
    pub fn from_reuse_snapshot(bytes: &[u8]) -> Result<Self, TranslationError> {
        if bytes.len() > MAX_REUSE_SNAPSHOT_BYTES {
            return Err(TranslationError::Invalid("translation reuse snapshot exceeds size limit"));
        }
        let memory: Self = serde_json::from_slice(bytes)?;
        memory.validate()?;
        Ok(memory)
    }
}

// Duplicate dynamic map keys cannot overwrite a prior reviewed entry while
// decoding a sidecar. Serialize the same ordinary object format as before.
pub(super) fn unique_map<'de, D, T>(d: D) -> Result<BTreeMap<String, T>, D::Error>
where D: serde::Deserializer<'de>, T: Deserialize<'de> {
    struct Map<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Map<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object without duplicate translation keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut input: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((key, value)) = input.next_entry::<String, T>()? {
                if out.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate translation memory key"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Map(std::marker::PhantomData))
}


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationReuseQuery {
    pub paragraph_id: String,
    pub source_revision: u64,
    pub source_blake3: String,
    pub source_language: String,
    pub target_language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslationReuseRow {
    pub query: TranslationReuseQuery,
    pub result: TranslationReuseResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TranslationReuseResult {
    UnregisteredAnchor,
    StaleAnchor,
    ExistingReviewed,
    ExistingDraft,
    ExistingStale,
    Missing,
    Conflict { reviewed_matches: usize },
    Suggestion { proposed_text: String, reviewed_matches: usize },
}

#[derive(Default)]
struct Candidate<'a> {
    first: Option<&'a str>,
    count: usize,
    conflict: bool,
}

impl<'a> Candidate<'a> {
    fn add(&mut self, text: &'a str) {
        self.count += 1;
        if let Some(first) = self.first {
            self.conflict |= first != text;
        } else {
            self.first = Some(text);
        }
    }

    fn result(&self) -> TranslationReuseResult {
        match self.first {
            Some(first) if !self.conflict => TranslationReuseResult::Suggestion {
                proposed_text: first.to_owned(), reviewed_matches: self.count,
            },
            Some(_) => TranslationReuseResult::Conflict { reviewed_matches: self.count },
            None => TranslationReuseResult::Missing,
        }
    }
}

fn format_query(q: &TranslationReuseQuery) -> Result<TranslationReuseQuery, TranslationError> {
    if q.paragraph_id.trim().is_empty() || q.paragraph_id.len() > 256
        || q.paragraph_id.chars().any(char::is_control) || q.source_revision == 0
        || q.source_language.len() > 64 || q.target_language.len() > 64
        || q.source_blake3.len() != 64
        || !q.source_blake3.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
    {
        return Err(TranslationError::Invalid("invalid exact translation reuse anchor"));
    }
    let source_language = language(&q.source_language)?;
    let target_language = language(&q.target_language)?;
    if source_language == target_language {
        return Err(TranslationError::Invalid("translation reuse requires different source and target languages"));
    }
    Ok(TranslationReuseQuery { source_language, target_language, ..q.clone() })
}

/// Make private, review-only suggestions from the reference catalogs the caller
/// explicitly selected. Only current reviewed entries with the same source hash
/// and exact language pair qualify. Equivalent IDs in other books are not assumed.
/// No candidate replaces a current draft/review or an existing stale translation.
pub fn suggest_exact_translation_reuse(
    current: &TranslationMemory,
    references: &[&TranslationMemory],
    queries: &[TranslationReuseQuery],
) -> Result<Vec<TranslationReuseRow>, TranslationError> {
    if queries.is_empty() || queries.len() > MAX_QUERY || references.len() > MAX_MEMORY
        || references.iter().enumerate().any(|(i, m)| references[..i].iter().any(|other| std::ptr::eq(*other, *m)))
    {
        return Err(TranslationError::Invalid("invalid or excessive translation reuse selection"));
    }
    let mut remaining_paragraphs = MAX_PARAGRAPHS;
    for reference in references {
        remaining_paragraphs = remaining_paragraphs.checked_sub(reference.paragraphs.len())
            .ok_or(TranslationError::Invalid("translation reuse catalogs exceed scan limit"))?;
    }
    let mut normalized = Vec::with_capacity(queries.len());
    let mut seen = BTreeSet::new();
    let mut wanted = BTreeMap::<String, BTreeMap<String, BTreeMap<String, Candidate<'_>>>>::new();
    for raw in queries {
        let q = format_query(raw)?;
        if !seen.insert((q.paragraph_id.clone(), q.target_language.clone())) {
            return Err(TranslationError::Invalid("duplicate translation reuse target"));
        }
        let status = match current.paragraphs.get(&q.paragraph_id) {
            None => Some(TranslationReuseResult::UnregisteredAnchor),
            Some(p) if p.source_revision != q.source_revision || p.fingerprint != q.source_blake3
                || p.source_language != q.source_language => Some(TranslationReuseResult::StaleAnchor),
            Some(p) => p.translations.get(&q.target_language).map(|entry| {
                if entry.source_revision != q.source_revision {
                    TranslationReuseResult::ExistingStale
                } else if entry.reviewed {
                    TranslationReuseResult::ExistingReviewed
                } else {
                    TranslationReuseResult::ExistingDraft
                }
            }),
        };
        if status.is_none() {
            wanted.entry(q.source_language.clone()).or_default()
                .entry(q.source_blake3.clone()).or_default()
                .entry(q.target_language.clone()).or_default();
        }
        normalized.push((q, status));
    }

    let mut remaining_text = MAX_REFERENCE_TEXT;
    if !wanted.is_empty() {
        for reference in references {
            for paragraph in reference.paragraphs.values() {
                let Some(targets) = wanted.get_mut(&paragraph.source_language)
                    .and_then(|digests| digests.get_mut(&paragraph.fingerprint)) else { continue };
                for (lang, candidate) in targets {
                    if let Some(t) = paragraph.translations.get(lang).filter(|t|
                        t.reviewed && t.source_revision == paragraph.source_revision
                    ) {
                        if t.text.len() > MAX_TEXT {
                            return Err(TranslationError::Invalid("translation reuse candidate exceeds per-segment limit"));
                        }
                        remaining_text = remaining_text.checked_sub(t.text.len())
                            .ok_or(TranslationError::Invalid("translation reuse candidates exceed total text limit"))?;
                        candidate.add(&t.text);
                    }
                }
            }
        }
    }
    Ok(normalized.into_iter().map(|(query, status)| {
        let result = status.unwrap_or_else(|| {
            wanted.get(&query.source_language)
                .and_then(|digests| digests.get(&query.source_blake3))
                .and_then(|targets| targets.get(&query.target_language))
                .map_or(TranslationReuseResult::Missing, Candidate::result)
        });
        TranslationReuseRow { query, result }
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = "原文仅用于本地合成样本。";

    fn candidate(id: &str, source: &str, source_lang: &str, target: &str, text: &str) -> TranslationMemory {
        let mut m = TranslationMemory::default();
        m.set_source(id, source_lang, 1, source).unwrap();
        m.set_draft(id, target, 1, text).unwrap();
        m.review(id, target, 1, text).unwrap();
        m
    }

    fn query(id: &str) -> TranslationReuseQuery {
        TranslationReuseQuery {
            paragraph_id: id.into(), source_revision: 2, source_blake3: abf_ir::content_fingerprint(SOURCE.as_bytes()),
            source_language: "zh-CN".into(), target_language: "en-GB".into(),
        }
    }

    #[test]
    fn exact_cross_book_reviewed_reuse_is_stable_and_never_modifies_owner() {
        let mut current = TranslationMemory::default();
        current.set_source("new-ch:1", "zh-CN", 2, SOURCE).unwrap();
        let a = candidate("old-ch:3", SOURCE, "zh-cn", "en-gb", "A local editorial example.");
        let b = candidate("another:2", SOURCE, "zh-cn", "en-gb", "A local editorial example.");
        let locale = candidate("other-locale", SOURCE, "zh-cn", "en-us", "Should not match.");
        let other_source = candidate("other-source", "不同", "zh-cn", "en-gb", "Also should not match.");
        let before = serde_json::to_vec(&current).unwrap();
        let result = suggest_exact_translation_reuse(&current, &[&a, &b, &locale, &other_source], &[query("new-ch:1")]).unwrap();
        assert_eq!(result[0].result, TranslationReuseResult::Suggestion {
            proposed_text: "A local editorial example.".into(), reviewed_matches: 2,
        });
        let reverse = suggest_exact_translation_reuse(&current, &[&other_source, &locale, &b, &a], &[query("new-ch:1")]).unwrap();
        assert_eq!(result, reverse);
        assert!(!serde_json::to_string(&result).unwrap().contains(SOURCE));
        assert_eq!(serde_json::to_vec(&current).unwrap(), before);
        assert!(current.reviewed_for_export("new-ch:1", "en-GB").is_none());
    }

    #[test]
    fn reports_conflicts_holes_stale_anchors_and_existing_drafts_as_data() {
        let mut current = TranslationMemory::default();
        for id in ["conflict", "draft", "stale-reference"] {
            current.set_source(id, "zh-cn", 2, SOURCE).unwrap();
        }
        current.set_draft("draft", "en-gb", 2, "Keep my draft").unwrap();
        let a = candidate("from-one", SOURCE, "zh-cn", "en-gb", "A");
        let b = candidate("from-two", SOURCE, "zh-cn", "en-gb", "B");
        let mut old = candidate("no-longer-current", SOURCE, "zh-cn", "en-gb", "Stale");
        old.set_source("no-longer-current", "zh-cn", 2, SOURCE).unwrap();
        let mut stale = query("conflict");
        stale.source_revision = 1;
        let items = suggest_exact_translation_reuse(&current, &[&a, &old, &b],
            &[query("conflict"), query("draft"), query("missing")]).unwrap();
        assert_eq!(items[0].result, TranslationReuseResult::Conflict { reviewed_matches: 2 });
        assert_eq!(items[1].result, TranslationReuseResult::ExistingDraft);
        assert_eq!(items[2].result, TranslationReuseResult::UnregisteredAnchor);
        let stale_result = suggest_exact_translation_reuse(&current, &[&old], &[stale, query("stale-reference")]).unwrap();
        assert_eq!(stale_result[0].result, TranslationReuseResult::StaleAnchor);
        assert_eq!(stale_result[1].result, TranslationReuseResult::Missing);
        assert_eq!(current.get("draft", "en-gb").unwrap().text, "Keep my draft");
    }

    #[test]
    fn rejects_duplicate_queries_catalogs_and_overlarge_candidates() {
        let mut current = TranslationMemory::default();
        current.set_source("new", "zh-cn", 2, SOURCE).unwrap();
        let a = candidate("old", SOURCE, "zh-cn", "en-gb", &"x".repeat(MAX_TEXT + 1));
        assert!(suggest_exact_translation_reuse(&current, &[&a], &[query("new")]).is_err());
        assert!(suggest_exact_translation_reuse(&current, &[&a, &a], &[query("new")]).is_err());
        assert!(suggest_exact_translation_reuse(&current, &[], &[query("new"), query("new")]).is_err());
    }
}
