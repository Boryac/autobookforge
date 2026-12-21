//! Pure comparison of two explicitly supplied Book IR revisions (PRD #13).
//!
//! Chapter IDs are authoritative. Because IR blocks do not have their own IDs,
//! match a unique, exact semantic signature or an isolated one-to-one edit
//! between monotonic anchors. Never merge duplicate identity candidates.

use abf_ir::{Block, BlockKind, Book, Chapter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_CHAPTERS: usize = 10_000;
const MAX_BLOCKS: usize = 100_000;
const MAX_TEXT_BYTES: usize = 32 * 1024 * 1024;
const MAX_PREVIEW: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaChange {
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterLocation {
    /// Zero-based index in this revision, not an identity key.
    pub index: usize,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockLocation {
    /// Zero-based local block index within the indicated chapter revision.
    pub index: usize,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockChange {
    pub kind: ChangeKind,
    pub before: Option<BlockLocation>,
    pub after: Option<BlockLocation>,
    pub reordered: bool,
    /// Only actual semantic changes are listed; source offsets never appear.
    pub changed_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterChange {
    pub id: String,
    pub kind: ChangeKind,
    pub before: Option<ChapterLocation>,
    pub after: Option<ChapterLocation>,
    pub renamed: bool,
    pub reordered: bool,
    pub blocks: Vec<BlockChange>,
    pub ambiguous_blocks: Vec<BlockAmbiguity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterAmbiguity {
    pub chapter_id: String,
    pub before_indices: Vec<usize>,
    pub after_indices: Vec<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockAmbiguity {
    pub excerpt: String,
    pub before_indices: Vec<usize>,
    pub after_indices: Vec<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookSemanticDiff {
    pub metadata: Vec<MetaChange>,
    pub chapters: Vec<ChapterChange>,
    pub ambiguous_chapters: Vec<ChapterAmbiguity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticDiffError {
    TooManyChapters,
    TooManyBlocks,
    TooMuchText,
}

impl fmt::Display for SemanticDiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooManyChapters => "too many chapters to compare",
            Self::TooManyBlocks => "too many blocks to compare",
            Self::TooMuchText => "too much manuscript text to compare",
        })
    }
}
impl std::error::Error for SemanticDiffError {}

fn bounded_book(book: &Book) -> Result<(), SemanticDiffError> {
    if book.chapters.len() > MAX_CHAPTERS {
        return Err(SemanticDiffError::TooManyChapters);
    }
    let mut blocks = 0usize;
    let mut bytes = 0usize;
    for ch in &book.chapters {
        blocks = blocks.saturating_add(ch.blocks.len());
        if blocks > MAX_BLOCKS {
            return Err(SemanticDiffError::TooManyBlocks);
        }
        bytes = bytes
            .saturating_add(ch.id.len())
            .saturating_add(ch.title.len());
        for b in &ch.blocks {
            bytes = bytes
                .saturating_add(b.text.len())
                .saturating_add(b.translation.as_ref().map_or(0, String::len));
            if bytes > MAX_TEXT_BYTES {
                return Err(SemanticDiffError::TooMuchText);
            }
        }
    }
    let meta = &book.meta;
    for field in [
        Some(meta.title.as_str()),
        meta.author.as_deref(),
        meta.language.as_deref(),
        meta.description.as_deref(),
        meta.subtitle.as_deref(),
        meta.publisher.as_deref(),
        meta.isbn.as_deref(),
        meta.publish_date.as_deref(),
        meta.rights.as_deref(),
        meta.subject.as_deref(),
        meta.series_name.as_deref(),
        meta.series_index.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        bytes = bytes.saturating_add(field.len());
    }
    if bytes > MAX_TEXT_BYTES {
        return Err(SemanticDiffError::TooMuchText);
    }
    Ok(())
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normal(text: &str, preserve_lines: bool) -> String {
    if preserve_lines {
        text.trim()
            .lines()
            .map(collapse)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        collapse(text)
    }
}

fn norm_optional(value: Option<&str>, preserve_lines: bool) -> Option<String> {
    value
        .map(|s| normal(s, preserve_lines))
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd)]
struct BlockKey {
    kind: u16,
    text: String,
    translation: Option<String>,
}

impl BlockKey {
    fn new(b: &Block) -> Self {
        let kind = match b.kind {
            BlockKind::Paragraph => 0,
            BlockKind::Quote => 1,
            BlockKind::Separator => 2,
            BlockKind::Verse => 3,
            BlockKind::Dialogue => 4,
            BlockKind::StageDirection => 5,
            BlockKind::Exercise => 6,
            BlockKind::KnowledgeBox => 7,
            BlockKind::Sidebar => 8,
            BlockKind::Heading { level } => 100 + u16::from(level),
        };
        let multiline = matches!(b.kind, BlockKind::Verse | BlockKind::Dialogue);
        Self {
            kind,
            text: normal(&b.text, multiline),
            translation: norm_optional(b.translation.as_deref(), multiline),
        }
    }
}

fn metadata(before: &Book, after: &Book) -> Vec<MetaChange> {
    let a = &before.meta;
    let b = &after.meta;
    [
        ("title", Some(a.title.as_str()), Some(b.title.as_str())),
        ("author", a.author.as_deref(), b.author.as_deref()),
        ("language", a.language.as_deref(), b.language.as_deref()),
        (
            "description",
            a.description.as_deref(),
            b.description.as_deref(),
        ),
        ("subtitle", a.subtitle.as_deref(), b.subtitle.as_deref()),
        ("publisher", a.publisher.as_deref(), b.publisher.as_deref()),
        ("isbn", a.isbn.as_deref(), b.isbn.as_deref()),
        (
            "publish_date",
            a.publish_date.as_deref(),
            b.publish_date.as_deref(),
        ),
        ("rights", a.rights.as_deref(), b.rights.as_deref()),
        ("subject", a.subject.as_deref(), b.subject.as_deref()),
        (
            "series_name",
            a.series_name.as_deref(),
            b.series_name.as_deref(),
        ),
        (
            "series_index",
            a.series_index.as_deref(),
            b.series_index.as_deref(),
        ),
    ]
    .into_iter()
    .filter_map(|(field, before, after)| {
        let before = norm_optional(before, false);
        let after = norm_optional(after, false);
        (before != after).then_some(MetaChange {
            field: field.into(),
            before,
            after,
        })
    })
    .collect()
}

fn by_key<'a, T: Ord + 'a>(keys: impl Iterator<Item = &'a T>) -> BTreeMap<&'a T, Vec<usize>> {
    let mut map: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (i, key) in keys.enumerate() {
        map.entry(key).or_default().push(i);
    }
    map
}

fn moved_pairs(pairs: &[(usize, usize)]) -> BTreeSet<usize> {
    let mut old_order = pairs.to_vec();
    old_order.sort_unstable_by_key(|(old, _)| *old);
    let mut new_order = pairs.to_vec();
    new_order.sort_unstable_by_key(|(_, new)| *new);
    let old_rank: BTreeMap<_, _> = old_order
        .into_iter()
        .enumerate()
        .map(|(rank, (old, _))| (old, rank))
        .collect();
    new_order
        .into_iter()
        .enumerate()
        .filter_map(|(rank, (old, _))| (old_rank[&old] != rank).then_some(old))
        .collect()
}

fn block_location(keys: &[BlockKey], index: usize) -> BlockLocation {
    BlockLocation {
        index,
        excerpt: crate::truncate_chars(&keys[index].text, MAX_PREVIEW),
    }
}

fn compare_blocks(before: &Chapter, after: &Chapter) -> (Vec<BlockChange>, Vec<BlockAmbiguity>) {
    let a: Vec<_> = before.blocks.iter().map(BlockKey::new).collect();
    let b: Vec<_> = after.blocks.iter().map(BlockKey::new).collect();
    if a == b {
        return (Vec::new(), Vec::new());
    }
    let from = by_key(a.iter());
    let to = by_key(b.iter());
    let mut exact = Vec::new();
    let mut ambiguous = Vec::new();
    let mut old_used = BTreeSet::new();
    let mut new_used = BTreeSet::new();
    for (key, old) in from {
        if let Some(new) = to.get(key) {
            old_used.extend(old.iter().copied());
            new_used.extend(new.iter().copied());
            if old.len() == 1 && new.len() == 1 {
                exact.push((old[0], new[0]));
            } else {
                ambiguous.push(BlockAmbiguity {
                    excerpt: crate::truncate_chars(&key.text, MAX_PREVIEW),
                    before_indices: old,
                    after_indices: new.clone(),
                    reason: "duplicate_semantic_content".into(),
                });
            }
        }
    }
    exact.sort_unstable();
    let moved = moved_pairs(&exact);
    let mut changes = Vec::new();
    for (x, y) in &exact {
        if moved.contains(x) {
            changes.push(BlockChange {
                kind: ChangeKind::Modified,
                before: Some(block_location(&a, *x)),
                after: Some(block_location(&b, *y)),
                reordered: true,
                changed_fields: Vec::new(),
            });
        }
    }
    // A structural reorder invalidates sequence-based inference. Otherwise only
    // infer one altered block between adjacent anchors; larger edits stay add/remove.
    if moved.is_empty() {
        let mut x0 = 0;
        let mut y0 = 0;
        for (x, y) in exact.into_iter().chain(std::iter::once((a.len(), b.len()))) {
            if x == x0 + 1
                && y == y0 + 1
                && !old_used.contains(&x0)
                && !new_used.contains(&y0)
                && (a[x0].kind == b[y0].kind
                    || (a[x0].text == b[y0].text && a[x0].translation == b[y0].translation))
            {
                let mut fields = Vec::new();
                if a[x0].kind != b[y0].kind {
                    fields.push("kind".into());
                }
                if a[x0].text != b[y0].text {
                    fields.push("text".into());
                }
                if a[x0].translation != b[y0].translation {
                    fields.push("translation".into());
                }
                changes.push(BlockChange {
                    kind: ChangeKind::Modified,
                    before: Some(block_location(&a, x0)),
                    after: Some(block_location(&b, y0)),
                    reordered: false,
                    changed_fields: fields,
                });
                old_used.insert(x0);
                new_used.insert(y0);
            }
            x0 = x + 1;
            y0 = y + 1;
        }
    }
    for x in (0..a.len()).filter(|x| !old_used.contains(x)) {
        changes.push(BlockChange {
            kind: ChangeKind::Removed,
            before: Some(block_location(&a, x)),
            after: None,
            reordered: false,
            changed_fields: Vec::new(),
        });
    }
    for y in (0..b.len()).filter(|y| !new_used.contains(y)) {
        changes.push(BlockChange {
            kind: ChangeKind::Added,
            before: None,
            after: Some(block_location(&b, y)),
            reordered: false,
            changed_fields: Vec::new(),
        });
    }
    changes.sort_by_key(|record| {
        (
            record.before.as_ref().map_or(usize::MAX, |b| b.index),
            record.after.as_ref().map_or(usize::MAX, |b| b.index),
        )
    });
    (changes, ambiguous)
}

fn chapter_location(chapters: &[Chapter], index: usize) -> ChapterLocation {
    ChapterLocation {
        index,
        title: chapters[index].title.clone(),
    }
}

/// Compare in-memory revisions. Chapter insertion never implies that unchanged
/// relative chapter order moved; repeated IDs are marked unresolved.
pub fn compare_book_versions(
    before: &Book,
    after: &Book,
) -> Result<BookSemanticDiff, SemanticDiffError> {
    bounded_book(before)?;
    bounded_book(after)?;
    let a = &before.chapters;
    let b = &after.chapters;
    let from = by_key(a.iter().map(|ch| &ch.id));
    let to = by_key(b.iter().map(|ch| &ch.id));
    let exact: Vec<_> = from
        .iter()
        .filter_map(|(id, x)| {
            let y = to.get(id)?;
            (!id.trim().is_empty() && x.len() == 1 && y.len() == 1).then_some((x[0], y[0]))
        })
        .collect();
    let moved = moved_pairs(&exact);
    let mut result = BookSemanticDiff {
        metadata: metadata(before, after),
        ..Default::default()
    };
    for id in from
        .keys()
        .chain(to.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let old = from.get(id).map_or(&[][..], Vec::as_slice);
        let new = to.get(id).map_or(&[][..], Vec::as_slice);
        if id.trim().is_empty() || old.len() > 1 || new.len() > 1 {
            result.ambiguous_chapters.push(ChapterAmbiguity {
                chapter_id: id.clone(),
                before_indices: old.to_vec(),
                after_indices: new.to_vec(),
                reason: if id.trim().is_empty() {
                    "missing_chapter_id"
                } else {
                    "duplicate_chapter_id"
                }
                .into(),
            });
            continue;
        }
        let before = old.first().map(|i| chapter_location(a, *i));
        let after = new.first().map(|i| chapter_location(b, *i));
        let (kind, renamed, reordered, blocks, ambiguous_blocks) = match (old.first(), new.first())
        {
            (Some(x), Some(y)) => {
                let renamed = collapse(&a[*x].title) != collapse(&b[*y].title);
                let reordered = moved.contains(x);
                let (blocks, ambiguous) = compare_blocks(&a[*x], &b[*y]);
                if !renamed && !reordered && blocks.is_empty() && ambiguous.is_empty() {
                    continue;
                }
                (ChangeKind::Modified, renamed, reordered, blocks, ambiguous)
            }
            (Some(_), None) => (ChangeKind::Removed, false, false, Vec::new(), Vec::new()),
            (None, Some(_)) => (ChangeKind::Added, false, false, Vec::new(), Vec::new()),
            (None, None) => continue,
        };
        result.chapters.push(ChapterChange {
            id: id.clone(),
            kind,
            before,
            after,
            renamed,
            reordered,
            blocks,
            ambiguous_blocks,
        });
    }
    Ok(result)
}
