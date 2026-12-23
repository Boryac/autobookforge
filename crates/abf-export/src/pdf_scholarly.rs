//! Narrow, physical-page index projection for the verified digital Typst proof.
use abf_ir::{BlockKind, Book};
use abf_layout::{
    scholarly::{compile_scholarly, Run, ScholarlyBook},
    LayoutSettings,
};
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write};

use crate::ExportError;

const MAX_OCCURRENCES: usize = 32;

pub(super) enum Piece {
    Text(String),
    Term { text: String, anchor: String },
}

pub(super) struct PreparedIndex {
    plan: ScholarlyBook,
    marked: BTreeMap<(usize, usize), Vec<Piece>>,
    ordered: Vec<String>,
}

fn layout_error(reason: &str) -> ExportError {
    ExportError::Layout(format!("Scholarly page index: {reason}"))
}

fn term_in_scope(term: &str) -> bool {
    (2..=12).contains(&term.chars().count()) && term.trim() == term
        && term.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || matches!(c, '\u{4e00}'..='\u{9fff}'))
}

fn ascii_word_continuation(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn adjacent_latin_word_char(c: char) -> bool {
    if c.is_ascii() {
        return ascii_word_continuation(c);
    }
    // Deliberately narrower than universal word segmentation: keep Han
    // and Kana adjacency valid, but do not cut a Latin letter/mark/number.
    static WORD: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let mut utf8 = [0; 4];
    WORD.get_or_init(|| regex::Regex::new(r"\A[\p{M}\p{Nd}[\p{Latin}&&\p{L}]]\z")
        .expect("static scholarly index boundary pattern"))
        .is_match(c.encode_utf8(&mut utf8))
}

impl PreparedIndex {
    pub(super) fn new(book: &Book, settings: &LayoutSettings) -> Result<Self, ExportError> {
        let plan = compile_scholarly(book).map_err(|e| ExportError::Layout(e.to_string()))?;
        let mut entries = BTreeMap::new();
        for entry in &plan.index {
            if !term_in_scope(&entry.term) {
                return Err(layout_error("term exceeds the bounded Han/ASCII proof scope"));
            }
            for occurrence in &entry.occurrences {
                if !term_in_scope(&occurrence.marker_term) {
                    return Err(layout_error("term exceeds the bounded Han/ASCII proof scope"));
                }
                entries.insert(occurrence.anchor.as_str(), occurrence.marker_term.as_ref());
            }
        }
        if !(1..=MAX_OCCURRENCES).contains(&entries.len()) {
            return Err(layout_error("expected 1-32 explicit authored term marks"));
        }
        let mut ordered = Vec::with_capacity(entries.len());
        let mut marked = BTreeMap::new();
        for (i, chapter) in book.chapters.iter().enumerate() {
            let visible: BTreeSet<_> = crate::html::chapter_note_plan(chapter, settings).body_blocks
                .into_iter().map(|(block, _)| block).collect();
            for (j, compiled) in plan.chapters[i].iter().enumerate() {
                if compiled.target.is_some() || compiled.source.iter().chain(compiled.translation.iter().flatten())
                    .any(|run| matches!(run, Run::Reference(_))) {
                    return Err(layout_error("scholarly cross-references are not part of this PDF proof"));
                }
                if compiled.translation.iter().flatten().any(|run| matches!(run, Run::IndexMarker(_))) {
                    return Err(layout_error("index marks in translations are not supported"));
                }
                if !compiled.source.iter().any(|run| matches!(run, Run::IndexMarker(_))) { continue; }
                let authored = &chapter.blocks[j];
                if !visible.contains(&j) || authored.kind != BlockKind::Paragraph || authored.translation.is_some()
                    || !authored.span.is_some_and(|span| !span.is_empty())
                {
                    return Err(layout_error("marks require source-anchored visible prose without translation"));
                }
                let mut pieces = Vec::new();
                for (run_index, run) in compiled.source.iter().enumerate() {
                    match run {
                        Run::Text(text) => pieces.push(Piece::Text(text.clone())),
                        Run::IndexMarker(occurrence) => {
                            let term = entries.get(occurrence.anchor.as_str()).copied()
                                .ok_or_else(|| layout_error("unmapped authored term anchor"))?;
                            let Some(Piece::Text(left)) = pieces.pop() else {
                                return Err(layout_error("mark must immediately follow its exact visible term"));
                            };
                            let Some(prefix) = left.strip_suffix(term) else {
                                return Err(layout_error("mark does not match its exact visibly preceding term"));
                            };
                            let right_continues = matches!(
                                compiled.source.get(run_index + 1),
                                Some(Run::Text(right)) if right.starts_with(adjacent_latin_word_char)
                            );
                            if (term.starts_with(ascii_word_continuation)
                                && prefix.ends_with(adjacent_latin_word_char))
                                || (term.ends_with(ascii_word_continuation) && right_continues)
                            {
                                return Err(layout_error("marked ASCII term must be a complete word or phrase"));
                            }
                            if !prefix.is_empty() { pieces.push(Piece::Text(prefix.to_owned())); }
                            pieces.push(Piece::Term { text: term.to_owned(), anchor: occurrence.anchor.clone() });
                            ordered.push(occurrence.anchor.clone());
                        }
                        Run::Reference(_) => return Err(layout_error("unprojected cross-reference")),
                    }
                }
                marked.insert((i, j), pieces);
            }
        }
        if ordered.len() != entries.len() {
            return Err(layout_error("not every marker was bound to a visible term"));
        }
        Ok(Self { plan, marked, ordered })
    }

    pub(super) fn block(&self, chapter: usize, block: usize) -> Option<&[Piece]> {
        self.marked.get(&(chapter, block)).map(Vec::as_slice)
    }

    pub(super) fn query_source(&self, source: &str) -> String {
        let mut query = source.to_string();
        query.push_str("\n#context { let anchors = (");
        for anchor in &self.ordered {
            // The scholarly parser generates numeric abf-index labels only.
            write!(query, "\"{anchor}\", ").unwrap();
        }
        query.push_str("); let pages = (counter(page).final().first(),) + anchors.map(key => locate(label(key)).page()); [#metadata(pages)<abf-physical-index-query>] }\n");
        query
    }

    pub(super) fn append_measured_pages(&self, mut source: String, raw: &[u8], zh: bool) -> Result<String, ExportError> {
        let measured = parse_page_array(raw, self.ordered.len() + 1)?;
        let body_page_count = measured[0];
        if measured[1..].iter().any(|p| *p > body_page_count) {
            return Err(layout_error("locators refer to a page past the measured source"));
        }
        let positions: BTreeMap<_, _> = self.ordered.iter().cloned().zip(measured.into_iter().skip(1)).collect();
        let index = self.plan.index_with_pages(&positions)
            .map_err(|err| ExportError::Layout(err.to_string()))?;
        source.push_str("\n#pagebreak()\n#context {\n");
        // Prove that final pagination still agrees with the scratch query.
        for (anchor, page) in &positions {
            writeln!(source, " assert(locate(label(\"{anchor}\")).page() == {page});").unwrap();
        }
        source.push_str("}\n");
        source.push_str(if zh { "#heading(level: 1)[术语索引]\n\n" } else { "#heading(level: 1)[Term index]\n\n" });
        for (entry, projected) in self.plan.index.iter().zip(index) {
            write!(source, "#text(\"{}\") ", projected.term).unwrap(); // term already limited to Han/ASCII
            for (offset, page) in projected.pages.iter().enumerate() {
                if offset != 0 { source.push_str(if zh { "、" } else { ", " }); }
                let anchor = entry.occurrences.iter().find(|o| positions.get(&o.anchor) == Some(page))
                    .ok_or_else(|| layout_error("no measured occurrence for index page"))?;
                write!(source, "#link(label(\"{}\"))[#text(\"{}\")]", anchor.anchor, page).unwrap();
            }
            source.push_str("\n\n");
        }
        Ok(source)
    }
}

fn parse_page_array(raw: &[u8], expected: usize) -> Result<Vec<u32>, ExportError> {
    let reject = || layout_error("incomplete or invalid physical page query");
    if raw.len() > 2048 { return Err(reject()); }
    let text = std::str::from_utf8(raw).map_err(|_| reject())?.trim();
    let array = text.strip_prefix('[').and_then(|s| s.strip_suffix(']')).ok_or_else(reject)?;
    let parts: Vec<_> = array.split(',').map(str::trim).collect();
    if parts.len() != expected { return Err(reject()); }
    parts.into_iter().map(|part| {
        if part.is_empty() || part.starts_with('0') || !part.bytes().all(|c| c.is_ascii_digit()) { return Err(reject()); }
        part.parse::<u32>().ok().filter(|n| (1..=10_000).contains(n)).ok_or_else(reject)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter, Span};
    #[test]
    fn scholarly_pdf_index_uses_only_explicit_visible_measured_terms() {
        let mut book = Book::new(BookMeta::default());
        let mut ch = Chapter::new("one", "One");
        ch.push(Block::paragraph("Wind[[idx:Wind]] Wind[[idx:Wind]].").with_span(Span::new(0, 34)));
        book.push(ch);
        let settings = LayoutSettings::default();
        let index = PreparedIndex::new(&book, &settings).unwrap();
        let raw = "[2,1,1]";
        let indexed = index.append_measured_pages("BODY".into(), raw.as_bytes(), false).unwrap();
        assert!(indexed.starts_with("BODY\n#pagebreak()"));
        assert_eq!(indexed.matches("#text(\"1\")").count(), 1);
        for malformed in ["[2,1]", "[2,1,0]", "[2,1,3]", "[2,1,1,]", "[2,\"1\",1]", "[2,1,1] extra"] {
            assert!(index.append_measured_pages(String::new(), malformed.as_bytes(), true).is_err());
        }
        book.chapters[0].blocks[0].text = "Windy[[idx:Wind]].".into();
        assert!(PreparedIndex::new(&book, &settings).is_err());
    }

    #[test]
    fn scholarly_pdf_index_holds_ascii_substrings_at_both_word_edges() {
        let settings = LayoutSettings::default();
        let fixture = |text: &str| {
            let mut book = Book::new(BookMeta::default());
            let mut chapter = Chapter::new("one", "One");
            chapter.push(Block::paragraph(text).with_span(Span::new(0, text.len())));
            book.push(chapter);
            book
        };
        for text in [
            "Wind[[idx:Wind]]mill.",
            "Wind[[idx:Wind]]_mill.",
            "_Wind[[idx:Wind]].",
            "IceWind[[idx:Wind]].",
            "pr\u{e9}print[[idx:print]].",
            "Wind[[idx:Wind]]\u{e9}.",
            "e\u{301}print[[idx:print]].",
            "Wind[[idx:Wind]]\u{301}.",
            "\u{ff11}Wind[[idx:Wind]].",
            "Wind[[idx:Wind]]\u{ff11}.",
        ] {
            let original = fixture(text);
            assert!(PreparedIndex::new(&original, &settings).is_err(), "{text:?}");
            assert_eq!(original, fixture(text));
        }
        for text in [
            "Wind[[idx:Wind]], and a second reference.",
            "\u{4e00}Wind[[idx:Wind]]\u{4e8c}.",
            "\u{30ab}Wind[[idx:Wind]]\u{30ca}." ,
            "A Wind force[[idx:Wind force]] description.",
            "古松风[[idx:松风]]入窗。",
        ] {
            let original = fixture(text);
            let proof = PreparedIndex::new(&original, &settings).unwrap();
            assert_eq!(proof.ordered.len(), 1);
            let visible: String = proof
                .block(0, 0)
                .unwrap()
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) | Piece::Term { text, .. } => text.as_str(),
                })
                .collect();
            let (prefix, marker) = text.split_once("[[idx:").unwrap();
            let (_, suffix) = marker.split_once("]]").unwrap();
            assert_eq!(visible, format!("{prefix}{suffix}"));
            assert!(proof.append_measured_pages("BODY".into(), b"[1,1]", false).is_ok());
            assert_eq!(original, fixture(text));
        }
    }

    #[test]
    fn grouped_scholarly_terms_keep_exact_per_marker_spelling() {
        let settings = LayoutSettings::default();
        let fixture = |text: &str| {
            let mut book = Book::new(BookMeta::default());
            let mut chapter = Chapter::new("one", "One");
            chapter.push(Block::paragraph(text).with_span(Span::new(0, text.len())));
            book.push(chapter);
            book
        };
        let original = fixture("Wind force[[idx:Wind force]] and wind force[[idx:wind  force]].");
        let proof = PreparedIndex::new(&original, &settings).unwrap();
        assert_eq!(proof.ordered.len(), 2);
        let mut visible = String::new();
        let mut marked = Vec::new();
        for part in proof.block(0, 0).unwrap() {
            match part {
                Piece::Text(text) => visible.push_str(text),
                Piece::Term { text, .. } => {
                    visible.push_str(text);
                    marked.push(text.as_str());
                }
            }
        }
        assert_eq!(visible, "Wind force and wind force.");
        assert_eq!(marked, ["Wind force", "wind force"]);
        let index = proof.append_measured_pages("BODY".into(), b"[2,1,2]", false).unwrap();
        assert_eq!(index.matches("#text(\"Wind force\")").count(), 1);
        assert!(index.contains("#link(label(\"abf-index-1\"))[#text(\"1\")]"));
        assert!(index.contains("#link(label(\"abf-index-2\"))[#text(\"2\")]"));

        let mismatch = fixture("Wind force[[idx:Wind force]] and Wind force[[idx:wind force]].");
        assert!(PreparedIndex::new(&mismatch, &settings).is_err());
    }
}

