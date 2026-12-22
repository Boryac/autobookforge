//! Deterministic, millimetre-sized paper-cover wrap proof (back / spine / front).
//! No color-profile conversion, font embedding, barcode, or printer acceptance is implied.

use abf_visual::isbn_barcode::{render_isbn_barcode, IsbnBarcodeError};
use std::fmt::Write as _;
use thiserror::Error;

/// Dimensions in micrometres (1 mm = 1000 µm).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverWrapSpec {
    pub trim_width_um: u32,
    pub trim_height_um: u32,
    pub spine_width_um: u32,
    pub bleed_um: u32,
    pub safe_inset_um: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectUm {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl RectUm {
    fn inset(self, x: u32, y: u32) -> Self {
        Self { x: self.x + x, y: self.y + y, width: self.width - x * 2, height: self.height - y * 2 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverWrapGeometry {
    pub page: RectUm,
    pub trim: RectUm,
    pub back: RectUm,
    pub spine: RectUm,
    pub front: RectUm,
    pub back_safe: RectUm,
    pub spine_safe: RectUm,
    pub front_safe: RectUm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    fn hex(self) -> String { format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2) }
}

/// Optional local raster bytes; arbitrary SVG, remote URLs, and raw markup are not accepted.
#[derive(Debug, Clone, Copy)]
pub enum CoverRaster<'a> {
    Png(&'a [u8]),
    Jpeg(&'a [u8]),
}

#[derive(Debug, Clone, Copy)]
pub struct CoverPanel<'a> {
    pub background: Rgb,
    pub ink: Rgb,
    /// Text is placed within the safe area. Supply explicitly wrapped lines.
    pub lines: &'a [&'a str],
    pub image: Option<CoverRaster<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct CoverWrap<'a> {
    pub spec: CoverWrapSpec,
    pub back: CoverPanel<'a>,
    pub front: CoverPanel<'a>,
    pub spine_background: Rgb,
    pub spine_ink: Rgb,
    pub spine_title: &'a str,
    /// Include visible trim, fold and safe-area guides as a technical proof overlay.
    pub show_proof_guides: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CoverWrapError {
    #[error("invalid trim, spine, bleed, or safe-area dimensions")]
    InvalidGeometry,
    #[error("raster signature mismatches declared format, or raster is over 16 MiB")]
    InvalidRaster,
    #[error("use up to 20 visible lines per panel, at most 160 characters per line")]
    InvalidCopy,
    #[error("invalid ISBN for barcode: {0}")]
    InvalidIsbn(#[from] IsbnBarcodeError),
    #[error("ISBN panel or back cover copy does not fit within the back safe area")]
    BarcodeDoesNotFit,
}

impl CoverWrapSpec {
    pub fn geometry(self) -> Result<CoverWrapGeometry, CoverWrapError> {
        let Self { trim_width_um: w, trim_height_um: h, spine_width_um: s, bleed_um: b, safe_inset_um: n } = self;
        if !(20_000..=1_000_000).contains(&w) || !(20_000..=1_000_000).contains(&h)
            || !(1_000..=200_000).contains(&s) || b > 50_000
            || n == 0 || n >= w / 2 || n >= h / 2
        {
            return Err(CoverWrapError::InvalidGeometry);
        }
        let trim = RectUm { x: b, y: b, width: 2 * w + s, height: h };
        let page = RectUm { x: 0, y: 0, width: trim.width + 2 * b, height: h + 2 * b };
        let back = RectUm { x: b, y: b, width: w, height: h };
        let spine = RectUm { x: b + w, y: b, width: s, height: h };
        let front = RectUm { x: b + w + s, y: b, width: w, height: h };
        Ok(CoverWrapGeometry {
            page, trim, back, spine, front,
            back_safe: back.inset(n, n),
            spine_safe: spine.inset(n.min(s / 4), n),
            front_safe: front.inset(n, n),
        })
    }
}

fn xml_text(s: &str) -> String {
    crate::escape_html(&s.chars().map(|c| match c {
        '\u{0020}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}' => c,
        _ => '\u{fffd}',
    }).collect::<String>())
}

fn mm(um: u32) -> String { format!("{}.{:03}", um / 1000, um % 1000) }

fn attrs(r: RectUm) -> String {
    format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", r.x, r.y, r.width, r.height)
}

fn svg_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for block in bytes.chunks(3) {
        let p = block[0];
        let q = block.get(1).copied().unwrap_or(0);
        let r = block.get(2).copied().unwrap_or(0);
        encoded.push(ALPHABET[(p >> 2) as usize] as char);
        encoded.push(ALPHABET[((p & 3) << 4 | q >> 4) as usize] as char);
        encoded.push(if block.len() > 1 { ALPHABET[((q & 15) << 2 | r >> 6) as usize] as char } else { '=' });
        encoded.push(if block.len() > 2 { ALPHABET[(r & 63) as usize] as char } else { '=' });
    }
    encoded
}

fn valid_copy(s: &&str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= 160 && !s.chars().any(char::is_control)
}

fn identify(raster: CoverRaster<'_>) -> Result<(&'static str, &[u8]), CoverWrapError> {
    let (mime, data, valid) = match raster {
        CoverRaster::Png(data) => ("image/png", data, data.starts_with(b"\x89PNG\r\n\x1a\n") && data.get(12..16) == Some(b"IHDR")),
        CoverRaster::Jpeg(data) => ("image/jpeg", data, data.starts_with(b"\xff\xd8\xff") && data.ends_with(b"\xff\xd9")),
    };
    if valid && data.len() <= 16 * 1024 * 1024 { Ok((mime, data)) } else { Err(CoverWrapError::InvalidRaster) }
}

fn layer(out: &mut String, name: &str, panel: CoverPanel<'_>, bleed_area: RectUm, safe: RectUm) -> Result<(), CoverWrapError> {
    if panel.lines.len() > 20 || !panel.lines.iter().all(valid_copy) {
        return Err(CoverWrapError::InvalidCopy);
    }
    let draw = attrs(bleed_area);
    writeln!(out, "<g id=\"{name}-art\"><rect {draw} fill=\"{}\"/>", panel.background.hex()).unwrap();
    if let Some(image) = panel.image {
        let (mime, data) = identify(image)?;
        writeln!(out, "<svg {draw} overflow=\"hidden\"><image width=\"100%\" height=\"100%\" preserveAspectRatio=\"xMidYMid slice\" href=\"data:{mime};base64,{}\"/></svg>", svg_base64(data)).unwrap();
    }
    out.push_str("</g>\n");
    if !panel.lines.is_empty() {
        let line_height = (safe.height / (panel.lines.len() as u32 + 1)).clamp(250, 7500);
        let font = line_height * 4 / 5;
        writeln!(out, "<clipPath id=\"{name}-text-clip\"><rect {}/></clipPath><g clip-path=\"url(#{name}-text-clip)\" font-family=\"sans-serif\" fill=\"{}\" font-size=\"{font}\">", attrs(safe), panel.ink.hex()).unwrap();
        for (i, line) in panel.lines.iter().enumerate() {
            writeln!(out, "<text x=\"{}\" y=\"{}\">{}</text>", safe.x, safe.y + (i as u32 + 1) * line_height, xml_text(line)).unwrap();
        }
        out.push_str("</g>\n");
    }
    Ok(())
}

/// Render an SVG proof with physical dimensions. Exterior cover artwork is extended
/// to the bleed edge. Metadata keeps proof status even when guides are hidden.
pub fn render_cover_wrap(wrap: &CoverWrap<'_>) -> Result<String, CoverWrapError> {
    render_wrap_inner(wrap, None, None)
}

/// Add an optional vector ISBN-13 panel within the back cover's safe area.
/// The barcode is not scaled below the existing generator's nominal size.
pub fn render_cover_wrap_with_isbn(wrap: &CoverWrap<'_>, isbn: &str) -> Result<String, CoverWrapError> {
    if isbn.len() > 64 { return Err(IsbnBarcodeError::InvalidFormat.into()); }
    let svg = render_isbn_barcode(isbn)?;
    let digits = isbn.chars().filter(char::is_ascii_digit).collect::<String>();
    render_wrap_inner(wrap, Some((&digits, &svg)), None)
}

const BARCODE_WIDTH: u32 = 37_290;
const BARCODE_HEIGHT: u32 = 26_400;
const BARCODE_LABEL_HEIGHT: u32 = 4_500;
const BARCODE_INSET: u32 = 1_000;
const BARCODE_COPY_GAP: u32 = 2_000;

fn reserve_isbn_panel(back: RectUm, lines: usize) -> Result<(RectUm, RectUm), CoverWrapError> {
    let total_height = BARCODE_HEIGHT + BARCODE_LABEL_HEIGHT;
    if back.width < BARCODE_WIDTH + 2 * BARCODE_INSET
        || back.height < total_height + 2 * BARCODE_INSET
    {
        return Err(CoverWrapError::BarcodeDoesNotFit);
    }
    let panel = RectUm {
        x: back.x + back.width - BARCODE_WIDTH - BARCODE_INSET,
        y: back.y + back.height - total_height - BARCODE_INSET,
        width: BARCODE_WIDTH,
        height: total_height,
    };
    let mut copy = back;
    if lines > 0 {
        if lines > 20 {
            return Err(CoverWrapError::InvalidCopy);
        }
        let available = panel.y - back.y;
        let required = (lines as u32 + 1) * 3_000 + BARCODE_COPY_GAP;
        if available < required {
            return Err(CoverWrapError::BarcodeDoesNotFit);
        }
        copy.height = available - BARCODE_COPY_GAP;
    }
    Ok((panel, copy))
}

fn draw_isbn_panel(out: &mut String, panel: RectUm, digits: &str, trusted_svg: &str) {
    // This SVG comes exclusively from abf_visual's ISBN renderer, not caller input.
    let (_, contents) = trusted_svg.split_once('>').expect("ISBN renderer returns an SVG root");
    let contents = contents.strip_suffix("</svg>").expect("ISBN renderer closes the SVG root");
    let label_x = panel.x + panel.width / 2;
    let label_y = panel.y + 3_300;
    let bars_y = panel.y + BARCODE_LABEL_HEIGHT;
    writeln!(out, "<g id=\"isbn-panel\" role=\"img\" aria-label=\"ISBN {digits}\"><rect {} fill=\"white\"/><text id=\"isbn-label\" x=\"{label_x}\" y=\"{label_y}\" font-family=\"sans-serif\" font-size=\"2800\" fill=\"black\" text-anchor=\"middle\">ISBN {digits}</text>", attrs(panel)).unwrap();
    writeln!(out, "<svg id=\"isbn-barcode\" x=\"{}\" y=\"{bars_y}\" width=\"{BARCODE_WIDTH}\" height=\"{BARCODE_HEIGHT}\" viewBox=\"0 0 113 80\" shape-rendering=\"crispEdges\">{contents}</svg></g>", panel.x).unwrap();
}

fn review_front_inset(out: &mut String, safe: RectUm, jpeg: &[u8]) {
    let width = (safe.width * 7 / 10).min(80_000);
    let height = (safe.height / 2).min(100_000);
    let x = safe.x + (safe.width - width) / 2;
    let y = safe.y + safe.height / 3;
    let cx = safe.x + safe.width / 2;
    let chip = RectUm { x, y: y + height + 2_000, width, height: 9_000 };
    let credit1 = chip.y + 3_300;
    let credit2 = chip.y + 6_900;
    writeln!(out, "<g id=\"approved-front-inset\" role=\"img\" aria-label=\"Stencil with Pattern of Waves, The Metropolitan Museum of Art, 53.101.50, CC0 1.0\"><image id=\"cover-review-met70033\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" preserveAspectRatio=\"xMidYMid meet\" href=\"data:image/jpeg;base64,{}\"/></g>", svg_base64(jpeg)).unwrap();
    writeln!(out, "<g id=\"front-review-credit\"><rect {} fill=\"#fffef8\"/><text x=\"{cx}\" y=\"{credit1}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"2600\" fill=\"#252c2e\">The Metropolitan Museum of Art · 53.101.50 · CC0</text><text x=\"{cx}\" y=\"{credit2}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"2300\" fill=\"#252c2e\">Digital review only · no artwork bleed</text></g>", attrs(chip)).unwrap();
}

fn render_wrap_inner(wrap: &CoverWrap<'_>, isbn: Option<(&str, &str)>, front_inset: Option<&[u8]>) -> Result<String, CoverWrapError> {
    let g = wrap.spec.geometry()?;
    let (isbn_panel, back_copy) = if isbn.is_some() {
        let (panel, copy) = reserve_isbn_panel(g.back_safe, wrap.back.lines.len())?;
        (Some(panel), copy)
    } else { (None, g.back_safe) };
    let w = g.page.width;
    let h = g.page.height;
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {w} {h}" role="img" aria-label="Print cover wrap proof"><title>印刷展开封面校样</title><desc>RGB SVG proof; confirm printer trim, bleed, spine, fonts and color requirements before production.</desc>"#, mm(w), mm(h));
    let back_bleed = RectUm { x: 0, y: 0, width: g.spine.x, height: h };
    let front_bleed = RectUm { x: g.front.x, y: 0, width: w - g.front.x, height: h };
    let spine_bleed = RectUm { x: g.spine.x, y: 0, width: g.spine.width, height: h };
    layer(&mut out, "back", wrap.back, back_bleed, back_copy)?;
    if let (Some(panel), Some((digits, svg))) = (isbn_panel, isbn) {
        draw_isbn_panel(&mut out, panel, digits, svg);
    }
    writeln!(out, "<rect id=\"spine-art\" {} fill=\"{}\"/>", attrs(spine_bleed), wrap.spine_background.hex()).unwrap();
    layer(&mut out, "front", wrap.front, front_bleed, g.front_safe)?;
    if let Some(image) = front_inset {
        review_front_inset(&mut out, g.front_safe, image);
    }
    if !wrap.spine_title.is_empty() {
        if !valid_copy(&wrap.spine_title) { return Err(CoverWrapError::InvalidCopy); }
        let safe = g.spine_safe;
        let (x, y) = (safe.x + safe.width / 2, safe.y + safe.height / 2);
        let font = (safe.width * 3 / 5).min(5500);
        writeln!(out, "<clipPath id=\"spine-text-clip\"><rect {}/></clipPath><g clip-path=\"url(#spine-text-clip)\"><text id=\"spine-title\" x=\"{x}\" y=\"{y}\" text-anchor=\"middle\" dominant-baseline=\"middle\" transform=\"rotate(90 {x} {y})\" font-family=\"sans-serif\" font-size=\"{font}\" fill=\"{}\">{}</text></g>", attrs(safe), wrap.spine_ink.hex(), xml_text(wrap.spine_title)).unwrap();
    }
    if wrap.show_proof_guides {
        out.push_str("<g id=\"proof-guides\" fill=\"none\" stroke-width=\"200\" stroke-dasharray=\"1500 850\">\n");
        writeln!(out, "<rect id=\"trim-guide\" {} stroke=\"#b90052\"/>", attrs(g.trim)).unwrap();
        for x in [g.spine.x, g.front.x] {
            writeln!(out, "<path class=\"fold-guide\" d=\"M {x} 0 V {h}\" stroke=\"#8a3500\"/>").unwrap();
        }
        for (id, r) in [("back", g.back_safe), ("spine", g.spine_safe), ("front", g.front_safe)] {
            writeln!(out, "<rect id=\"{id}-safe-guide\" {} stroke=\"#005bc8\"/>", attrs(r)).unwrap();
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    Ok(out)
}

/// Native validated solid-panel cover; there is no arbitrary SVG import.
pub struct PairedReviewCover(String, bool);

impl PairedReviewCover {
    pub fn as_bytes(&self) -> &[u8] { self.0.as_bytes() }
}

pub fn prepare_paired_review_cover(wrap: &CoverWrap<'_>) -> Result<PairedReviewCover, CoverWrapError> {
    if wrap.front.image.is_some() || wrap.back.image.is_some() {
        return Err(CoverWrapError::InvalidGeometry);
    }
    render_cover_wrap(wrap).map(|svg| PairedReviewCover(svg, false))
}

pub const PAIRED_MET70033_BYTES: u64 = 768_168;

/// Front-only, no-crop archival vignette for this digital review artifact.
/// Existing arbitrary full-panel artist layers are never used in this mode.
pub fn prepare_paired_review_met70033(wrap: &CoverWrap<'_>, jpeg: &[u8]) -> Result<PairedReviewCover, crate::ExportError> {
    let safe = wrap.spec.geometry().map_err(|e| crate::ExportError::Layout(e.to_string()))?.front_safe;
    let short_title = (1..=3).contains(&wrap.front.lines.len()) && wrap.front.lines.iter().all(
        |line| !line.trim().is_empty() && line.chars().count().saturating_mul(7_000) <= safe.width as usize
    );
    if wrap.front.image.is_some() || wrap.back.image.is_some() || safe.width < 90_000
        || safe.height < 120_000 || !short_title
    {
        return Err(crate::ExportError::Layout("Met front review inset requires solid panels, 90×120 mm front safety and one to three short authored lines".into()));
    }
    if jpeg.len() as u64 != PAIRED_MET70033_BYTES
        || crate::editorial_figures::met_figure_asset_key(jpeg).ok() != Some("met-70033")
    {
        return Err(crate::ExportError::Layout("Met front review inset requires the exact approved Met 70033 original JPEG".into()));
    }
    let svg = render_wrap_inner(wrap, None, Some(jpeg))
        .map_err(|e| crate::ExportError::Layout(e.to_string()))?;
    Ok(PairedReviewCover(svg, true))
}

const PAIRED_REVIEW_INDEX_SOLID: &str = r#"<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; base-uri 'none'; form-action 'none'">
<title>Paired editorial print proofs</title>
<main><h1>Paired editorial print proofs</h1>
<p>Open the matching cover wrap and facing-page proof below. These are digital proofs only, not press or binding approval.</p>
<nav aria-label="Proof files"><ul>
<li><a href="cover-wrap.svg">Open the solid-panel cover wrap (SVG)</a></li>
<li><a href="facing.pdf">Open the facing-page proof (PDF)</a></li>
<li><a href="proof.json">Open geometry and file fingerprints (JSON)</a></li>
</ul></nav></main></html>"#;

const PAIRED_REVIEW_INDEX_INSET: &str = r#"<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'">
<title>Paired editorial print proofs</title>
<main><h1>Paired editorial print proofs</h1>
<p>Digital review only. The cover includes a credited archival picture inside the front safe area, not artwork bleed.</p>
<nav aria-label="Proof files"><ul>
<li><a href="cover-wrap.svg">Open the cover with an archival inset (SVG)</a></li>
<li><a href="facing.pdf">Open the facing-page proof (PDF)</a></li>
<li><a href="proof.json">Open geometry, artwork credit and file fingerprints (JSON)</a></li>
</ul></nav></main></html>"#;

/// Package already-rendered facing proof bytes and a locally prepared cover.
/// Fixed member paths; no assets, paths, scripts, URLs or HTML supplied by a caller.
pub fn build_paired_review_zip(
    cover: &PairedReviewCover, pdf: &[u8], proof: &[u8],
) -> Result<Vec<u8>, crate::ExportError> {
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};
    const PDF_CAP: usize = 16 * 1024 * 1024;
    let cover_cap = if cover.1 { 1536 * 1024 } else { 256 * 1024 };
    if !pdf.starts_with(b"%PDF-") || pdf.len() > PDF_CAP || cover.0.len() > cover_cap {
        return Err(crate::ExportError::Layout("Paired review requires bounded native PDF/SVG proofs".into()));
    }
    if proof.len() > 16 * 1024 {
        return Err(crate::ExportError::Layout("Paired review receipt exceeds size limit".into()));
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("open-review.html", if cover.1 { PAIRED_REVIEW_INDEX_INSET.as_bytes() } else { PAIRED_REVIEW_INDEX_SOLID.as_bytes() }),
        ("cover-wrap.svg", cover.0.as_bytes()),
        ("facing.pdf", pdf),
        ("proof.json", proof),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CoverWrap<'static> {
        let panel = CoverPanel { background: Rgb(10, 20, 30), ink: Rgb(255, 255, 255), lines: &["书名 <封面>"], image: None };
        CoverWrap {
            spec: CoverWrapSpec { trim_width_um: 148_000, trim_height_um: 210_000, spine_width_um: 12_500, bleed_um: 3_000, safe_inset_um: 6_000 },
            back: panel, front: panel, spine_background: Rgb(3, 3, 3), spine_ink: Rgb(255, 255, 255),
            spine_title: "书 & 脊", show_proof_guides: true,
        }
    }

    #[test]
    fn physical_wrap_dimensions_safe_areas_and_proof_layers() {
        let mut proof = fixture();
        let g = proof.spec.geometry().unwrap();
        assert_eq!((g.page.width, g.page.height), (314_500, 216_000));
        assert_eq!((g.back.x, g.spine.x, g.front.x), (3000, 151000, 163500));
        assert_eq!((g.front_safe.width, g.front_safe.height), (136000, 198000));
        let svg = render_cover_wrap(&proof).unwrap();
        assert!(svg.contains("width=\"314.500mm\" height=\"216.000mm\""));
        assert!(svg.contains("书名 &lt;封面&gt;") && svg.contains("书 &amp; 脊"));
        assert!(svg.contains("d=\"M 163500 0 V 216000\"") && svg.contains("id=\"front-safe-guide\""));
        proof.show_proof_guides = false;
        let art = render_cover_wrap(&proof).unwrap();
        assert!(!art.contains("proof-guides") && art.contains("front-art"));
    }

    #[test]
    fn isbn_proof_preserves_quiet_zones_and_reserves_a_safe_back_panel() {
        let proof = fixture();
        let geometry = proof.spec.geometry().unwrap();
        let (panel, copy) = reserve_isbn_panel(geometry.back_safe, proof.back.lines.len()).unwrap();
        assert!(panel.x >= geometry.back_safe.x && panel.y >= geometry.back_safe.y);
        assert!(panel.x + panel.width < geometry.back_safe.x + geometry.back_safe.width);
        assert!(panel.y + panel.height < geometry.back_safe.y + geometry.back_safe.height);
        assert!(copy.y + copy.height + BARCODE_COPY_GAP <= panel.y);
        let svg = render_cover_wrap_with_isbn(&proof, "978-0-306-40615-7").unwrap();
        assert!(svg.contains(r#"id="isbn-panel" role="img" aria-label="ISBN 9780306406157""#));
        assert!(svg.contains(r#"width="37290" height="26400" viewBox="0 0 113 80""#));
        assert!(svg.contains(r#"<rect width="113" height="80" fill="white"/>"#));
        assert!(svg.contains(r#"<rect x="11" y="0" width="1" height="74"/>"#));
        assert!(svg.contains(r#"<rect x="105" y="0" width="1" height="74"/>"#));
        assert!(svg.contains(r#"<rect x="57" y="0" width="1" height="74"/>"#));
        assert!(!render_cover_wrap(&proof).unwrap().contains("isbn-panel"));
    }

    #[test]
    fn isbn_proof_rejects_invalid_text_or_insufficient_safe_area_and_copy_room() {
        let mut proof = fixture();
        assert!(matches!(render_cover_wrap_with_isbn(&proof, "9780306406158"), Err(CoverWrapError::InvalidIsbn(_))));
        assert!(matches!(render_cover_wrap_with_isbn(&proof, "978030640615<script>"), Err(CoverWrapError::InvalidIsbn(_))));
        proof.spec.trim_width_um = 45_000;
        assert_eq!(render_cover_wrap_with_isbn(&proof, "9780306406157"), Err(CoverWrapError::BarcodeDoesNotFit));
        proof = fixture();
        proof.spec.trim_height_um = 46_000;
        assert_eq!(render_cover_wrap_with_isbn(&proof, "9780306406157"), Err(CoverWrapError::BarcodeDoesNotFit));
    }

    #[test]
    fn rejects_out_of_range_geometry_and_nonraster_bytes() {
        let mut proof = fixture();
        proof.spec.safe_inset_um = u32::MAX;
        assert_eq!(render_cover_wrap(&proof), Err(CoverWrapError::InvalidGeometry));
        proof = fixture();
        proof.front.image = Some(CoverRaster::Jpeg(b"<svg onload=alert(1)>"));
        assert_eq!(render_cover_wrap(&proof), Err(CoverWrapError::InvalidRaster));
        assert_eq!(svg_base64(b"hello"), "aGVsbG8=");
    }
}
