//! Source-locatable lexical entity index (PRD #11).
//! Automatic labels identify exact textual names, not real-world identities.

use abf_ir::{BlockKind, Book};
use abf_proofread::detect_protect_regions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};

use crate::{editorial::speaker, SourceAnchor};

const DEFAULT_LIMIT: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Character,
    Term,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityDefinition {
    /// Stable project-controlled slug; not derived from label or order.
    pub id: String,
    pub kind: EntityKind,
    pub label: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Empty means all chapters. Otherwise, only explicitly named chapter IDs.
    #[serde(default)]
    pub chapter_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EntityIndexOptions {
    pub definitions: Vec<EntityDefinition>,
    pub max_mentions: usize,
}

impl Default for EntityIndexOptions {
    fn default() -> Self {
        Self {
            definitions: Vec::new(),
            max_mentions: DEFAULT_LIMIT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityEntry {
    pub id: String,
    pub kind: EntityKind,
    pub label: String,
    pub aliases: Vec<String>,
    pub chapter_ids: Vec<String>,
    /// False for automatic labels; manually distinguish homonyms before relying on identity.
    pub confirmed_by_dictionary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityMention {
    pub anchor: SourceAnchor,
    /// UTF-8 range relative to the normalized IR block text, not the source file.
    pub start_byte: usize,
    pub end_byte: usize,
    /// The equivalent UTF-16 range for Studio/browser highlighting.
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub surface: String,
    /// Multiple IDs indicate an unresolved homonym. No candidate is privileged.
    pub candidate_ids: Vec<String>,
}

impl EntityMention {
    pub fn is_ambiguous(&self) -> bool {
        self.candidate_ids.len() > 1
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityIndex {
    pub entries: Vec<EntityEntry>,
    /// In chapter/block/text order.
    pub mentions: Vec<EntityMention>,
    /// True if later occurrences were omitted due to the explicit limit.
    pub truncated: bool,
}

impl EntityIndex {
    pub fn mentions_at(&self, chapter: usize, block: usize) -> &[EntityMention] {
        let key =
            |mention: &EntityMention| (mention.anchor.chapter_index, mention.anchor.block_index);
        let start = self
            .mentions
            .partition_point(|m| key(m) < (chapter, Some(block)));
        let end = self
            .mentions
            .partition_point(|m| key(m) <= (chapter, Some(block)));
        &self.mentions[start..end]
    }

    pub fn mentions_for<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a EntityMention> {
        self.mentions.iter().filter(move |mention| {
            mention
                .candidate_ids
                .iter()
                .any(|candidate| candidate == id)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityIndexError {
    InvalidId(String),
    DuplicateId(String),
    InvalidLabel(String),
    UnknownChapter(String),
}

impl fmt::Display for EntityIndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "invalid entity identifier {id:?}"),
            Self::DuplicateId(id) => write!(f, "duplicate entity identifier {id:?}"),
            Self::InvalidLabel(id) => write!(f, "invalid label or alias for entity {id:?}"),
            Self::UnknownChapter(id) => write!(f, "unknown chapter identifier {id:?}"),
        }
    }
}

impl std::error::Error for EntityIndexError {}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_form(form: &str) -> bool {
    !form.is_empty() && form.chars().count() <= 128 && form.chars().all(|c| !c.is_control())
}

fn auto_id(kind: EntityKind, label: &str) -> String {
    let prefix = match kind {
        EntityKind::Character => "auto:character:",
        EntityKind::Term => "auto:term:",
    };
    let mut id = String::with_capacity(prefix.len() + label.len() * 2);
    id.push_str(prefix);
    for byte in label.as_bytes() {
        let _ = write!(id, "{byte:02x}");
    }
    id
}

fn declared_term(text: &str) -> Option<&str> {
    let tail = text.trim_start().strip_prefix("【术语】")?.trim_start();
    let form = tail.split(['：', ':', '，', '\n']).next()?.trim();
    valid_form(form).then_some(form)
}

fn entries(
    book: &Book,
    options: &EntityIndexOptions,
    internal: bool,
) -> Result<Vec<EntityEntry>, EntityIndexError> {
    let mut ids = BTreeSet::new();
    let mut forms = BTreeSet::new();
    let chapter_ids: BTreeSet<_> = book.chapters.iter().map(|c| c.id.as_str()).collect();
    let mut rows = Vec::new();
    for definition in &options.definitions {
        if !internal && !valid_id(&definition.id) {
            return Err(EntityIndexError::InvalidId(definition.id.clone()));
        }
        if !ids.insert(definition.id.as_str()) {
            return Err(EntityIndexError::DuplicateId(definition.id.clone()));
        }
        let label = definition.label.trim();
        let aliases: BTreeSet<_> = definition.aliases.iter().map(|n| n.trim()).collect();
        if !valid_form(label) || aliases.iter().any(|alias| !valid_form(alias)) {
            return Err(EntityIndexError::InvalidLabel(definition.id.clone()));
        }
        let scope: BTreeSet<_> = definition.chapter_ids.iter().map(String::as_str).collect();
        if let Some(unknown) = scope.iter().find(|c| !chapter_ids.contains(**c)) {
            return Err(EntityIndexError::UnknownChapter((*unknown).to_string()));
        }
        forms.insert((definition.kind, label));
        forms.extend(aliases.iter().map(|alias| (definition.kind, *alias)));
        rows.push(EntityEntry {
            id: definition.id.clone(),
            kind: definition.kind,
            label: label.to_owned(),
            aliases: aliases
                .into_iter()
                .filter(|n| *n != label)
                .map(str::to_owned)
                .collect(),
            chapter_ids: scope.into_iter().map(str::to_owned).collect(),
            confirmed_by_dictionary: true,
        });
    }
    for block in book.chapters.iter().flat_map(|ch| ch.blocks.iter()) {
        for (kind, form) in [
            (EntityKind::Character, speaker(block)),
            (
                EntityKind::Term,
                (block.kind == BlockKind::Paragraph)
                    .then(|| declared_term(&block.text))
                    .flatten(),
            ),
        ] {
            if let Some(label) = form.filter(|label| forms.insert((kind, *label))) {
                rows.push(EntityEntry {
                    id: auto_id(kind, label),
                    kind,
                    label: label.to_owned(),
                    aliases: Vec::new(),
                    chapter_ids: Vec::new(),
                    confirmed_by_dictionary: false,
                });
            }
        }
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(rows)
}

fn ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn bounded(text: &str, start: usize, form: &str) -> bool {
    let end = start + form.len();
    (!form.starts_with(ascii_word) || !text[..start].chars().next_back().is_some_and(ascii_word))
        && (!form.ends_with(ascii_word) || !text[end..].chars().next().is_some_and(ascii_word))
}

fn offsets(text: &str) -> impl Iterator<Item = (usize, usize, char)> + '_ {
    text.char_indices().scan(0, |utf16, (byte, c)| {
        let prior = *utf16;
        *utf16 += c.len_utf16();
        Some((byte, prior, c))
    })
}

/// Exact, case-sensitive, longest surface at each position. Conflicting dictionary
/// definitions remain unresolved unless explicit chapter scoping leaves one ID.
/// Code and literal table spans are not lexical evidence.
pub fn build_entity_index(
    book: &Book,
    options: &EntityIndexOptions,
) -> Result<EntityIndex, EntityIndexError> {
    build_index(book, options, false)
}

fn build_index(
    book: &Book,
    options: &EntityIndexOptions,
    internal: bool,
) -> Result<EntityIndex, EntityIndexError> {
    let rows = entries(book, options, internal)?;
    let mut groups: BTreeMap<char, BTreeMap<&str, Vec<usize>>> = BTreeMap::new();
    for (i, entry) in rows.iter().enumerate() {
        for form in
            std::iter::once(entry.label.as_str()).chain(entry.aliases.iter().map(String::as_str))
        {
            if let Some(first) = form.chars().next() {
                groups
                    .entry(first)
                    .or_default()
                    .entry(form)
                    .or_default()
                    .push(i);
            }
        }
    }
    let surfaces: BTreeMap<_, Vec<_>> = groups
        .into_iter()
        .map(|(first, group)| {
            let mut sorted: Vec<_> = group.into_iter().collect();
            sorted.sort_by(|(a, _), (b, _)| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
            (first, sorted)
        })
        .collect();
    let mut mentions = Vec::new();
    let mut truncated = false;
    let limit = options.max_mentions.min(DEFAULT_LIMIT);
    'book: for (ci, chapter) in book.chapters.iter().enumerate() {
        for (bi, block) in chapter.blocks.iter().enumerate() {
            if block.kind == BlockKind::Separator {
                continue;
            }
            // Reuse the proofreader's exact literal spans. Keep UTF-8/UTF-16
            // positions in the original IR block rather than scanning a stripped copy.
            let text = block.text.strip_prefix('\u{feff}').unwrap_or(&block.text);
            let bom = block.text.len() - text.len();
            let mut literal = if text.contains(['`', '~', '|']) {
                detect_protect_regions(text)
            } else {
                Vec::new()
            }
            .into_iter()
            .map(|span| (span.start + bom, span.end + bom))
            .peekable();
            let mut scan_after = 0;
            for (start, start_utf16, c) in offsets(&block.text) {
                if start < scan_after {
                    continue;
                }
                while literal.peek().is_some_and(|&(_, end)| end <= start) {
                    literal.next();
                }
                let next_literal_start = literal.peek().map(|&(start, _)| start);
                if next_literal_start.is_some_and(|literal_start| literal_start <= start) {
                    continue;
                }
                let Some(group) = surfaces.get(&c) else {
                    continue;
                };
                let hit = group.iter().find_map(|(form, entries)| {
                    if !block.text[start..].starts_with(*form)
                        || !bounded(&block.text, start, form)
                        || next_literal_start
                            .is_some_and(|literal_start| literal_start < start + form.len())
                    {
                        return None;
                    }
                    let candidates: Vec<_> = entries
                        .iter()
                        .filter_map(|i| {
                            let entry = &rows[*i];
                            (entry.chapter_ids.is_empty()
                                || entry.chapter_ids.binary_search(&chapter.id).is_ok())
                            .then_some(entry)
                        })
                        .collect();
                    (!candidates.is_empty()).then_some((*form, candidates))
                });
                let Some((form, candidates)) = hit else {
                    continue;
                };
                if mentions.len() >= limit {
                    truncated = true;
                    break 'book;
                }
                let end = start + form.len();
                mentions.push(EntityMention {
                    anchor: SourceAnchor::new(chapter, ci, Some(bi)),
                    start_byte: start,
                    end_byte: end,
                    start_utf16,
                    end_utf16: start_utf16 + form.encode_utf16().count(),
                    surface: form.to_owned(),
                    candidate_ids: candidates.iter().map(|entry| entry.id.clone()).collect(),
                });
                scan_after = end;
            }
        }
    }
    Ok(EntityIndex {
        entries: rows,
        mentions,
        truncated,
    })
}

pub(crate) fn defaults_for_bi(book: &Book, options: &crate::BiOptions) -> EntityIndex {
    let names: BTreeSet<_> = options
        .character_names
        .iter()
        .map(|s| s.trim())
        .filter(|s| valid_form(s))
        .collect();
    let mut terms = BTreeMap::<&str, BTreeSet<&str>>::new();
    for rule in &options.terms {
        let form = rule.preferred.trim();
        if valid_form(form) {
            terms.entry(form).or_default().extend(
                rule.variants
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| valid_form(s)),
            );
        }
    }
    let definitions = names
        .iter()
        .map(|name| (EntityKind::Character, *name, Vec::new()))
        .chain(terms.into_iter().map(|(name, aliases)| {
            (
                EntityKind::Term,
                name,
                aliases.into_iter().map(str::to_owned).collect(),
            )
        }))
        .map(|(kind, name, aliases)| EntityDefinition {
            id: format!("dict:{}", auto_id(kind, name)),
            kind,
            label: name.to_owned(),
            aliases,
            chapter_ids: Vec::new(),
        })
        .collect();
    build_index(
        book,
        &EntityIndexOptions {
            definitions,
            ..Default::default()
        },
        true,
    )
    .unwrap_or_default()
}
