//! Deterministic scholarly cross-references and term indexes (PRD #04).
//!
//! Place a target at the beginning of a block: `{#sec:intro}`, `{#fig:diagram}`,
//! `{#tbl:summary}` or `{#eq:energy}`. Refer to it anywhere with `[[ref:fig:diagram]]`.
//! Mark an index occurrence with `[[idx:Photosynthesis]]`; the mark is invisible
//! and indexes the exact inline position. Escape inline syntax with a leading
//! backslash. No changes are made to ordinary bibliography markers like `[@doe]`.

use abf_ir::{BlockKind, Book};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetKind {
    Section,
    Figure,
    Table,
    Equation,
}

impl TargetKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Section => "sec",
            Self::Figure => "fig",
            Self::Table => "tbl",
            Self::Equation => "eq",
        }
    }

    fn parse(tag: &str) -> Option<Self> {
        match tag {
            "sec" => Some(Self::Section),
            "fig" => Some(Self::Figure),
            "tbl" => Some(Self::Table),
            "eq" => Some(Self::Equation),
            _ => None,
        }
    }

    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Section => ("节", "Section"),
            Self::Figure => ("图", "Figure"),
            Self::Table => ("表", "Table"),
            Self::Equation => ("式", "Equation"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    /// Zero-based positions in the exact Book supplied to this pass.
    pub chapter: usize,
    pub block: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkMode {
    /// Single HTML document or printable HTML.
    SingleDocument,
    /// Relative links from the existing EPUB chapter naming scheme.
    ChapterXhtml,
}

fn href(anchor: &str, target_chapter: usize, from_chapter: usize, mode: LinkMode) -> String {
    if mode == LinkMode::SingleDocument || target_chapter == from_chapter {
        format!("#{anchor}")
    } else {
        format!("chapter-{target_chapter:03}.xhtml#{anchor}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub kind: TargetKind,
    pub anchor: String,
    pub location: Location,
    /// Numbered independently per kind; e.g. first figure in chapter 2 is 2.1.
    pub number: String,
}

impl Target {
    pub fn label(&self, language: &str) -> String {
        let (zh, en) = self.kind.names();
        if language
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("zh"))
        {
            format!("{zh} {}", self.number)
        } else {
            format!("{en} {}", self.number)
        }
    }

    pub fn href(&self, from_chapter: usize, mode: LinkMode) -> String {
        href(&self.anchor, self.location.chapter, from_chapter, mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexOccurrence {
    pub anchor: String,
    pub location: Location,
    /// This marker's spelling, with existing whitespace normalization, not the grouped index label.
    pub marker_term: std::sync::Arc<str>,
}

impl IndexOccurrence {
    pub fn href(&self, from_chapter: usize, mode: LinkMode) -> String {
        href(&self.anchor, self.location.chapter, from_chapter, mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Text(String),
    Reference(Target),
    IndexMarker(IndexOccurrence),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScholarlyBlock {
    pub target: Option<Target>,
    pub source: Vec<Run>,
    pub translation: Option<Vec<Run>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub term: String,
    pub occurrences: Vec<IndexOccurrence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScholarlyBook {
    /// Same chapter/block dimensions as the input; renderer retains the original IR styling.
    pub chapters: Vec<Vec<ScholarlyBlock>>,
    pub index: Vec<IndexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageIndexEntry {
    pub term: String,
    pub pages: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScholarlyError {
    #[error("invalid scholarly marker at chapter {at:?}: {reason}")]
    InvalidMarker { at: Location, reason: &'static str },
    #[error("duplicate scholarly target {anchor} at {at:?}; first seen at {first:?}")]
    DuplicateTarget {
        anchor: String,
        at: Location,
        first: Location,
    },
    #[error("unknown scholarly target {anchor} at {at:?}")]
    UnknownTarget { anchor: String, at: Location },
    #[error("no positive page number for index anchor {0}")]
    MissingPage(String),
}

impl ScholarlyBook {
    /// Convert semantic term anchors to real print page numbers. Empty, zero or
    /// missing entries are never replaced with guessed chapter/page numbers.
    pub fn index_with_pages(
        &self,
        layout_pages: &BTreeMap<String, u32>,
    ) -> Result<Vec<PageIndexEntry>, ScholarlyError> {
        self.index
            .iter()
            .map(|entry| {
                let mut pages = BTreeSet::new();
                for occurrence in &entry.occurrences {
                    let page = layout_pages
                        .get(&occurrence.anchor)
                        .copied()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| ScholarlyError::MissingPage(occurrence.anchor.clone()))?;
                    pages.insert(page);
                }
                Ok(PageIndexEntry {
                    term: entry.term.clone(),
                    pages: pages.into_iter().collect(),
                })
            })
            .collect()
    }
}

fn error(at: Location, reason: &'static str) -> ScholarlyError {
    ScholarlyError::InvalidMarker { at, reason }
}

fn target_key(value: &str, at: Location) -> Result<(TargetKind, String), ScholarlyError> {
    let Some((kind, key)) = value.split_once(':') else {
        return Err(error(at, "expected kind:key"));
    };
    let Some(kind) = TargetKind::parse(kind) else {
        return Err(error(at, "unknown target kind"));
    };
    let mut bytes = key.bytes();
    if key.len() > 64
        || !bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        || !bytes.all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(error(at, "target key must be 1–64 ASCII letters, digits, hyphens or underscores and start alphanumerically"));
    }
    Ok((kind, format!("abf-xref-{}-{key}", kind.id())))
}

fn prefix(
    text: &str,
    at: Location,
) -> Result<(Option<(TargetKind, String)>, &str), ScholarlyError> {
    let Some(rest) = text.trim_start().strip_prefix("{#") else {
        return Ok((None, text));
    };
    let Some((tag, caption)) = rest.split_once('}') else {
        return Err(error(at, "unclosed target"));
    };
    if caption.trim().is_empty() {
        return Err(error(at, "target requires a visible label or caption"));
    }
    Ok((Some(target_key(tag, at)?), caption.trim_start()))
}

fn normalized_index_term(value: &str) -> Option<String> {
    const MAX_SCALARS: usize = 80;
    // Collapsed whitespace occupies at most its original byte length.
    let mut term = String::with_capacity(value.len().min(MAX_SCALARS * 4));
    let mut count = 0;
    for word in value.split_whitespace() {
        if !term.is_empty() {
            if count == MAX_SCALARS {
                return None;
            }
            term.push(' ');
            count += 1;
        }
        for ch in word.chars() {
            if count == MAX_SCALARS || ch.is_control() {
                return None;
            }
            term.push(ch);
            count += 1;
        }
    }
    (!term.is_empty()).then_some(term)
}

struct InlineCompiler<'a> {
    targets: &'a BTreeMap<String, Target>,
    index: BTreeMap<String, IndexEntry>,
    occurrence_count: usize,
}

impl InlineCompiler<'_> {
    fn compile(&mut self, mut input: &str, at: Location) -> Result<Vec<Run>, ScholarlyError> {
        let mut out = Vec::new();
        let mut text = String::new();
        while !input.is_empty() {
            if let Some(rest) = input.strip_prefix("\\[[") {
                text.push_str("[[");
                input = rest;
                continue;
            }
            let (is_ref, rest) = if let Some(rest) = input.strip_prefix("[[ref:") {
                (true, rest)
            } else if let Some(rest) = input.strip_prefix("[[idx:") {
                (false, rest)
            } else {
                let ch = input.chars().next().expect("input is nonempty");
                text.push(ch);
                input = &input[ch.len_utf8()..];
                continue;
            };
            let Some((value, tail)) = rest.split_once("]]") else {
                return Err(error(at, "unclosed inline scholarly marker"));
            };
            if !text.is_empty() {
                out.push(Run::Text(std::mem::take(&mut text)));
            }
            if is_ref {
                let (_, anchor) = target_key(value, at)?;
                let target = self
                    .targets
                    .get(&anchor)
                    .ok_or_else(|| ScholarlyError::UnknownTarget { anchor, at })?;
                out.push(Run::Reference(target.clone()));
            } else {
                let Some(term) = normalized_index_term(value) else {
                    return Err(error(at, "index term must contain 1–80 visible characters"));
                };
                self.occurrence_count += 1;
                let occurrence = IndexOccurrence {
                    anchor: format!("abf-index-{}", self.occurrence_count),
                    location: at,
                    marker_term: std::sync::Arc::from(term.as_str()),
                };
                self.index
                    .entry(term.to_lowercase())
                    .or_insert_with(|| IndexEntry {
                        term,
                        occurrences: Vec::new(),
                    })
                    .occurrences
                    .push(occurrence.clone());
                out.push(Run::IndexMarker(occurrence));
            }
            input = tail;
        }
        if !text.is_empty() {
            out.push(Run::Text(text));
        }
        Ok(out)
    }
}

pub fn compile_scholarly(book: &Book) -> Result<ScholarlyBook, ScholarlyError> {
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    let mut parsed = Vec::new();
    for (chapter, ch) in book.chapters.iter().enumerate() {
        let mut numbers: BTreeMap<TargetKind, usize> = BTreeMap::new();
        let mut blocks = Vec::new();
        for (block, item) in ch.blocks.iter().enumerate() {
            let at = Location { chapter, block };
            let (marker, source) = prefix(&item.text, at)?;
            let target = if let Some((kind, anchor)) = marker {
                if kind == TargetKind::Section && !matches!(item.kind, BlockKind::Heading { .. }) {
                    return Err(error(at, "section target must begin a heading block"));
                }
                if let Some(old) = targets.get(&anchor) {
                    return Err(ScholarlyError::DuplicateTarget {
                        anchor,
                        at,
                        first: old.location,
                    });
                }
                let n = numbers.entry(kind).or_default();
                *n += 1;
                let target = Target {
                    kind,
                    anchor: anchor.clone(),
                    location: at,
                    number: format!("{}.{}", chapter + 1, n),
                };
                targets.insert(anchor, target.clone());
                Some(target)
            } else {
                None
            };
            blocks.push((at, target, source, item.translation.as_deref()));
        }
        parsed.push(blocks);
    }
    let mut compiler = InlineCompiler {
        targets: &targets,
        index: BTreeMap::new(),
        occurrence_count: 0,
    };
    let mut chapters = Vec::new();
    for raw_chapter in parsed {
        let mut blocks = Vec::new();
        for (at, target, source, translation) in raw_chapter {
            let source = compiler.compile(source, at)?;
            if target.is_some()
                && !source.iter().any(|run| matches!(run, Run::Text(text) if !text.trim().is_empty()))
            {
                return Err(error(at, "target requires literal authored source text"));
            }
            let translation = if let Some(translated) = translation {
                if translated.trim_start().starts_with("{#") {
                    return Err(error(
                        at,
                        "declare a target once in the source block, not in its translation",
                    ));
                }
                Some(compiler.compile(translated, at)?)
            } else {
                None
            };
            blocks.push(ScholarlyBlock {
                target,
                source,
                translation,
            });
        }
        chapters.push(blocks);
    }
    Ok(ScholarlyBook {
        chapters,
        index: compiler.index.into_values().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn fixture() -> Book {
        let mut b = Book::new(BookMeta::default());
        let mut first = Chapter::new("first", "First");
        first.push(Block::heading(2, "{#sec:intro} Introduction"));
        first.push(Block::paragraph(
            "See [[ref:fig:signal]] and [@doe]. 海风[[idx:Ocean Wind]]",
        ));
        let mut second = Chapter::new("second", "Second");
        second.push(Block::paragraph("{#fig:signal} Signal under observation"));
        second.push(Block::paragraph("{#eq:energy} Energy equation"));
        second.push(
            Block::paragraph("Ocean wind[[idx:ocean  wind]]，海风[[idx:海风]]。")
                .with_translation("Equation: [[ref:eq:energy]]."),
        );
        b.push(first);
        b.push(second);
        b
    }

    #[test]
    fn resolves_forward_and_cross_chapter_refs_without_changing_bibliography_markers() {
        let book = compile_scholarly(&fixture()).unwrap();
        assert_eq!(book, compile_scholarly(&fixture()).unwrap());
        let Run::Reference(figure) = &book.chapters[0][1].source[1] else {
            panic!()
        };
        assert_eq!(figure.label("zh-CN"), "图 2.1");
        assert_eq!(
            figure.href(0, LinkMode::ChapterXhtml),
            "chapter-001.xhtml#abf-xref-fig-signal"
        );
        assert_eq!(
            figure.href(0, LinkMode::SingleDocument),
            "#abf-xref-fig-signal"
        );
        assert_eq!(
            figure.href(1, LinkMode::ChapterXhtml),
            "#abf-xref-fig-signal"
        );
        assert_eq!(
            book.chapters[0][1].source[2],
            Run::Text(" and [@doe]. 海风".into())
        );
        let tr = book.chapters[1][2].translation.as_ref().unwrap();
        let Run::Reference(equation) = &tr[1] else {
            panic!()
        };
        assert_eq!(equation.label("en"), "Equation 2.1");
    }

    #[test]
    fn groups_terms_and_backfills_only_measured_pages() {
        let book = compile_scholarly(&fixture()).unwrap();
        assert_eq!(book.index[0].term, "Ocean Wind");
        assert_eq!(book.index[0].occurrences.len(), 2);
        assert_eq!(book.index[1].term, "海风");
        assert_eq!(
            book.index[0].occurrences[0].href(1, LinkMode::ChapterXhtml),
            "chapter-000.xhtml#abf-index-1"
        );
        assert_eq!(
            book.index_with_pages(&BTreeMap::new()),
            Err(ScholarlyError::MissingPage("abf-index-1".into()))
        );
        let pages = BTreeMap::from([
            ("abf-index-1".into(), 2),
            ("abf-index-2".into(), 2),
            ("abf-index-3".into(), 4),
        ]);
        let resolved = book.index_with_pages(&pages).unwrap();
        assert_eq!(resolved[0].pages, vec![2]);
        assert_eq!(resolved[1].pages, vec![4]);
    }

    #[test]
    fn rejects_duplicate_missing_and_malformed_targets() {
        let mut b = fixture();
        b.chapters[1].blocks[1] = Block::paragraph("{#fig:signal} duplicate");
        assert!(matches!(
            compile_scholarly(&b),
            Err(ScholarlyError::DuplicateTarget { .. })
        ));
        b.chapters[1].blocks[1] = Block::paragraph("{#eq:other} different");
        assert!(matches!(
            compile_scholarly(&b),
            Err(ScholarlyError::UnknownTarget { .. })
        ));
        b.chapters[1].blocks[1] = Block::paragraph("{#fig:<x>} unsafe");
        assert!(matches!(
            compile_scholarly(&b),
            Err(ScholarlyError::InvalidMarker { .. })
        ));
    }

    #[test]
    fn scholarly_target_requires_literal_source_caption_after_marker_parsing() {
        for caption in [
            "{#sec:intro} [[idx:Wind]]",
            "{#sec:intro} [[ref:fig:signal]]",
            "{#sec:intro} [[idx:Wind]] \u{3000} [[ref:fig:signal]]",
        ] {
            let mut book = fixture();
            book.chapters[0].blocks[0] = Block::heading(2, caption)
                .with_translation("A translated caption cannot replace source text.");
            let original = book.clone();
            assert!(matches!(
                compile_scholarly(&book),
                Err(ScholarlyError::InvalidMarker { at: Location { chapter: 0, block: 0 }, .. })
            ), "{caption:?}");
            assert_eq!(book, original);
        }

        let mut book = fixture();
        book.chapters[0].blocks[0] = Block::heading(
            2, r"{#sec:intro} \[[literal]] and [[ref:fig:signal]][[idx:Wind]]",
        );
        let result = compile_scholarly(&book).unwrap();
        let target = &result.chapters[0][0];
        assert_eq!(target.target.as_ref().unwrap().anchor, "abf-xref-sec-intro");
        assert!(matches!(target.source.as_slice(), [
            Run::Text(literal), Run::Reference(_), Run::IndexMarker(_)
        ] if literal == "[[literal]] and "));
    }


    #[test]
    fn index_term_cap_counts_normalized_unicode_scalars() {
        let compile_with = |term: &str| {
            let mut book = Book::new(BookMeta::default());
            let mut chapter = Chapter::new("first", "First");
            chapter.push(Block::paragraph(format!("Text [[idx:{term}]].")));
            book.push(chapter);
            compile_scholarly(&book)
        };
        let prefix = "\u{98a8}".repeat(78);
        let raw = format!("\t{prefix}\u{3000}\nX\u{2003}");
        let result = compile_with(&raw).unwrap();
        assert_eq!(result.index[0].term, format!("{prefix} X"));
        assert_eq!(result.index[0].term.chars().count(), 80);

        for invalid in [
            format!("{prefix}\u{3000}XY"),
            "a ".repeat(65_536),
            "\t \n\u{3000}".into(),
            "valid\u{0001}word".into(),
        ] {
            assert!(matches!(
                compile_with(&invalid),
                Err(ScholarlyError::InvalidMarker { at: Location { chapter: 0, block: 0 }, .. })
            ));
        }
    }

    #[test]
    fn escaped_inline_markup_remains_literal() {
        let mut b = fixture();
        b.chapters[0].blocks[1] = Block::paragraph(r"Literal \[[ref:sec:unknown]]");
        let compiled = compile_scholarly(&b).unwrap();
        assert_eq!(
            compiled.chapters[0][1].source,
            vec![Run::Text("Literal [[ref:sec:unknown]]".into())]
        );
    }
}
