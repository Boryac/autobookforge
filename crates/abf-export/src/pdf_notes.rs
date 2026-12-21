//! Typst projection of the same logical chapter-note model used by EPUB/HTML.

use abf_ir::{Block, BlockKind, Book};
use abf_layout::{DesignTokens, LayoutSettings};
use std::fmt::Write;

use crate::html::{chapter_note_plan, noteref_re};

fn literal(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push(' '),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn text(out: &mut String, s: &str) {
    if !s.is_empty() {
        out.push_str("#text(");
        literal(out, s);
        out.push(')');
    }
}

#[derive(Default)]
struct NoteReturns {
    visible: std::collections::BTreeMap<(usize, u32), usize>,
    total: usize,
    too_many: bool,
}

impl NoteReturns {
    fn next(&mut self, chapter: usize, note: u32) -> Option<usize> {
        let count = self.visible.entry((chapter, note)).or_default();
        if *count >= 32 || self.total >= 256 {
            self.too_many = true;
            return None;
        }
        *count += 1;
        self.total += 1;
        Some(*count)
    }
}

fn with_refs(
    out: &mut String, s: &str, chapter: usize, defined: &std::collections::BTreeSet<u32>,
    mut returns: Option<&mut NoteReturns>,
) {
    let mut offset = 0;
    for m in noteref_re().captures_iter(s) {
        let marker = m.get(0).unwrap();
        let Ok(number) = m[1].parse::<u32>() else {
            continue;
        };
        if !defined.contains(&number) {
            continue;
        }
        text(out, &s[offset..marker.start()]);
        write!(
            out,
            "#link(<abf-note-{chapter}-{number}>)[#super[{number}]]"
        )
        .unwrap();
        if let Some(occurrence) = returns.as_deref_mut().and_then(|state| state.next(chapter, number)) {
            // A label immediately following the link targets the original inline superscript
            // without inserting a glyph, box or new line (verified in pinned Typst 0.15.1).
            write!(out, "#label(\"abf-return-{chapter}-{number}-{occurrence}\")").unwrap();
        }
        offset = marker.end();
    }
    text(out, &s[offset..]);
}

#[derive(Clone, Copy)]
pub(super) struct VerseKeepBox {
    pub width_mm: f64,
    pub height_cap_mm: f64,
}

fn bounded_verse(
    out: &mut String, value: &str, chapter: usize,
    numbers: &std::collections::BTreeSet<u32>, proof: VerseKeepBox,
) -> bool {
    let mut rows = value.split('\n');
    let lines: Vec<_> = rows.by_ref().take(7).collect();
    if !(2..=6).contains(&lines.len()) || lines.iter().any(|row|
        row.trim().is_empty() || row.chars().take(121).count() > 120 || row.contains(['\r', '\t'])
    ) {
        return false;
    }
    out.push_str("#context { let rows = (");
    for row in lines {
        out.push('[');
        with_refs(out, row, chapter, numbers, None);
        out.push_str("], ");
    }
    let width = proof.width_mm;
    let cap = proof.height_cap_mm;
    write!(out, "); let stanza = rows.join(linebreak()); if rows.all(row => measure(row).width <= {width:.6}mm) and measure(block(width: {width:.6}mm, stanza)).height <= {cap:.6}mm {{ block(width: {width:.6}mm, breakable: false, stanza) }} else [").unwrap();
    with_refs(out, value, chapter, numbers, None);
    out.push_str("] }\n\n");
    true
}

fn body(
    out: &mut String, block: &Block, ch: usize, numbers: &std::collections::BTreeSet<u32>,
    mut returns: Option<&mut NoteReturns>, editorial_dialogue: bool, verse_keep: Option<VerseKeepBox>,
    scholarly: Option<&[crate::pdf_scholarly::Piece]>,
) {
    let already_rendered = matches!(block.kind, BlockKind::Verse)
        && verse_keep.is_some_and(|proof| bounded_verse(out, &block.text, ch, numbers, proof));
    if !already_rendered {
        match block.kind {
            BlockKind::Heading { level } => {
                write!(out, "#heading(level: {})[", level.clamp(1, 6)).unwrap();
            }
            BlockKind::Separator => {
                out.push_str("#align(center)[* * *]\n\n");
                return;
            }
            BlockKind::Quote | BlockKind::Exercise | BlockKind::KnowledgeBox | BlockKind::Sidebar => {
                out.push_str("#quote(block: true)[");
            }
            BlockKind::Dialogue if editorial_dialogue => out.push_str(
                "#block(width: 100%, breakable: true, stroke: (left: 0.7pt + rgb(\"#333333\")), inset: (left: 1.5em))["
            ),
            BlockKind::Dialogue => out.push_str("#pad(left: 1.5em)["),
            BlockKind::StageDirection => out.push_str("#align(center)[#emph["),
            BlockKind::Paragraph | BlockKind::Verse => {}
        }
        if let Some(pieces) = scholarly {
            use crate::pdf_scholarly::Piece;
            for piece in pieces {
                match piece {
                    Piece::Text(value) => with_refs(out, value, ch, numbers, None),
                    Piece::Term { text: visible, anchor } => {
                        out.push_str("#box[");
                        text(out, visible);
                        out.push_str("]#label(");
                        literal(out, anchor);
                        out.push(')');
                    }
                }
            }
        } else {
            with_refs(out, &block.text, ch, numbers, returns.as_deref_mut());
        }
        match block.kind {
            BlockKind::Heading { .. }
            | BlockKind::Quote
            | BlockKind::Exercise
            | BlockKind::KnowledgeBox
            | BlockKind::Sidebar
            | BlockKind::Dialogue => out.push(']'),
            BlockKind::StageDirection => out.push_str("]]"),
            _ => {}
        }
        out.push_str("\n\n");
    }
    if let Some(tr) = &block.translation {
        out.push_str("#emph[");
        with_refs(out, tr, ch, numbers, returns);
        out.push_str("]\n\n");
    }
}

pub(super) fn render(book: &Book, tokens: &DesignTokens, settings: &LayoutSettings) -> String {
    render_projection(book, tokens, settings,
        "#set page(width: 14.8cm, height: 21cm, margin: (x: 2cm, y: 2cm))", false, None, None, false, None, None)
}

pub(super) fn running_furniture(title: &str) -> String {
    let mut rules = String::from(
        "\n#set page(header: context {\n  let n = counter(page).get().first()\n  if n > 1 { align(if calc.rem(n, 2) == 1 {right} else {left}, text(size: 8pt, ",
    );
    literal(&mut rules, title);
    rules.push_str(")) }\n}, footer: context {\n  let n = counter(page).get().first()\n  if n > 1 { align(if calc.rem(n, 2) == 1 {right} else {left}, text(size: 8pt, counter(page).display(\"1\"))) }\n})");
    rules
}

/// Use the real matching opening heading in explicit interior proofs, not a second
/// generated chapter title. Ordinary PDF and standalone endnote export stay unchanged.
pub(super) fn render_interior_with_page(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
) -> String {
    render_projection(book, tokens, settings, page, true, None, None, false, None, None)
}

pub(super) fn render_editorial_dialogue_interior(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
) -> Result<String, crate::ExportError> {
    if !book.chapters.iter().any(|chapter| chapter_note_plan(chapter, settings).body_blocks.iter()
        .any(|(_, block)| matches!(block.kind, BlockKind::Dialogue) && !block.text.trim().is_empty()))
    {
        return Err(crate::ExportError::Layout("Editorial dialogue proof requires a visible typed dialogue block".into()));
    }
    Ok(render_projection(book, tokens, settings, page, true, None, None, true, None, None))
}

pub(super) fn render_verse_keep_interior(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str, proof: VerseKeepBox,
) -> String {
    render_projection(book, tokens, settings, page, true, None, None, false, Some(proof), None)
}

pub(super) fn render_scholarly_index_body(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
    index: &crate::pdf_scholarly::PreparedIndex,
) -> String {
    render_projection(book, tokens, settings, page, true, None, None, false, None, Some(index))
}

pub(super) fn render_interior_with_note_returns(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
) -> Result<String, crate::ExportError> {
    let size = book.chapters.iter().fold(book.meta.title.len(), |bytes, chapter| {
        chapter.blocks.iter().fold(bytes.saturating_add(chapter.title.len()), |n, block| n
            .saturating_add(block.text.len())
            .saturating_add(block.translation.as_ref().map_or(0, String::len)))
    });
    if size > 8 * 1024 * 1024 || book.chapters.len() > 4096 || book.total_blocks() > 100_000 {
        return Err(crate::ExportError::Layout("Digital note return proof exceeds text or chapter limits".into()));
    }
    let mut returns = NoteReturns::default();
    let projection = render_projection(book, tokens, settings, page, true, None, Some(&mut returns), false, None, None);
    if returns.too_many {
        return Err(crate::ExportError::Layout("Digital note return proof supports at most 32 visible references per note and 256 in total".into()));
    }
    if returns.total == 0 {
        return Err(crate::ExportError::Layout("Digital note return proof needs at least one visible reference to a defined note".into()));
    }
    Ok(projection)
}

pub(super) const ARCHIVAL_PROOF_HEIGHT_MM: f64 = 95.0;

pub(super) struct ArchivalProofPlate<'a> {
    pub chapter: usize,
    pub block: usize,
    pub caption: &'a str,
    pub alt: &'a str,
    pub credit: crate::editorial_figures::VerifiedFigureCredit,
}

pub(super) fn render_archival_interior_with_page(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
    plate: &ArchivalProofPlate<'_>,
) -> String {
    render_projection(book, tokens, settings, page, true, Some(plate), None, false, None, None)
}

fn render_projection(
    book: &Book, tokens: &DesignTokens, settings: &LayoutSettings, page: &str,
    prefer_authored_opening: bool, archival: Option<&ArchivalProofPlate<'_>>,
    mut returns: Option<&mut NoteReturns>, editorial_dialogue: bool, verse_keep: Option<VerseKeepBox>,
    scholarly: Option<&crate::pdf_scholarly::PreparedIndex>,
) -> String {
    let font = tokens
        .font_serif
        .split(',')
        .next()
        .unwrap_or("Noto Serif SC")
        .trim()
        .trim_matches('\'');
    let mut out = String::from(page);
    out.push_str("\n#set text(font: (");
    literal(&mut out, font);
    // Validate opted-in numeric token interpolation even for directly constructed tokens.
    let size = tokens.base_font_size.max(1);
    let leading = if tokens.line_height.is_finite() && tokens.line_height >= 0.0 {
        tokens.line_height
    } else {
        1.4
    };
    writeln!(
        out,
        ",), size: {size}pt)\n#set par(justify: true, leading: {leading}em)"
    )
    .unwrap();
    out.push_str("#align(center)[#strong[");
    text(&mut out, &book.meta.title);
    out.push_str("]]\n\n");

    let mut groups = Vec::new();
    for (ch, chapter) in book.chapters.iter().enumerate() {
        let plan = chapter_note_plan(chapter, settings);
        out.push_str("#pagebreak()\n");
        // The legacy Markdown parser projects the first source heading both as
        // chapter metadata and as its authored body block. Never discard body blocks.
        let has_authored_opening = prefer_authored_opening
            && plan.body_blocks.first().is_some_and(|(index, block)| {
                *index == 0
                    && matches!(block.kind, BlockKind::Heading { level: 1 })
                    && block.span.is_some_and(|span| !span.is_empty())
                    && block.text == chapter.title
            });
        if !has_authored_opening {
            out.push_str("#heading(level: 1)[");
            text(&mut out, &chapter.title);
            out.push_str("]\n\n");
        }
        for (index, block) in plan.body_blocks {
            body(&mut out, block, ch, &plan.assigned, returns.as_deref_mut(), editorial_dialogue, verse_keep,
                scholarly.and_then(|plan| plan.block(ch, index)));
            if let Some(plate) = archival.filter(|a| a.chapter == ch && a.block == index) {
                writeln!(out, "#block(width: 100%, breakable: false)[#align(center)[#image(\"archive.jpg\", height: {ARCHIVAL_PROOF_HEIGHT_MM:.1}mm, alt:").unwrap();
                literal(&mut out, plate.alt);
                out.push_str(")\n#v(1.5mm)\n#text(size: 9pt, ");
                literal(&mut out, plate.caption);
                out.push_str(")]]\n\n");
            }
        }
        if !plan.notes.is_empty() {
            groups.push((ch, &chapter.title, plan.notes));
        }
    }
    if !groups.is_empty() {
        out.push_str("#pagebreak()\n#heading(level: 1)[");
        text(
            &mut out,
            if book
                .meta
                .language
                .as_deref()
                .is_some_and(|s| s.starts_with("zh"))
            {
                "尾注"
            } else {
                "Endnotes"
            },
        );
        out.push_str("]\n\n");
        for (ch, title, notes) in groups {
            out.push_str("#heading(level: 2)[");
            text(&mut out, title);
            out.push_str("]\n\n");
            for (number, note) in notes {
                out.push_str("#block[");
                text(&mut out, &format!("[{number}] {note}"));
                writeln!(out, "] <abf-note-{ch}-{number}>\n").unwrap();
                if let Some(count) = returns.as_ref().and_then(|state| state.visible.get(&(ch, number))) {
                    let zh = book.meta.language.as_deref().is_some_and(|lang| lang.starts_with("zh"));
                    let return_label = if zh { "\u{8fd4}\u{56de}\u{5f15}\u{7528}" } else { "Return to reference" };
                    out.push_str("#text(size: 9pt)[");
                    for occurrence in 1..=*count {
                        if occurrence > 1 { out.push_str(" · "); }
                        write!(out, "#link(<abf-return-{ch}-{number}-{occurrence}>)[{return_label} {occurrence}]").unwrap();
                    }
                    out.push_str("]\n\n");
                }
            }
        }
    }
    if let Some(plate) = archival {
        let heading = if book.meta.language.as_deref().is_some_and(|lang| lang.starts_with("zh")) {
            "圖版來源"
        } else { "Figure credit" };
        out.push_str("#pagebreak()\n#heading(level: 1)[");
        text(&mut out, heading);
        out.push_str("]\n\n");
        text(&mut out, plate.credit.label);
        out.push_str("\n\n#link(");
        literal(&mut out, plate.credit.source_url);
        out.push_str(")[");
        text(&mut out, plate.credit.source_url);
        out.push_str("]\n\n#link(\"https://creativecommons.org/publicdomain/zero/1.0/\")[CC0 1.0]\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    #[test]
    fn typed_verse_keep_only_wraps_bounded_lines() {
        let proof = VerseKeepBox { width_mm: 108.0, height_cap_mm: 75.0 };
        let numbers = std::collections::BTreeSet::from([1]);
        let original = "First typed line.[^1]
Second typed line.";
        let mut out = String::new();
        assert!(bounded_verse(&mut out, original, 0, &numbers, proof));
        assert!(out.contains("measure(row).width <= 108.000000mm"));
        assert!(out.contains(".height <= 75.000000mm"));
        assert!(out.contains("breakable: false"));
        assert_eq!(out.matches("#link(<abf-note-0-1>)").count(), 2); // separate exclusive branches
        for long in ["one".to_owned(), "one
".to_owned(), ("x".repeat(121) + "
two"),
            (0..7).map(|_| "verse").collect::<Vec<_>>().join("
")]
        {
            let mut unchanged = String::new();
            assert!(!bounded_verse(&mut unchanged, &long, 0, &numbers, proof));
            assert!(unchanged.is_empty());
        }
    }

    #[test]
    fn editorial_dialogue_styles_only_typed_visible_blocks() {
        let settings = LayoutSettings::default();
        let tokens = DesignTokens::default_simple();
        let mut book = Book::new(abf_ir::BookMeta { title: "Dialogue control".into(), ..Default::default() });
        let mut chapter = abf_ir::Chapter::new("dialogue", "Chapter");
        chapter.push(Block::paragraph("Guide: plain isolated line"));
        book.push(chapter.clone());
        assert!(render_editorial_dialogue_interior(&book, &tokens, &settings, "").is_err());
        chapter.push(Block::dialogue("Guide: visible <ink> [plain] before note.[^1]"));
        chapter.push(Block::paragraph("[^1]: First note stays literal."));
        book.chapters[0] = chapter;
        let baseline = render_interior_with_page(&book, &tokens, &settings, "");
        let styled = render_editorial_dialogue_interior(&book, &tokens, &settings, "").unwrap();
        let rule = "#block(width: 100%, breakable: true, stroke: (left: 0.7pt + rgb(\"#333333\")), inset: (left: 1.5em))[";
        assert_eq!(styled.matches(rule).count(), 1);
        assert_eq!(styled.replace(rule, "#pad(left: 1.5em)["), baseline);
    }

    #[test]
    fn digital_note_returns_track_only_local_visible_defined_refs_and_guard_bounds() {
        let mut book = Book::new(BookMeta { title: "Returns".into(), ..Default::default() });
        let mut first = Chapter::new("first", "First");
        let mut first_text = Block::paragraph("A [^1] again [^1], unassigned [^9].");
        first_text.translation = Some("Translated second line [^1].".into());
        first.push(first_text);
        first.push(Block::paragraph("[^1]: Note one."));
        first.push(Block::paragraph("[^2]: An unused note."));
        book.push(first);
        let mut second = Chapter::new("second", "Second");
        second.push(Block::paragraph("Independent [^1]."));
        second.push(Block::paragraph("[^1]: Independent note."));
        book.push(second);
        let tokens = DesignTokens::default_simple();
        let settings = LayoutSettings::default();
        let plain = render_interior_with_page(&book, &tokens, &settings, "");
        let enhanced = render_interior_with_note_returns(&book, &tokens, &settings, "").unwrap();
        assert!(!plain.contains("abf-return-"));
        for id in ["0-1-1", "0-1-2", "0-1-3", "1-1-1"] {
            assert!(enhanced.contains(&format!("#label(\"abf-return-{id}\")")));
            assert!(enhanced.contains(&format!("#link(<abf-return-{id}>)")));
        }
        assert!(!enhanced.contains("abf-return-0-2") && !enhanced.contains("abf-return-0-9"));
        assert!(enhanced.contains("unassigned [^9]."));
        let mut none = Book::new(BookMeta::default());
        let mut ch = Chapter::new("none", "No defined reference");
        ch.push(Block::paragraph("Unresolved [^1]."));
        none.push(ch);
        assert!(render_interior_with_note_returns(&none, &tokens, &settings, "").is_err());
        book.chapters[0].push(Block::paragraph(format!("Visible repeated references: {}", "[^1] ".repeat(33))));
        assert!(render_interior_with_note_returns(&book, &tokens, &settings, "").is_err());
    }

    #[test]
    fn groups_only_recognized_notes_and_emits_literal_typst_endnotes() {
        let mut book = Book::new(BookMeta {
            title: "Safe endnotes fixture".into(),
            ..BookMeta::default()
        });
        for (id, title, main, note) in [
            (
                "first",
                "First Group",
                "ALPHA BODY [^1] and again [^1], unresolved [^9].",
                r#"Alpha note: #panic("NOT CODE") [literal] \"#,
            ),
            (
                "second",
                "Second Group",
                "BETA BODY [^1].",
                "Beta note & <literal>.",
            ),
        ] {
            let mut ch = Chapter::new(id, title);
            ch.push(Block::paragraph(main));
            ch.push(Block::paragraph(format!("[^1]: {note}")));
            book.push(ch);
        }
        let tokens = DesignTokens::default_simple();
        let settings = LayoutSettings::default();
        let src = render(&book, &tokens, &settings);
        assert_eq!(src.matches("#link(<abf-note-0-1>)").count(), 2);
        assert_eq!(src.matches("#link(<abf-note-1-1>)").count(), 1);
        assert!(src.contains(r#"#text(", unresolved [^9].")"#));
        assert!(src.contains(r#"#text("[1] Alpha note: #panic(\"NOT CODE\") [literal] \\")"#));
        assert!(src.contains(r#"#text("[1] Beta note & <literal>.")"#));
        assert!(src.find("BETA BODY").unwrap() < src.find("Endnotes").unwrap());
        assert!(src.find("Alpha note:").unwrap() < src.find("Beta note").unwrap());

    }
    #[test]
    fn interior_reuses_only_the_matching_authored_opening_h1_without_losing_other_headings() {
        use abf_ir::Span;
        let mut book = Book::new(BookMeta { title: "Distinct main title".into(), ..Default::default() });
        let span = Span::new(5, 15);
        let mut exact = Chapter::new("one", "Exact opener");
        let mut opener = Block::heading(1, "Exact opener").with_span(span);
        opener.translation = Some("Opening translation".into());
        exact.push(opener);
        exact.push(Block::paragraph("Leading text with note [^1]."));
        exact.push(Block::heading(2, "Exact opener").with_span(Span::new(80, 90)));
        exact.push(Block::paragraph("[^1]: retained body note."));
        book.push(exact);
        let mut h2 = Chapter::new("two", "First H2");
        h2.push(Block::heading(2, "First H2").with_span(span));
        book.push(h2);
        let mut no_span = Chapter::new("three", "Generated heading");
        no_span.push(Block::heading(1, "Generated heading"));
        book.push(no_span);
        let mut distinct = Chapter::new("four", "Metadata title");
        distinct.push(Block::heading(1, "Different author heading").with_span(span));
        book.push(distinct);
        let mut preamble = Chapter::new("five", "After paragraph");
        preamble.push(Block::paragraph("Do not silently delete later headings."));
        preamble.push(Block::heading(1, "After paragraph").with_span(span));
        book.push(preamble);
        let tokens = DesignTokens::default_simple();
        let settings = LayoutSettings::default();
        let page = "#set page(width:148mm,height:210mm)";
        let legacy = render(&book, &tokens, &settings);
        let current = render_interior_with_page(&book, &tokens, &settings, page);
        let (body, notes) = current.split_at(current.find("#text(\"Endnotes\")").unwrap());
        let (old_body, _) = legacy.split_at(legacy.find("#text(\"Endnotes\")").unwrap());
        assert_eq!(old_body.matches("#text(\"Exact opener\")").count(), 3);
        assert_eq!(body.matches("#text(\"Exact opener\")").count(), 2);
        assert_eq!(body.matches("#heading(level: 1)[#text(\"Exact opener\")]").count(), 1);
        assert!(body.contains("#heading(level: 2)[#text(\"Exact opener\")]"));
        assert_eq!(body.matches("Opening translation").count(), 1);
        assert_eq!(body.matches("#link(<abf-note-0-1>)").count(), 1);
        assert!(notes.contains("#heading(level: 2)[#text(\"Exact opener\")]"));
        assert!(notes.contains("retained body note.") && notes.contains("<abf-note-0-1>"));
        assert_eq!(body.matches("#text(\"First H2\")").count(), 2);
        assert_eq!(body.matches("#text(\"Generated heading\")").count(), 2);
        assert_eq!(body.matches("#text(\"After paragraph\")").count(), 2);
        assert!(body.contains("Metadata title") && body.contains("Different author heading"));
    }


}
