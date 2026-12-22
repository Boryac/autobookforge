//! Opt-in EPUB whole-book roles. Author fields and resource claims remain separate.
use abf_ir::Book;
use serde::{Deserialize, Serialize};

use crate::{escape_html, html::{title_page_fragment, xhtml_document}, AnnotationPlacement, ExportError, MetFigureEdition, RenderedDoc};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WholeBookNotes {
    #[default]
    ChapterNotes,
    BookEndnotes,
}
impl WholeBookNotes {
    pub const fn placement(self) -> AnnotationPlacement {
        match self { Self::ChapterNotes => AnnotationPlacement::ChapterNotes, Self::BookEndnotes => AnnotationPlacement::BookEndnotes }
    }
}

/// An explicit reading edition, not an ISBN or imprint, fixed print recipe, or CSS input.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WholeBookOptions {
    #[serde(default)]
    pub cover_page: bool,
    #[serde(default)]
    pub half_title: bool,
    #[serde(default)]
    pub notes: WholeBookNotes,
    #[serde(default)]
    pub rear_rights: bool,
    /// Author-supplied literal production/edition text; never auto-filled.
    #[serde(default)]
    pub edition_note: Option<String>,
}

/// Minimal explicit metadata for a source-bound fixture or authored edition.
/// No publisher, ISBN, date, or accreditation fields are inferred from a filename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WholeBookSource {
    pub schema_version: u16,
    pub manuscript_blake3: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub rights: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

impl WholeBookSource {
    /// Caller must ingest these same exact bytes. Validates before yielding
    /// separate metadata; never mutates the parsed book, source, or metadata given.
    pub fn metadata_for_bytes(&self, bytes: &[u8], parsed: &abf_ir::BookMeta) -> Result<abf_ir::BookMeta, ExportError> {
        let invalid = |message: &str| ExportError::Layout(format!("Whole-book source: {message}"));
        if self.schema_version != 1 || bytes.is_empty() || bytes.len() > 32 * 1024 * 1024
            || self.manuscript_blake3 != abf_ir::content_fingerprint(bytes)
        { return Err(invalid("invalid schema, manuscript size, or stale source fingerprint")); }
        if !valid_literal(&self.title, 1024)
            || self.subtitle.as_deref().is_some_and(|v| !valid_literal(v, 800))
            || self.rights.as_deref().is_some_and(|v| !valid_literal(v, 800))
            || self.language.as_deref().is_some_and(|v| v.len() > 35 || !v.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                || v.split('-').any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_alphanumeric())))
        { return Err(invalid("title, subtitle, rights or language is invalid")); }
        Ok(abf_ir::BookMeta {
            title: self.title.clone(),
            subtitle: self.subtitle.clone().or_else(|| parsed.subtitle.clone()),
            rights: self.rights.clone().or_else(|| parsed.rights.clone()),
            language: self.language.clone().or_else(|| parsed.language.clone()),
            ..parsed.clone()
        })
    }
}

pub struct WholeBookEdition<'a> {
    pub profile_id: &'a str,
    pub options: &'a WholeBookOptions,
    /// Exactly approved local bytes and author-selected visible anchors, if present.
    pub figures: Option<&'a MetFigureEdition<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WholeBookRole {
    Cover, HalfTitle, Title, Contents, Chapter, Endnotes, Rights, FigureCredits, Edition,
}

pub(crate) const CSS: &str = r#"
.abf-whole-cover,.abf-whole-halftitle,.abf-whole-title,.abf-whole-rear {max-width:36em;margin:0 auto;}
.abf-whole-cover img {display:block;width:100%;max-width:100%;height:auto;margin:0 auto;}
.abf-whole-halftitle,.abf-whole-title {padding:18vh 1em 12vh;text-align:center;}
.abf-whole-title {padding-top:14vh;}
.abf-whole-halftitle h1,.abf-whole-title h1 {margin:0 0 1em;line-height:1.3;text-align:center;letter-spacing:.05em;}
.abf-whole-rear {padding:2em 1em 3em;}
.abf-whole-rear p {text-indent:0;line-height:1.65;}
@media print {.abf-whole-halftitle,.abf-whole-title {padding:16vh 1em 8vh;}}
.abf-whole-edition .abf-candidate-folio-quiet { max-width:34em; box-sizing:content-box; }
/* Keep the act opener and chapter hero separate from the narrative reading measure. */
.abf-whole-edition .abf-candidate-illustration-lead > .abf-paragraph:not(.abf-narrative-system),
.abf-whole-edition .abf-candidate-illustration-lead > .abf-dialogue,
.abf-whole-edition .abf-candidate-illustration-lead > blockquote,
.abf-whole-edition .abf-candidate-illustration-lead > .abf-heading,
.abf-whole-edition .abf-candidate-illustration-lead > .abf-footnotes-title,
.abf-whole-edition .abf-candidate-illustration-lead > .abf-footnote { max-width:36em; margin-left:auto; margin-right:auto; }
.abf-whole-edition .abf-candidate-illustration-lead > .abf-editorial-figure { display:block; }
.abf-whole-edition .abf-candidate-illustration-lead > .abf-editorial-figure img { max-width:25em; }
.abf-whole-edition .abf-candidate-illustration-lead > .abf-editorial-figure figcaption { border-left:0; margin:.65em auto 0; padding:.55em .35em .2em; border-top:1px solid #818a8c; word-wrap:break-word; overflow-wrap:anywhere; }
.abf-whole-edition section[role="doc-endnotes"], .abf-whole-edition .abf-whole-rear { box-sizing:content-box; max-width:34em; margin:0 auto; padding:1.75em .9em 2.5em; }
.abf-whole-edition .abf-whole-halftitle h1 { font-size:1.3em; font-weight:normal; letter-spacing:.09em; }
.abf-whole-edition .abf-whole-title h1 { font-size:2.2em; font-weight:bold; letter-spacing:.025em; }
@media screen and (max-width:22em) { .abf-whole-edition .abf-whole-title h1 { font-size:1.78em; } }
"#;

// This stylesheet is installed only for an explicitly authored ClassicalChapterPlan.
pub(crate) const CLASSICAL_CSS: &str = r#"
.abf-whole-edition .abf-classical-threshold .abf-candidate-opener {padding:3em .35em 1.7em;margin:0 0 2.15em;border-bottom:1px solid currentColor;}
.abf-whole-edition .abf-classical-record .abf-candidate-opener {padding:.6em .35em .7em .9em;margin:.8em 0 1.2em;border-bottom:0;border-left:.09em solid currentColor;}
.abf-whole-edition .abf-classical-record .abf-candidate-opener .abf-heading,
.abf-whole-edition .abf-classical-record .abf-candidate-opener .abf-candidate-title {font-size:1.65em;}
.abf-whole-edition .abf-classical-return .abf-candidate-opener {padding:2em .3em 1em;margin:1.25em auto 1.85em;border:0;max-width:22em;}
.abf-whole-edition .abf-classical-return .abf-candidate-opener .abf-heading,
.abf-whole-edition .abf-classical-return .abf-candidate-opener .abf-candidate-title {text-align:center;}
.abf-whole-edition .abf-classical-stanza {max-width:24em;margin:1.5em 0 1.85em 1.35em;padding:.25em .25em .25em .65em;border-left:1px solid currentColor;text-indent:0;line-height:1.93;overflow-wrap:anywhere;}
@media screen and (max-width:22em) {
  .abf-whole-edition .abf-classical-threshold .abf-candidate-opener {padding-top:1.7em;}
  .abf-whole-edition .abf-classical-stanza {margin-left:.35em;padding-left:.45em;}
}
"#;

// Static author-written message, not an alert or a notification to announce.
pub(crate) const NARRATIVE_SYSTEM_CSS: &str = r#"
.abf-whole-edition .abf-narrative-system {box-sizing:border-box;max-width:31em;margin:1.05em .18em 1.15em;padding:.55em .7em .58em;border-left:.2em solid #55666e;background-color:#edf0f1;color:#253236;font-size:.94em;line-height:1.55;text-indent:0;overflow-wrap:anywhere;}
@media print {.abf-whole-edition .abf-narrative-system {background:white;color:#181c1e;border-left-color:#505a5c;}}
"#;

fn valid_literal(text: &str, max_bytes: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max_bytes && !text.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}

pub(crate) fn validate_options(book: &Book, options: &WholeBookOptions, has_cover: bool) -> Result<(), ExportError> {
    let fail = |what: &str| ExportError::Layout(format!("Whole-book edition: {what}"));
    if !valid_literal(&book.meta.title, 1024) || book.chapters.is_empty() {
        return Err(fail("a literal title and at least one chapter are required"));
    }
    if options.cover_page && !has_cover { return Err(fail("cover page requires the rendered book cover")); }
    if options.edition_note.as_deref().is_some_and(|s| !valid_literal(s, 800)) {
        return Err(fail("edition note must be a bounded, nonblank literal"));
    }
    Ok(())
}

fn label<'a>(lang: &str, zh: &'a str, en: &'a str) -> &'a str {
    if lang.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("zh")) { zh } else { en }
}

fn doc(path: &str, name: &str, body_class: &str, lang: &str, fragment: &str, in_toc: bool) -> RenderedDoc {
    RenderedDoc { path: path.into(), title: name.into(), content: xhtml_document(name, body_class, lang, fragment), in_toc }
}


pub(crate) const HALF_TITLE_ART_PATH: &str = "images/half-title-moon-plum.jpg";

pub(crate) struct HalfTitleArtwork<'a> {
    pub bytes: &'a [u8],
}

impl<'a> HalfTitleArtwork<'a> {
    pub fn checked(edition: &WholeBookEdition<'_>, bytes: &'a [u8]) -> Result<Self, ExportError> {
        if !edition.options.half_title || edition.profile_id != "folio-quiet" {
            return Err(ExportError::Layout("Moon Plum artwork requires an explicit folio-quiet half-title".into()));
        }
        // Exact bounded 1080 x 1020 proportional derivative (P56); no caller paths or remote image.
        if bytes.len() as u64 != crate::EpubExporter::MOON_PLUM_HALF_TITLE_BYTES || abf_ir::content_fingerprint(bytes) !=
            "5a7fffce38dc3b1496e60a3c83c065ef033f42671f70929692cbe2ca231b4410"
        {
            return Err(ExportError::Layout("Moon Plum requires the exact verified local 1080px JPEG".into()));
        }
        Ok(Self { bytes })
    }

    pub const fn credit(&self) -> crate::editorial_figures::VerifiedFigureCredit {
        crate::editorial_figures::VerifiedFigureCredit {
            label: "Yan Hui, Plum Blossoms in Moonlight, first half of the 1300s. The Cleveland Museum of Art, Andrew R. and Martha Holden Jennings Fund, 1978.49. Proportionally downscaled from the museum JPEG; uncropped.",
            source_url: "https://www.clevelandart.org/art/1978.49",
        }
    }
}

pub(crate) const HALF_TITLE_ART_CSS: &str = r#"
.abf-half-title-illustration { margin:3em auto 0; padding:0; text-align:center; }
.abf-half-title-illustration img { display:block; max-width:100%; width:15em; height:auto; margin:auto; }
.abf-half-title-illustration figcaption { margin:.75em auto 0; font-size:.85em; text-indent:0; text-align:center; overflow-wrap:anywhere; }
"#;

/// Keep the existing one official nav.xhtml; package its manifest id in the spine
/// immediately after the length of this front partition. Never duplicate a TOC file.
#[cfg(test)]
pub(crate) fn front(book: &Book, body_class: &str, lang: &str, options: &WholeBookOptions) -> Vec<RenderedDoc> {
    front_with_artwork(book, body_class, lang, options, None)
}

pub(crate) fn front_with_artwork(book: &Book, body_class: &str, lang: &str, options: &WholeBookOptions, artwork: Option<&HalfTitleArtwork<'_>>) -> Vec<RenderedDoc> {
    let mut docs = Vec::new();
    let title = escape_html(&book.meta.title);
    if options.cover_page {
        // HTML width fits a 120px unstyled viewport. Do not set a height:
        // custom and legacy cover SVGs may have different intrinsic ratios.
        docs.push(doc("text/cover.xhtml", label(lang, "封面", "Cover"), body_class, lang,
            &format!("<section epub:type=\"cover\" class=\"abf-whole-cover\"><img role=\"doc-cover\" src=\"../images/cover.svg\" width=\"104\" alt=\"{title}\"/></section>"), false));
    }
    if options.half_title {
        let illustration = if artwork.is_some() {
            let alt = label(lang, "\u{5713}\u{7d79}\u{4e0a}\u{7684}\u{58a8}\u{6885}\u{659c}\u{679d}", "Branch of plum blossoms painted in ink on a round silk leaf");
            let caption = label(lang, "\u{984f}\u{8f1d}\u{300a}\u{6708}\u{6885}\u{5716}\u{300b}", "Plum Blossoms in Moonlight, Yan Hui");
            format!("<figure class=\"abf-half-title-illustration\"><img src=\"../{HALF_TITLE_ART_PATH}\" width=\"240\" alt=\"{alt}\"/><figcaption>{caption}</figcaption></figure>")
        } else { String::new() };
        docs.push(doc("text/half-title.xhtml", label(lang, "简式扉页", "Half title"), body_class, lang,
            &format!("<section epub:type=\"frontmatter halftitlepage\" class=\"abf-whole-halftitle\"><h1 epub:type=\"halftitle\">{title}</h1>{illustration}</section>"), false));
    }
    docs.push(doc("text/titlepage.xhtml", label(lang, "扉页", "Title page"), body_class, lang,
        &format!("<section epub:type=\"frontmatter titlepage\" class=\"abf-whole-title\">{}</section>", title_page_fragment(book)), false));
    docs
}

/// Credits are a role only if the supplied book-level asset was actually validated
/// and selected via its role-specific allowlist.
pub(crate) fn rear(book: &Book, body_class: &str, lang: &str, options: &WholeBookOptions, selected_figures: &[crate::editorial_figures::VerifiedFigureCredit]) -> Vec<RenderedDoc> {
    let mut docs = Vec::new();
    if options.rear_rights {
        if let Some(rights) = book.meta.rights.as_deref().filter(|value| !value.trim().is_empty()) {
            let name = label(lang, "权利声明", "Rights statement");
            docs.push(doc("text/rights.xhtml", name, body_class, lang,
                &format!("<section epub:type=\"backmatter copyright-page\" class=\"abf-whole-rear\"><h1>{name}</h1><p>{}</p></section>", escape_html(rights)), true));
        }
    }
    if !selected_figures.is_empty() {
        let name = label(lang, "图版来源", "Figure credits");
        let mut credit = format!("<section epub:type=\"backmatter credits\" class=\"abf-whole-rear\"><h1>{name}</h1>");
        let mut seen = Vec::new();
        for &asset in selected_figures {
            if seen.contains(&asset) { continue; }
            seen.push(asset);
            credit.push_str(&format!(
                "<p>{}</p><p><a href=\"{}\">{}</a> · <a href=\"https://creativecommons.org/publicdomain/zero/1.0/\">CC0 1.0</a></p>",
                escape_html(asset.label), asset.source_url, label(lang, "馆藏记录", "Museum record")
            ));
        }
        credit.push_str("</section>");
        docs.push(doc("text/figure-credits.xhtml", name, body_class, lang, &credit, true));
    }
    if let Some(note) = options.edition_note.as_deref() {
        let name = label(lang, "版本说明", "Edition note");
        docs.push(doc("text/edition.xhtml", name, body_class, lang,
            &format!("<section epub:type=\"backmatter colophon\" class=\"abf-whole-rear\"><h1>{name}</h1><p>{}</p></section>", escape_html(note)), true));
    }
    docs
}


/// One explicitly public, literal, author-selected edition-history entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicEditionHistoryEntry {
    pub id: String,
    pub public: bool,
    pub title: String,
    pub date: Option<String>,
    pub note: Option<String>,
}

fn valid_history_date(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-'
        || bytes.iter().enumerate().any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit()) {
        return false;
    }
    let year = s[..4].parse::<u16>().unwrap_or_default();
    let month = s[5..7].parse::<u8>().unwrap_or_default();
    let day = s[8..].parse::<u8>().unwrap_or_default();
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    };
    year != 0 && day != 0 && day <= days
}

pub fn validate_public_edition_history(entries: &[PublicEditionHistoryEntry]) -> Result<(), ExportError> {
    if !(2..=8).contains(&entries.len()) {
        return Err(ExportError::Layout("Public edition history requires 2 to 8 entries".into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for entry in entries {
        if !entry.public || entry.id.is_empty() || entry.id.len() > 48
            || !entry.id.bytes().enumerate().all(|(i, b)| b.is_ascii_lowercase() || b.is_ascii_digit() || (i != 0 && b == b'-'))
            || !seen.insert(entry.id.as_str())
            || !valid_literal(&entry.title, 240)
            || entry.date.as_deref().is_some_and(|date| !valid_history_date(date))
            || entry.note.as_deref().is_some_and(|note| !valid_literal(note, 800))
        {
            return Err(ExportError::Layout("Public edition history requires explicitly public unique IDs, bounded literal titles/notes and valid ISO dates when supplied".into()));
        }
    }
    Ok(())
}

pub(crate) const EDITION_HISTORY_CSS: &str = r#"
.abf-whole-edition .abf-edition-history h2 { font-size:1em; font-weight:bold; margin:1.3em 0 .25em; overflow-wrap:anywhere; }
.abf-whole-edition .abf-edition-history li { margin:.25em 0 0; overflow-wrap:anywhere; }
.abf-whole-edition .abf-edition-history time { display:block; font-variant-numeric:tabular-nums; }
"#;

pub(crate) fn edition_history(body_class: &str, lang: &str, entries: &[PublicEditionHistoryEntry]) -> RenderedDoc {
    let name = label(lang, "\u{7248}\u{672c}\u{6cbf}\u{9769}", "Edition history");
    let mut content = format!("<section epub:type=\"backmatter\" class=\"abf-whole-rear abf-edition-history\"><h1>{name}</h1><ol>");
    for entry in entries {
        content.push_str(&format!("<li id=\"edition-{}\"><h2>{}</h2>", entry.id, escape_html(&entry.title)));
        if let Some(date) = entry.date.as_deref() {
            content.push_str(&format!("<time datetime=\"{date}\">{date}</time>"));
        }
        if let Some(note) = entry.note.as_deref() {
            content.push_str(&format!("<p>{}</p>", escape_html(note)));
        }
        content.push_str("</li>");
    }
    content.push_str("</ol></section>");
    doc("text/edition-history.xhtml", name, body_class, lang, &content, true)
}


/// Explicit presentation of one already typed, visible authored turn.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueReadingTurn {
    pub chapter_id: String,
    pub block_index: usize,
    pub block_fingerprint: String,
}

pub fn dialogue_reading_turn_candidates<'a>(
    chapter: &'a abf_ir::Chapter, settings: &abf_layout::LayoutSettings,
) -> Vec<(usize, &'a abf_ir::Block)> {
    crate::html::chapter_note_plan(chapter, settings).body_blocks.into_iter().filter(|(_, block)| {
        matches!(block.kind, abf_ir::BlockKind::Dialogue)
            && matches!(abf_layout::classify(block, settings), abf_layout::BlockClass::Dialogue)
    }).collect()
}

pub(crate) fn prepare_dialogue_reading_turns(
    book: &Book, settings: &abf_layout::LayoutSettings, profile: &str, turns: &[DialogueReadingTurn],
) -> Result<std::collections::BTreeSet<(String, usize)>, ExportError> {
    let reject = |msg: &str| ExportError::Layout(format!("Dialogue reading width: {msg}"));
    if profile != "ribbon-romance" || settings.vertical || !(1..=8).contains(&turns.len()) {
        return Err(reject("choose 1 to 8 visible typed turns in horizontal Ribbon Romance"));
    }
    let mut selected = std::collections::BTreeSet::new();
    for turn in turns {
        let mut matched = book.chapters.iter().filter(|ch| ch.id == turn.chapter_id);
        let chapter = matched.next().ok_or_else(|| reject("unknown chapter"))?;
        if matched.next().is_some() { return Err(reject("ambiguous chapter")); }
        let (_, block) = dialogue_reading_turn_candidates(chapter, settings).into_iter()
            .find(|(index, _)| *index == turn.block_index)
            .ok_or_else(|| reject("selection is not a visible typed dialogue turn"))?;
        if crate::figure_block_fingerprint(block) != turn.block_fingerprint
            || !selected.insert((chapter.id.clone(), turn.block_index))
        {
            return Err(reject("stale or duplicate dialogue selection"));
        }
    }
    Ok(selected)
}

pub fn validate_dialogue_reading_turns(
    book: &Book, settings: &abf_layout::LayoutSettings, profile: &str, turns: &[DialogueReadingTurn],
) -> Result<(), ExportError> {
    prepare_dialogue_reading_turns(book, settings, profile, turns).map(|_| ())
}

pub(crate) const DIALOGUE_READING_CSS: &str = r#"
.abf-chapter.abf-candidate-ribbon-romance > .abf-dialogue.abf-dialogue-reading-width {
    display:block; max-width:none; margin:.55em 0; padding:.25em .38em;
    border:0; border-inline-start:1px solid #607279; border-radius:0; overflow-wrap:anywhere;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    #[test]
    fn cover_image_fits_a_narrow_reader_without_a_stylesheet() {
        let book = Book::new(BookMeta { title: "An author title".into(), ..Default::default() });
        let options = WholeBookOptions { cover_page: true, ..Default::default() };
        let front = front(&book, "abf-cjk", "en", &options);
        let image = front[0].content.split("<img ").nth(1).unwrap().split("/>").next().unwrap();
        assert!(image.contains(" width=\"104\""), "the unstyled cover must fit 120 CSS px minus default margins: {image}");
        assert!(!image.contains(" height="), "height must follow the actual SVG ratio");
    }

    #[test]
    fn exact_authored_metadata_keeps_unknown_publisher_and_isbn_empty() {
        let data = "卷一　薄霜".as_bytes();
        let request = WholeBookSource {
            schema_version: 1, manuscript_blake3: abf_ir::content_fingerprint(data),
            title: "薄霜簿".into(), subtitle: Some("三卷杂记".into()),
            rights: Some("原创虚构样稿。".into()), language: Some("zh-CN".into()),
        };
        let parsed = BookMeta::default();
        let accepted = request.metadata_for_bytes(data, &parsed).unwrap();
        assert_eq!(accepted.title, "薄霜簿");
        assert!(accepted.publisher.is_none() && accepted.isbn.is_none() && accepted.publish_date.is_none());
        assert!(parsed.title.is_empty());
        assert!(request.metadata_for_bytes(b"stale", &parsed).is_err());
    }

    #[test]
    fn author_fields_and_verified_asset_choice_are_only_rear_sources() {
        let mut book = Book::new(BookMeta { title: "薄霜簿 & <literal>".into(), subtitle: Some("三卷杂记".into()),
            rights: Some("原创样稿 & 许可说明".into()), ..Default::default() });
        book.push(Chapter::new("first", "卷一"));
        let mut options = WholeBookOptions { cover_page: true, half_title: true,
            notes: WholeBookNotes::BookEndnotes, rear_rights: true,
            edition_note: Some("样稿 v1.0 & <literal>".into()) };
        assert!(validate_options(&book, &options, false).is_err());
        validate_options(&book, &options, true).unwrap();
        let front = front(&book, "abf-cjk", "zh-CN", &options);
        assert_eq!(front.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(), ["text/cover.xhtml", "text/half-title.xhtml", "text/titlepage.xhtml"]);
        assert!(front[0].content.contains("alt=\"薄霜簿 &amp; &lt;literal&gt;\""));
        assert!(!front[1].content.contains("三卷杂记"));
        assert!(front[2].content.contains("三卷杂记"));
        let no_asset = rear(&book, "abf-cjk", "zh-CN", &options, &[]);
        let with_asset = rear(&book, "abf-cjk", "zh-CN", &options, &[crate::editorial_figures::ApprovedMetFigure::Waves70033.into()]);
        assert_eq!(no_asset.len(), 2);
        assert_eq!(with_asset.len(), 3);
        assert_eq!(with_asset[0].path, "text/rights.xhtml");
        assert!(with_asset[0].content.contains("epub:type=\"backmatter copyright-page\""));
        assert!(with_asset[0].content.contains("原创样稿 &amp; 许可说明"));
        assert!(with_asset[1..].iter().all(|doc| !doc.content.contains("copyright-page")));
        let mut omitted = book.clone();
        omitted.meta.rights = None;
        assert!(rear(&omitted, "abf-cjk", "zh-CN", &options, &[])
            .iter().all(|doc| doc.path != "text/rights.xhtml"));
        options.rear_rights = false;
        assert!(rear(&book, "abf-cjk", "zh-CN", &options, &[])
            .iter().all(|doc| doc.path != "text/rights.xhtml"));
        assert!(with_asset[1].content.contains("53.101.50"));
        assert!(!with_asset[0].content.contains("ISBN"));
        assert!(with_asset[2].content.contains("样稿 v1.0 &amp; &lt;literal&gt;"));
        options.edition_note = Some("   ".into());
        assert!(validate_options(&book, &options, true).is_err());
    }
}

