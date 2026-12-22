//! Read-only comparison of known Bookfile fields and chapter declarations.
//! No references are opened. Reports never reveal field values or declared paths.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;
use thiserror::Error;

use crate::{Bookfile, ChapterEntry};

pub const MANIFEST_COMPARE_MAX_BYTES: usize = 512 * 1024;
const MAX_CHAPTERS: usize = 4096;

#[derive(Debug, Error)]
pub enum BookfileDiffError {
    #[error("the {0} Bookfile exceeds the comparison bound")]
    TooLarge(&'static str),
    #[error("the {0} file is not valid Bookfile TOML")]
    InvalidBookfile(&'static str),
    #[error("could not compare known Bookfile fields")]
    InvalidFields,
}

#[derive(Debug, Serialize)]
pub struct BookfileDiff {
    pub schema_version: u16,
    pub scope: &'static str,
    pub compared_referenced_content: bool,
    pub fields: Vec<FieldChange>,
    pub chapters: Vec<ChapterChange>,
    pub ambiguous_chapters: Vec<ChapterAmbiguity>,
}

#[derive(Debug, Serialize)]
pub struct FieldChange {
    pub field: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Serialize)]
pub struct ChapterChange {
    pub kind: ChapterChangeKind,
    /// Zero-based in the before/after manifest, not a cross-project source identifier.
    pub before_index: Option<usize>,
    pub after_index: Option<usize>,
    pub title_changed: bool,
    pub reordered: bool,
}

#[derive(Debug, Serialize)]
pub struct ChapterAmbiguity {
    pub before_indices: Vec<usize>,
    pub after_indices: Vec<usize>,
    pub reason: &'static str,
}

fn parse(text: &str, side: &'static str) -> Result<Bookfile, BookfileDiffError> {
    if text.len() > MANIFEST_COMPARE_MAX_BYTES {
        return Err(BookfileDiffError::TooLarge(side));
    }
    // Omit raw parser diagnostics; these may quote a sensitive input line.
    let book = Bookfile::parse(text).map_err(|_| BookfileDiffError::InvalidBookfile(side))?;
    if book.chapters.len() > MAX_CHAPTERS {
        return Err(BookfileDiffError::TooLarge(side));
    }
    Ok(book)
}

pub(crate) fn validate_manifest_snapshot(text: &str) -> Result<(), BookfileDiffError> {
    parse(text, "selected").map(drop)
}

fn known_fields(book: &Bookfile) -> Result<BTreeMap<String, Value>, BookfileDiffError> {
    let serialized = serde_json::to_value(book).map_err(|_| BookfileDiffError::InvalidFields)?;
    let root = serialized
        .as_object()
        .ok_or(BookfileDiffError::InvalidFields)?;
    let mut fields = BTreeMap::new();
    for (section, body) in root {
        if section == "chapters" {
            continue;
        }
        for (field, value) in body.as_object().ok_or(BookfileDiffError::InvalidFields)? {
            if !value.is_null() {
                fields.insert(format!("{section}.{field}"), value.clone());
            }
        }
    }
    Ok(fields)
}

fn indices(entries: &[ChapterEntry]) -> BTreeMap<&str, Vec<usize>> {
    let mut paths: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, ch) in entries.iter().enumerate() {
        paths.entry(ch.source.trim()).or_default().push(index);
    }
    paths
}

pub fn compare_bookfile_manifests(
    before: &str,
    after: &str,
) -> Result<BookfileDiff, BookfileDiffError> {
    let old = parse(before, "before")?;
    let new = parse(after, "after")?;
    let fields_before = known_fields(&old)?;
    let fields_after = known_fields(&new)?;
    let fields = fields_before
        .keys()
        .chain(fields_after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|field| fields_before.get(*field) != fields_after.get(*field))
        .map(|field| FieldChange {
            field: field.clone(),
        })
        .collect();

    let from = indices(&old.chapters);
    let to = indices(&new.chapters);
    let mut ambiguous_chapters = Vec::new();
    let mut chapters = Vec::new();
    let mut matched = Vec::new();
    for key in from
        .keys()
        .chain(to.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let before = from.get(key).map_or(&[][..], Vec::as_slice);
        let after = to.get(key).map_or(&[][..], Vec::as_slice);
        match (before, after) {
            _ if key.is_empty() || before.len() > 1 || after.len() > 1 => {
                ambiguous_chapters.push(ChapterAmbiguity {
                    before_indices: before.to_vec(),
                    after_indices: after.to_vec(),
                    reason: if key.is_empty() {
                        "empty_source"
                    } else {
                        "duplicate_source"
                    },
                });
            }
            ([a], [b]) => matched.push((*a, *b)),
            ([a], []) => chapters.push(ChapterChange {
                kind: ChapterChangeKind::Removed,
                before_index: Some(*a),
                after_index: None,
                title_changed: false,
                reordered: false,
            }),
            ([], [b]) => chapters.push(ChapterChange {
                kind: ChapterChangeKind::Added,
                before_index: None,
                after_index: Some(*b),
                title_changed: false,
                reordered: false,
            }),
            _ => {}
        }
    }
    matched.sort_unstable();
    // An insertion/removal is not a move. A chapter is reordered only if a
    // uniquely matched declaration crossed it in either direction.
    let mut suffix_min = vec![usize::MAX; matched.len() + 1];
    for i in (0..matched.len()).rev() {
        suffix_min[i] = suffix_min[i + 1].min(matched[i].1);
    }
    let mut prefix_max = 0;
    for (i, (a, b)) in matched.into_iter().enumerate() {
        let reordered = prefix_max > b || suffix_min[i + 1] < b;
        prefix_max = prefix_max.max(b);
        let title_changed = old.chapters[a].title != new.chapters[b].title;
        if reordered || title_changed {
            chapters.push(ChapterChange {
                kind: ChapterChangeKind::Modified,
                before_index: Some(a),
                after_index: Some(b),
                title_changed,
                reordered,
            });
        }
    }
    chapters.sort_by_key(|row| (row.before_index.unwrap_or(usize::MAX), row.after_index));
    ambiguous_chapters.sort_by_key(|row| {
        (
            row.before_indices.first().copied().unwrap_or(usize::MAX),
            row.after_indices.first().copied(),
        )
    });
    Ok(BookfileDiff {
        schema_version: 1,
        scope: "known_manifest_fields_only",
        compared_referenced_content: false,
        fields,
        chapters,
        ambiguous_chapters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_resolved_defaults_and_does_not_confuse_an_insertion_with_a_move() {
        let before = "[book]\ntitle='Example'\n[[chapters]]\nsource='one.txt'\n[[chapters]]\nsource='two.txt'\n";
        let same = "# comment\n[book]\ntitle='Example'\n[style]\nbase_font_size=16\n[[chapters]]\nsource='one.txt'\n[[chapters]]\nsource='two.txt'\n";
        let no_change = compare_bookfile_manifests(before, same).unwrap();
        assert!(no_change.fields.is_empty() && no_change.chapters.is_empty());
        let after = same.replace(
            "[[chapters]]\nsource='two.txt'",
            "[[chapters]]\nsource='inserted.txt'\n[[chapters]]\nsource='two.txt'",
        );
        let insertion = compare_bookfile_manifests(before, &after).unwrap();
        assert_eq!(insertion.chapters.len(), 1);
        assert!(!insertion.chapters[0].reordered && insertion.chapters[0].after_index == Some(1));
    }
}
