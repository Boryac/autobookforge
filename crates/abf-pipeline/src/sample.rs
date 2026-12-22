//! Fail-closed preview slicing; never converts an invalid sample request into a full export.

use abf_export::{PublisherLink, PublisherLinkKind};
use abf_ir::{Block, BlockKind, Book, Chapter};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_SAMPLE_BIO_BYTES: usize = 4096;

/// Explicit author biography for the sample tail, not book metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SampleAuthorBio(String);

impl TryFrom<String> for SampleAuthorBio {
    type Error = SampleError;
    fn try_from(input: String) -> Result<Self, Self::Error> {
        if input.len() > MAX_SAMPLE_BIO_BYTES || input.trim().is_empty()
            || input.chars().any(|c| (c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
                || matches!(c, '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
            || input.contains("[^") || input.contains("[@")
        {
            return Err(SampleError::InvalidAuthorBio);
        }
        let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
        let mut paragraphs = Vec::<String>::new();
        let mut current = String::new();
        for line in normalized.lines() {
            let line = line.trim();
            if line.is_empty() {
                if !current.is_empty() { paragraphs.push(std::mem::take(&mut current)); }
            } else {
                if !current.is_empty() { current.push(' '); }
                current.push_str(line);
            }
        }
        if !current.is_empty() { paragraphs.push(current); }
        if paragraphs.is_empty() || paragraphs.len() > 4 || paragraphs.iter().any(|p| p.chars().count() > 800) {
            return Err(SampleError::InvalidAuthorBio);
        }
        Ok(Self(paragraphs.join("\n\n")))
    }
}

impl From<SampleAuthorBio> for String {
    fn from(bio: SampleAuthorBio) -> Self { bio.0 }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleLimit {
    Chapters(usize),
    /// Percent of non-whitespace characters, including paired translations.
    /// Never splits a semantic block; may therefore include less than requested.
    Percent(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleOptions {
    pub limit: SampleLimit,
    /// Optional HTTPS purchase URL displayed in print and linked in EPUB, never fetched.
    pub purchase_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_bio: Option<SampleAuthorBio>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SampleError {
    #[error("sample chapter count must be at least 1 and smaller than the manuscript chapter count ({0})")]
    ChapterCount(usize),
    #[error("sample percentage must be 1–99")]
    PercentRange,
    #[error("no complete body block fits the sample budget")]
    EmptyPreview,
    #[error("sample cutoff would leave a retained numeric note without its definition; choose a larger percentage or complete chapters")]
    SplitsNumericNote,
    #[error("could not safely assess numeric notes at the sample cutoff; choose complete chapters")]
    SampleNoteCoverage,
    #[error("purchase URL must be an HTTPS address without credentials, whitespace or controls")]
    InvalidPurchaseUrl,
    #[error("sample author biography must be bounded plain UTF-8 text in one to four paragraphs")]
    InvalidAuthorBio,
    #[error("Studio trial exceeds the supported manuscript size")]
    StudioSizeLimit,
}

/// Retained original blocks, excluding generated trial banners and tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleSelectionSummary {
    pub chapters: usize,
    pub blocks: usize,
}

pub(crate) fn ensure_studio_bound(book: &Book) -> Result<(), SampleError> {
    const MAX_CHAPTERS: usize = 10_000;
    const MAX_BLOCKS: usize = 100_000;
    const MAX_TEXT_BYTES: usize = 128 * 1024 * 1024;
    if book.chapters.len() > MAX_CHAPTERS { return Err(SampleError::StudioSizeLimit); }
    let mut blocks = 0usize;
    let mut bytes = 0usize;
    for chapter in &book.chapters {
        blocks = blocks.saturating_add(chapter.blocks.len());
        if blocks > MAX_BLOCKS { return Err(SampleError::StudioSizeLimit); }
        bytes = bytes.saturating_add(chapter.title.len()).saturating_add(chapter.id.len());
        for block in &chapter.blocks {
            bytes = bytes.saturating_add(block.text.len()).saturating_add(block.translation.as_ref().map_or(0, String::len));
            if bytes > MAX_TEXT_BYTES { return Err(SampleError::StudioSizeLimit); }
        }
        if bytes > MAX_TEXT_BYTES { return Err(SampleError::StudioSizeLimit); }
    }
    Ok(())
}

fn character_count(s: &str) -> u128 {
    s.chars().filter(|c| !c.is_whitespace()).count() as u128
}

fn block_weight(b: &Block) -> u128 {
    character_count(&b.text) + b.translation.as_deref().map_or(0, character_count)
}

pub(crate) fn purchase_link(url: &str) -> Result<PublisherLink, SampleError> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(SampleError::InvalidPurchaseUrl);
    }
    PublisherLink::new(PublisherLinkKind::Purchase, "购买完整版", url)
        .map_err(|_| SampleError::InvalidPurchaseUrl)
}

/// Check only the partially retained chapter. Never bring excluded note text into the trial.
fn verify_partial_note_cut(original: &Chapter, retained: &Chapter) -> Result<(), SampleError> {
    if !retained.blocks.iter().any(|block| block.text.match_indices("[^")
        .any(|(start, _)| block.text.as_bytes().get(start + 2).is_some_and(u8::is_ascii_digit)))
    {
        return Ok(());
    }
    let settings = abf_layout::LayoutSettings::default();
    let prefix = abf_export::inspect_chapter_note_links(retained, &settings);
    if prefix.coverage_limited || prefix.ids_truncated {
        return Err(SampleError::SampleNoteCoverage);
    }
    if prefix.unresolved_reference_ids.is_empty() {
        return Ok(());
    }
    let source = abf_export::inspect_chapter_note_links(original, &settings);
    if prefix.unresolved_reference_ids.iter().any(|id| source.definition_ids.contains(id)) {
        return Err(SampleError::SplitsNumericNote);
    }
    if source.coverage_limited || source.ids_truncated {
        return Err(SampleError::SampleNoteCoverage);
    }
    Ok(())
}

pub(crate) fn slice(
    book: &Book,
    options: &SampleOptions,
    purchase: Option<&PublisherLink>,
) -> Result<(Book, SampleSelectionSummary), SampleError> {
    let mut result = Book::new(book.meta.clone());
    // A sample is not the published edition identified by the original ISBN.
    result.meta.isbn = None;
    let scope = match options.limit {
        SampleLimit::Chapters(n) => {
            if n == 0 || n >= book.chapters.len() {
                return Err(SampleError::ChapterCount(book.chapters.len()));
            }
            result
                .chapters
                .extend(book.chapters.iter().take(n).cloned());
            format!("前 {n} 章")
        }
        SampleLimit::Percent(p) => {
            if !(1..=99).contains(&p) {
                return Err(SampleError::PercentRange);
            }
            let total: u128 = book
                .chapters
                .iter()
                .flat_map(|ch| &ch.blocks)
                .map(block_weight)
                .sum();
            let mut remaining = total * u128::from(p) / 100;
            for ch in &book.chapters {
                let mut copy = Chapter::new(&ch.id, &ch.title);
                copy.span = ch.span;
                let mut cut = false;
                for block in &ch.blocks {
                    let count = block_weight(block);
                    if count > remaining {
                        cut = true;
                        break;
                    }
                    remaining -= count;
                    copy.blocks.push(block.clone());
                }
                if !copy.blocks.is_empty() {
                    if cut { verify_partial_note_cut(ch, &copy)?; }
                    result.push(copy);
                }
                if cut {
                    break;
                }
            }
            format!("前 {p}% 内的完整段落")
        }
    };
    if !result.chapters.iter().any(|ch| {
        ch.blocks.iter().any(|b| {
            !matches!(b.kind, BlockKind::Heading { .. } | BlockKind::Separator)
                && character_count(&b.text) > 0
        })
    }) {
        return Err(SampleError::EmptyPreview);
    }
    let selection = SampleSelectionSummary { chapters: result.chapters.len(),
        blocks: result.chapters.iter().map(|ch| ch.blocks.len()).sum() };
    // Visible even in readers that strip styling; this string does not replace the work's rights.
    for ch in &mut result.chapters {
        ch.blocks.insert(0, Block::paragraph("试读样章"));
    }
    let mut id = "sample-tail".to_string();
    while book.chapter(&id).is_some() {
        id.push('-');
    }
    let mut tail = Chapter::new(id, "试读结束");
    tail.push(Block::heading(2, "试读结束"));
    tail.push(Block::paragraph(format!(
        "以上为《{}》试读样章（{}）。",
        book.meta.title, scope
    )));
    if let Some(author) = book.meta.author.as_deref().filter(|s| !s.trim().is_empty()) {
        tail.push(Block::paragraph(format!("作者：{author}")));
    }
    if let Some(bio) = options.author_bio.as_ref() {
        tail.push(Block::heading(3, "作者简介"));
        for paragraph in bio.0.split("\n\n") {
            tail.push(Block::paragraph(paragraph));
        }
    }
    if let Some(rights) = book.meta.rights.as_deref().filter(|s| !s.trim().is_empty()) {
        tail.push(Block::paragraph(format!("版权：{rights}")));
    }
    if let Some(link) = purchase {
        tail.push(Block::paragraph(format!("购买正版：{}", link.href())));
    }
    result.push(tail);
    Ok((result, selection))
}

pub(crate) fn watermark_cover(svg: &mut String, width: u32, height: u32) {
    let Some(end) = svg.rfind("</svg>") else {
        return;
    };
    let (w, h) = (f64::from(width), f64::from(height));
    let y = h * 0.94;
    let band = h * 0.06;
    let text_y = y + band * 0.61;
    let font = (h * 0.026).min(w / 6.0);
    let x = w / 2.0;
    svg.insert_str(end, &format!(
        r#"<g aria-label="试读样章"><rect x="0" y="{y}" width="{w}" height="{band}" fill="black"/><text x="{x}" y="{text_y}" font-size="{font}" text-anchor="middle" fill="white">试读样章</text></g>"#
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_untrusted_purchase_address() {
        for invalid in [
            "http://book.example",
            "javascript:alert(1)",
            "https://ok.example@wrong.example",
            "https://ok.example\\@wrong.example",
            "https://book.example/path with spaces",
        ] {
            assert!(purchase_link(invalid).is_err(), "{invalid}");
        }
        assert!(purchase_link("https://book.example/buy?x=1&y=2").is_ok());
    }
}
