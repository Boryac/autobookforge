//! Closed deterministic cover directions; no file reads, provider calls, or supplied SVG.
use std::fmt::{self, Write};

use abf_ir::BookMeta;
use crate::xml_escape;

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 1800;
const MET_70033_BYTES: usize = 768_168;
const MET_70033_BLAKE3: &str = "931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverDirection {
    ClassicalSpare,
    NarrativeWindow,
}

/// A caller must explicitly choose cover art separately from manuscript illustrations.
pub enum NarrativeArtwork<'a> {
    OriginalAbstract,
    ApprovedMet70033(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverArtReceipt {
    OriginalInkGeometry,
    OriginalAbstract,
    Met70033,
}
impl CoverArtReceipt {
    pub fn credit(self) -> Option<&'static str> {
        match self {
            Self::Met70033 => Some("Stencil with Pattern of Waves · The Metropolitan Museum of Art, 53.101.50 · Gift of Clarence McKenzie Lewis, 1953 · CC0 1.0"),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct OfflineCover {
    pub svg: String,
    pub direction: CoverDirection,
    pub artwork: CoverArtReceipt,
    pub title_is_vertical: bool,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverError {
    InvalidMetadata,
    InvalidTitleLines,
    TextDoesNotFit,
    UnsupportedArtwork,
    ArtworkIdentityMismatch,
}
impl fmt::Display for CoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidMetadata => "Cover text must be XML-safe and the authored title cannot be blank.",
            Self::InvalidTitleLines => "Narrative cover lines must reuse the exact authored title, with 2–6 nonblank lines and intact glyph clusters.",
            Self::TextDoesNotFit => "Authored cover text cannot fit without clipping or truncation.",
            Self::UnsupportedArtwork => "This cover direction does not accept selected artwork.",
            Self::ArtworkIdentityMismatch => "Selected artwork is not the exact verified Met 70033 original.",
        })
    }
}
impl std::error::Error for CoverError {}

fn safe_text(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 768 && !text.chars().any(|c| {
        c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}'
            | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{2fa1f}')
}

fn mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}'
        | '\u{e0100}'..='\u{e01ef}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{200d}')
}

fn clusters(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut follows_joiner = false;
    for (i, c) in s.char_indices() {
        if i != 0 && !mark(c) && !follows_joiner {
            out.push(&s[start..i]);
            start = i;
        }
        follows_joiner = c == '\u{200d}';
    }
    if !s.is_empty() { out.push(&s[start..]); }
    out
}

fn units(cluster: &str) -> f32 {
    cluster.chars().filter(|&c| !mark(c)).map(|c| {
        match c {
            ' ' => 0.5, 'm' | 'M' | 'w' | 'W' => 1.0, 'A'..='Z' => 0.89,
            'a'..='z' => 0.75, '0'..='9' => 0.78, c if c.is_ascii() => 0.65, _ => 1.15,
        }
    }).sum()
}

/// Does not discard spaces, invent hyphens, or split our recognized combining
/// sequences. Exact words also remain in the accessible SVG title/description.
fn wrapped(text: &str, available_units: f32) -> Option<Vec<String>> {
    let clusters = clusters(text);
    if clusters.iter().any(|cluster| units(cluster) > available_units) { return None; }
    let mut out = Vec::new();
    let mut start = 0;
    while start < clusters.len() {
        let mut width = 0.0;
        let mut end = start;
        let mut space_end = None;
        while end < clusters.len() && width + units(clusters[end]) <= available_units {
            width += units(clusters[end]);
            end += 1;
            if clusters[end - 1].ends_with(' ') { space_end = Some(end); }
        }
        if end < clusters.len() {
            // Keep Latin phrases together if there is a reasonably full line;
            // allow actual glyph-boundary wrapping of unspaced Han or long words.
            if let Some(at) = space_end.filter(|at| at - start >= 3) { end = at; }
        }
        if end == start { return None; }
        out.push(clusters[start..end].concat());
        start = end;
    }
    Some(out)
}

fn line_gap(font: u32) -> u32 { (font as f32 * 1.24).ceil() as u32 }

fn fit(text: &str, width: f32, height: u32, max_lines: usize, max_font: u32, min_font: u32)
    -> Result<(u32, Vec<String>), CoverError> {
    for font in (min_font..=max_font).rev().step_by(2) {
        if let Some(lines) = wrapped(text, width / font as f32) {
            let height_needed = font + lines.len().saturating_sub(1) as u32 * line_gap(font);
            if lines.len() <= max_lines && height_needed <= height { return Ok((font, lines)); }
        }
    }
    Err(CoverError::TextDoesNotFit)
}


fn fit_narrative_title(title: &str) -> Result<(u32, Vec<String>), CoverError> {
    const WIDTH: f32 = 850.0;
    let (font, greedy) = fit(title, WIDTH, 440, 6, 132, 56)?;
    let glyphs = clusters(title);
    // Only unspaced Han titles are rebalanced. A space, punctuation or other
    // authored break cue preserves the existing formatting rather than making
    // unsupported guesses about meaningful word boundaries.
    if greedy.len() < 2
        || !glyphs.iter().all(|glyph| {
            let mut c = glyph.chars();
            c.next().is_some_and(han) && c.all(mark)
        })
    {
        return Ok((font, greedy));
    }
    let (short, longer) = (glyphs.len() / greedy.len(), glyphs.len() % greedy.len());
    if short < 2 {
        return Ok((font, greedy));
    }
    // Same font and row count as the successful fit; distribute complete
    // clusters evenly so the final line cannot be a single Han character.
    let mut start = 0;
    let mut rows = Vec::with_capacity(greedy.len());
    for row in 0..greedy.len() {
        let end = start + short + usize::from(row < longer);
        let line = &glyphs[start..end];
        if line.iter().map(|glyph| units(glyph)).sum::<f32>() * font as f32 > WIDTH {
            return Ok((font, greedy));
        }
        rows.push(line.concat());
        start = end;
    }
    Ok((font, rows))
}


fn fit_authored_narrative_lines(title: &str, requested: &[&str]) -> Result<(u32, Vec<String>), CoverError> {
    const WIDTH: f32 = 850.0;
    if !(2..=6).contains(&requested.len()) || requested.iter().any(|row| !safe_text(row)) {
        return Err(CoverError::InvalidTitleLines);
    }
    let mut permitted = clusters(title).into_iter().scan(0, |offset, cluster| {
        *offset += cluster.len();
        Some(*offset)
    });
    let mut offset = 0;
    for row in requested {
        if !title[offset..].starts_with(row) {
            return Err(CoverError::InvalidTitleLines);
        }
        offset += row.len();
        if !permitted.by_ref().any(|end| end == offset) {
            return Err(CoverError::InvalidTitleLines);
        }
    }
    if offset != title.len() {
        return Err(CoverError::InvalidTitleLines);
    }
    let row_units: Vec<f32> = requested.iter().map(|row| {
        clusters(row).into_iter().map(units).sum()
    }).collect();
    for font in (56..=132).rev().step_by(2) {
        let height = font + (requested.len() - 1) as u32 * line_gap(font);
        if height <= 440 && row_units.iter().all(|u| (*u * font as f32) <= WIDTH) {
            return Ok((font, requested.iter().map(|row| (*row).to_owned()).collect()));
        }
    }
    Err(CoverError::TextDoesNotFit)
}

const SERIF: &str = "'Noto Serif CJK SC','Source Han Serif SC','SimSun',serif";
const SANS: &str = "'Noto Sans CJK SC','Source Han Sans SC','Microsoft YaHei',sans-serif";

fn horizontal(out: &mut String, class: &str, rows: &[String], font: u32, x: u32, y: u32, color: &str, family: &str) {
    let gap = line_gap(font);
    for (i, row) in rows.iter().enumerate() {
        let baseline = y + i as u32 * gap;
        let width = clusters(row).iter().map(|part| units(part)).sum::<f32>() * font as f32;
        if width < 1.0 {
            writeln!(out, "<text class=\"{class}\" x=\"{x}\" y=\"{baseline}\" font-family=\"{family}\" font-size=\"{font}\" fill=\"{color}\" xml:space=\"preserve\">{}</text>", xml_escape(row)).unwrap();
        } else {
            writeln!(out, "<text class=\"{class}\" x=\"{x}\" y=\"{baseline}\" font-family=\"{family}\" font-size=\"{font}\" fill=\"{color}\" textLength=\"{width:.1}\" lengthAdjust=\"spacingAndGlyphs\" xml:space=\"preserve\">{}</text>", xml_escape(row)).unwrap();
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for word in bytes.chunks(3) {
        let a = word[0] as usize;
        let b = word.get(1).copied().unwrap_or(0) as usize;
        let c = word.get(2).copied().unwrap_or(0) as usize;
        s.push(ALPHABET[a >> 2] as char);
        s.push(ALPHABET[((a & 3) << 4) | (b >> 4)] as char);
        s.push(if word.len() > 1 { ALPHABET[((b & 15) << 2) | (c >> 6)] as char } else { '=' });
        s.push(if word.len() > 2 { ALPHABET[c & 63] as char } else { '=' });
    }
    s
}

fn checked_met(bytes: &[u8]) -> bool {
    bytes.len() == MET_70033_BYTES && bytes.starts_with(b"\xff\xd8\xff") && bytes.ends_with(b"\xff\xd9")
        && abf_ir::content_fingerprint(bytes) == MET_70033_BLAKE3
}

/// Screen SVG only: fixed 1200×1800 canvas, no physical print dimensions or bleed claims.
/// No title, author, institution, publisher or identifier is synthesized.
pub fn render_offline_cover(meta: &BookMeta, direction: CoverDirection, artwork: NarrativeArtwork<'_>)
    -> Result<OfflineCover, CoverError> {
    render_offline_cover_internal(meta, direction, artwork, None)
}

/// Render the same local NarrativeWindow cover with an explicit author line split.
/// The rows must join byte-for-byte to the original title and stay within the
/// existing box. No title text, cover artwork or accessible name is replaced.
pub fn render_offline_cover_with_title_lines(
    meta: &BookMeta, direction: CoverDirection, artwork: NarrativeArtwork<'_>, lines: &[&str],
) -> Result<OfflineCover, CoverError> {
    if direction != CoverDirection::NarrativeWindow {
        return Err(CoverError::InvalidTitleLines);
    }
    render_offline_cover_internal(meta, direction, artwork, Some(lines))
}

fn render_offline_cover_internal(
    meta: &BookMeta, direction: CoverDirection, artwork: NarrativeArtwork<'_>, lines: Option<&[&str]>,
) -> Result<OfflineCover, CoverError> {
    let title = &meta.title;
    let author = meta.author.as_deref().filter(|value| !value.trim().is_empty());
    if !safe_text(title) || author.is_some_and(|a| !safe_text(a)) { return Err(CoverError::InvalidMetadata); }

    let (artwork_receipt, photo) = match (direction, artwork) {
        (CoverDirection::ClassicalSpare, NarrativeArtwork::OriginalAbstract) => (CoverArtReceipt::OriginalInkGeometry, None),
        (CoverDirection::ClassicalSpare, NarrativeArtwork::ApprovedMet70033(_)) => return Err(CoverError::UnsupportedArtwork),
        (CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract) => (CoverArtReceipt::OriginalAbstract, None),
        (CoverDirection::NarrativeWindow, NarrativeArtwork::ApprovedMet70033(data)) => {
            if !checked_met(data) { return Err(CoverError::ArtworkIdentityMismatch); }
            (CoverArtReceipt::Met70033, Some(data))
        }
    };

    let n = title.chars().count();
    let vertical = direction == CoverDirection::ClassicalSpare && (1..=14).contains(&n) && title.chars().all(han);
    let horizontal_title = if vertical { None } else {
        Some(match direction {
            CoverDirection::ClassicalSpare => fit(title, 855.0, 550, 6, 138, 56)?,
            CoverDirection::NarrativeWindow => match lines {
                Some(authored) => fit_authored_narrative_lines(title, authored)?,
                None => fit_narrative_title(title)?,
            },
        })
    };
    let author_rows = author.map(|s| fit(s, 850.0, 120, 2, 52, 34)).transpose()?;
    let mut svg = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" preserveAspectRatio="xMidYMid meet" role="img" aria-labelledby="cover-title cover-description">
<title id="cover-title">{}</title>
<desc id="cover-description">"#, xml_escape(title));
    if let Some(author) = author { write!(svg, "{}. ", xml_escape(author)).unwrap(); }
    svg.push_str(match artwork_receipt {
        CoverArtReceipt::OriginalInkGeometry => "Original sparse ink geometry.",
        CoverArtReceipt::OriginalAbstract => "Original abstract narrative window, not a depiction of the story.",
        CoverArtReceipt::Met70033 => "Stencil with Pattern of Waves, an independent historical plate from The Metropolitan Museum of Art, 53.101.50; CC0 1.0.",
    });
    svg.push_str("</desc>\n");
    match direction {
        CoverDirection::ClassicalSpare => {
            svg.push_str(r##"<rect width="1200" height="1800" fill="#f5efe1"/>
<g class="cover-original-ink" aria-hidden="true" fill="none" stroke-linecap="round">
<path d="M171 1313 C230 1244 282 1200 417 1244 C378 1265 310 1330 244 1403" stroke="#565a52" stroke-width="21"/>
<path d="M166 1415 C250 1445 326 1434 396 1397" stroke="#858174" stroke-width="6"/>
<path d="M423 1280 Q454 1291 476 1324" stroke="#985753" stroke-width="10"/>
<path d="M815 241 h100" stroke="#a29a83" stroke-width="4"/>
</g>
"##);
            if vertical {
                // One vertical column per at most seven characters, ordered right-to-left.
                // The full uninterrupted title remains in the accessible SVG title above.
                let columns = n.div_ceil(7);
                let rows = n.div_ceil(columns);
                for (i, c) in title.chars().enumerate() {
                    let x = 875 - (i / rows) * 176;
                    let y = 431 + (i % rows) * 139;
                    writeln!(svg, "<text aria-hidden=\"true\" class=\"cover-live-title vertical\" x=\"{x}\" y=\"{y}\" text-anchor=\"middle\" font-family=\"{SERIF}\" font-size=\"125\" fill=\"#222924\">{c}</text>").unwrap();
                }
            } else if let Some((font, rows)) = &horizontal_title {
                horizontal(&mut svg, "cover-live-title", rows, *font, 155, 530 + *font, "#222924", SERIF);
            }
            if let Some((font, rows)) = &author_rows {
                horizontal(&mut svg, "cover-live-author", rows, *font, 157, 1555, "#3d4942", SANS);
            }
        }
        CoverDirection::NarrativeWindow => {
            svg.push_str(r##"<rect width="1200" height="1800" fill="#f3f0e9"/>
<rect class="cover-window" x="147" y="165" width="906" height="834" rx="8" fill="#272f38"/>
"##);
            if let Some(photo) = photo {
                writeln!(svg, "<image class=\"cover-selected-art\" x=\"192\" y=\"206\" width=\"816\" height=\"752\" preserveAspectRatio=\"xMidYMid meet\" aria-label=\"Historical wave-stencil plate from The Metropolitan Museum of Art\" xlink:href=\"data:image/jpeg;base64,{}\"/>", base64(photo)).unwrap();
            } else {
                svg.push_str(r##"<g class="cover-original-abstract" aria-hidden="true">
<circle cx="742" cy="427" r="142" fill="#ddd4b3"/>
<path d="M169 883 L317 342 L457 859 L569 607 L690 909 Z" fill="#657079"/>
<path d="M181 936 Q483 636 691 836 Q824 892 1025 687 V948 H181Z" fill="#a79882"/>
<path d="M197 941 Q394 724 681 822 Q825 855 998 759 V945Z" fill="#444844"/>
<path d="M663 914 L747 650 M729 921 L868 692" stroke="#ded4bd" stroke-width="7" fill="none"/>
</g>
"##);
            }
            svg.push_str(r##"<path d="M148 1060 h148" stroke="#665044" stroke-width="8"/>
"##);
            if let Some((font, rows)) = &horizontal_title {
                horizontal(&mut svg, "cover-live-title", rows, *font, 151, 1100 + *font, "#20262d", SERIF);
            }
            if let Some((font, rows)) = &author_rows {
                horizontal(&mut svg, "cover-live-author", rows, *font, 152, 1630, "#434c4c", SANS);
            }
        }
    }
    svg.push_str("</svg>\n");
    Ok(OfflineCover { svg, direction, artwork: artwork_receipt, title_is_vertical: vertical, width: WIDTH, height: HEIGHT })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_original_covers_are_deterministic_and_keep_the_same_live_book_title() {
        let meta = BookMeta { title: "薄霜簿".into(), author: Some("作者 & 甲".into()), ..Default::default() };
        let classic = render_offline_cover(&meta, CoverDirection::ClassicalSpare, NarrativeArtwork::OriginalAbstract).unwrap();
        let narrative = render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract).unwrap();
        assert!(classic.title_is_vertical && !narrative.title_is_vertical && classic.svg != narrative.svg);
        assert_eq!(classic.svg.matches("cover-live-title vertical").count(), 3);
        for output in [classic, narrative] {
            assert!(output.svg.contains("<title id=\"cover-title\">薄霜簿</title>"));
            assert!(output.svg.contains("作者 &amp; 甲"));
            assert!(!output.svg.contains("ISBN") && !output.svg.contains("<script") && !output.svg.contains("<image"));
            assert_eq!(output.svg, render_offline_cover(&meta, output.direction, NarrativeArtwork::OriginalAbstract).unwrap().svg);
        }
    }

    #[test]
    fn bounded_fallback_keeps_author_characters_and_refuses_to_clip() {
        let title = "North & <霜> Cafe\u{301} by the water 南";
        let meta = BookMeta { title: title.into(), ..Default::default() };
        let svg = render_offline_cover(&meta, CoverDirection::ClassicalSpare, NarrativeArtwork::OriginalAbstract).unwrap();
        assert!(!svg.title_is_vertical);
        assert!(svg.svg.contains(&xml_escape(title)));
        assert!(!svg.svg.contains("<霜>"));
        let long = "A wide subject involving layout windows and the letters between stations 十二月再相见";
        let (font, lines) = fit(long, 850.0, 440, 6, 132, 56).unwrap();
        assert!(font >= 56 && lines.len() <= 6 && lines.concat() == long);
        assert!(font + line_gap(font) * (lines.len() as u32 - 1) <= 440);
        for line in &lines {
            let width = clusters(line).iter().map(|c| units(c)).sum::<f32>() * font as f32;
            assert!(150.0 + width <= 1000.1);
        }
        let author = "Long English Author & 合作者";
        let meta = BookMeta { title: long.into(), author: Some(author.into()), ..Default::default() };
        let wide = render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract).unwrap();
        assert!(wide.svg.contains(&xml_escape(long)));
        assert!(wide.svg.contains(&xml_escape(author)));
        let too_long = BookMeta { title: "x".repeat(500), ..Default::default() };
        assert!(matches!(render_offline_cover(&too_long, CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract), Err(CoverError::TextDoesNotFit)));
        let illegal = BookMeta { title: "Not\u{0b}XML".into(), ..Default::default() };
        assert!(matches!(render_offline_cover(&illegal, CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract), Err(CoverError::InvalidMetadata)));
    }

    #[test]
    fn explicit_selected_art_requires_exact_pinned_bytes_and_reports_provenance() {
        let meta = BookMeta { title: "东站末班来信".into(), ..Default::default() };
        let original = include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg");
        let valid = render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::ApprovedMet70033(original)).unwrap();
        assert!(valid.svg.contains("data:image/jpeg;base64,") && valid.svg.contains("CC0 1.0"));
        assert_eq!(valid.artwork, CoverArtReceipt::Met70033);
        assert!(valid.artwork.credit().unwrap().contains("53.101.50"));
        assert!(matches!(render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::ApprovedMet70033(&original[..32])), Err(CoverError::ArtworkIdentityMismatch)));
        let mut modified = original.to_vec();
        modified[150_000] ^= 1;
        assert!(matches!(render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::ApprovedMet70033(&modified)), Err(CoverError::ArtworkIdentityMismatch)));
        assert!(matches!(render_offline_cover(&meta, CoverDirection::ClassicalSpare, NarrativeArtwork::ApprovedMet70033(original)), Err(CoverError::UnsupportedArtwork)));
    }

    #[test]
    fn narrative_han_title_does_not_leave_a_single_glyph_line() {
        let title = "东站末班来信";
        let meta = BookMeta { title: title.into(), ..Default::default() };
        let cover = render_offline_cover(&meta, CoverDirection::NarrativeWindow, NarrativeArtwork::OriginalAbstract).unwrap();
        let rows: Vec<_> = cover.svg.lines()
            .filter(|line| line.contains("class=\"cover-live-title\""))
            .map(|line| line.split_once('>').unwrap().1.split_once("</text>").unwrap().0)
            .collect();
        assert_eq!(rows, ["东站末", "班来信"]);
        assert_eq!(rows.concat(), title);
        assert!(cover.svg.contains("<title id=\"cover-title\">东站末班来信</title>"));
    }

    #[test]
    fn narrative_balancing_preserves_authored_spacing_and_complete_clusters() {
        let explicit = "东站 末班来信";
        assert_eq!(fit_narrative_title(explicit).unwrap(), fit(explicit, 850.0, 440, 6, 132, 56).unwrap());
        let cjk = "月上天心江水无声明日可知";
        let (_, lines) = fit_narrative_title(cjk).unwrap();
        let sizes: Vec<_> = lines.iter().map(|line| clusters(line).len()).collect();
        assert_eq!(lines.concat(), cjk);
        assert!(sizes.iter().copied().min().unwrap() >= 2);
        assert!(sizes.iter().copied().max().unwrap() - sizes.iter().copied().min().unwrap() <= 1);
        assert_eq!(fit_narrative_title("东站").unwrap().1, ["东站"]);
    }

    #[test]
    fn author_title_break_keeps_words_and_rejects_non_author_text() {
        let meta = BookMeta { title: "东站末班来信".into(), ..Default::default() };
        let dir = CoverDirection::NarrativeWindow;
        let art = || NarrativeArtwork::OriginalAbstract;
        let cover = render_offline_cover_with_title_lines(&meta, dir, art(), &["东站", "末班来信"]).unwrap();
        assert!(cover.svg.contains("<title id=\"cover-title\">东站末班来信</title>"));
        let rows = |svg: &str| svg.lines().filter(|s| s.contains("class=\"cover-live-title\""))
            .map(|s| s.split_once('>').unwrap().1.split_once("</text>").unwrap().0.to_string())
            .collect::<Vec<_>>();
        assert_eq!(rows(&cover.svg), ["东站", "末班来信"]);
        assert_eq!(rows(&render_offline_cover(&meta, dir, art()).unwrap().svg), ["东站末", "班来信"]);
        for bad in [&["东站", "末班信"][..], &[" ", "东站末班来信"][..], &["东站末班来信"][..]] {
            assert!(matches!(render_offline_cover_with_title_lines(&meta, dir, art(), bad), Err(CoverError::InvalidTitleLines)));
        }
        assert!(matches!(render_offline_cover_with_title_lines(&meta, CoverDirection::ClassicalSpare, art(), &["东站", "末班来信"]), Err(CoverError::InvalidTitleLines)));
        let merged = BookMeta { title: "Cafe\u{301}东站".into(), ..Default::default() };
        assert!(matches!(render_offline_cover_with_title_lines(&merged, dir, art(), &["Cafe", "\u{301}东站"]), Err(CoverError::InvalidTitleLines)));
        let first = "寒".repeat(33);
        let wide = BookMeta { title: format!("{first}潮声"), ..Default::default() };
        assert!(matches!(render_offline_cover_with_title_lines(&wide, dir, art(), &[&first, "潮声"]), Err(CoverError::TextDoesNotFit)));
    }

}

