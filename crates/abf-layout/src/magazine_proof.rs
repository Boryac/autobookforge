//! Standalone print-size SVG proof of an explicitly placed magazine spread.
//! The supplied line fragments are not measured or shaped by AutoBookForge.

use crate::magazine::{plan_magazine_spread, GridSpec, MagazineError, SpreadArtwork, WrapShape};
use crate::print_proof::{PrintSpec, RectMm};
use std::{collections::BTreeSet, fmt::Write};
use thiserror::Error;

mod png;

pub struct ProofLine<'a> {
    pub page: u32,
    pub column: u8,
    /// Zero-based index in the planner's line-run list for this page and column.
    /// A split physical row can contain two line runs.
    pub run: usize,
    pub text: &'a str,
}

pub struct ArtworkPlaceholder<'a> {
    pub placement: SpreadArtwork,
    pub description: &'a str,
}

pub struct RasterArtwork<'a> {
    pub placement: SpreadArtwork,
    pub description: &'a str,
    /// Caller-authorized, in-memory static 8-bit RGB/RGBA PNG, max 4096px per axis.
    pub png_bytes: &'a [u8],
}

#[derive(Debug, Error, PartialEq)]
pub enum MagazineProofError {
    #[error(transparent)]
    Geometry(#[from] MagazineError),
    #[error("line fragment must be one non-empty line of at most 1024 Unicode scalars")]
    InvalidText,
    #[error("line fragment refers to an unavailable or already occupied line run")]
    InvalidLineRun,
    #[error(
        "provide a static non-interlaced 8-bit RGB or RGBA PNG within 4096 px per axis and 12 MiB"
    )]
    InvalidPng,
}

fn literal(s: &str) -> Result<String, MagazineProofError> {
    if s.trim().is_empty()
        || s.chars().count() > 1024
        || s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}')
        })
    {
        return Err(MagazineProofError::InvalidText);
    }
    Ok(s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;"))
}

fn rect(r: RectMm) -> String {
    format!(
        r#"x="{}" y="{}" width="{}" height="{}""#,
        r.x, r.y, r.width, r.height
    )
}

/// Render a deterministic, self-contained two-facing-page proof in physical millimeters.
/// Each fragment is author-assigned to a planned run. Viewer fonts may vary; overflow
/// is clipped instead of silently repositioned. Artwork is an offline vector stand-in,
/// not a raster import, final press imposition, or font/bleed certification.
pub fn render_magazine_proof_svg(
    print: &PrintSpec,
    spread_index: u32,
    grid: GridSpec,
    lines: &[ProofLine<'_>],
    artwork: Option<&ArtworkPlaceholder<'_>>,
) -> Result<String, MagazineProofError> {
    render_svg(
        print,
        spread_index,
        grid,
        lines,
        artwork.map(|a| (&a.placement, a.description, None)),
    )
}

/// Like the placeholder proof, but embeds one local PNG at a shared scale across both leaves.
/// A centered cover crop preserves the source aspect ratio. Nonessential PNG metadata is
/// stripped, including color profiles: this is not a color-managed press proof. Checks the
/// bounded PNG container, chunk integrity and mode; the viewer decodes compressed pixel data.
pub fn render_magazine_proof_svg_with_raster(
    print: &PrintSpec,
    spread_index: u32,
    grid: GridSpec,
    lines: &[ProofLine<'_>],
    artwork: &RasterArtwork<'_>,
) -> Result<String, MagazineProofError> {
    let png = png::sanitize_png(artwork.png_bytes).ok_or(MagazineProofError::InvalidPng)?;
    render_svg(
        print,
        spread_index,
        grid,
        lines,
        Some((&artwork.placement, artwork.description, Some(&png))),
    )
}

fn render_svg(
    print: &PrintSpec,
    spread_index: u32,
    grid: GridSpec,
    lines: &[ProofLine<'_>],
    artwork: Option<(&SpreadArtwork, &str, Option<&[u8]>)>,
) -> Result<String, MagazineProofError> {
    let plan = plan_magazine_spread(print, spread_index, grid, artwork.map(|a| a.0))?;
    let mut occupied = BTreeSet::new();
    let mut arranged = Vec::new();
    for line in lines {
        let bounds = plan
            .columns
            .iter()
            .find(|c| c.page_number == line.page && c.column == line.column)
            .and_then(|c| c.lines.get(line.run))
            .map(|run| run.bounds)
            .ok_or(MagazineProofError::InvalidLineRun)?;
        let key = (line.page, line.column, line.run);
        if !occupied.insert(key) {
            return Err(MagazineProofError::InvalidLineRun);
        }
        arranged.push((key, bounds, literal(line.text)?));
    }
    arranged.sort_unstable_by_key(|(key, _, _)| *key);
    let b = plan.spread.bleed;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="{} {} {} {}" role="img" aria-labelledby="proof-title"><title id="proof-title">Magazine spread proof</title><rect {} fill="white"/>"#,
        b.width,
        b.height,
        b.x,
        b.y,
        b.width,
        b.height,
        rect(b)
    );
    if let (Some((_, description, raster)), Some(bounds), Some(shape)) =
        (artwork, plan.artwork_bounds, plan.artwork_shape)
    {
        let desc = literal(description)?;
        let mx = bounds.x + bounds.width / 2.0;
        let my = bounds.y + bounds.height / 2.0;
        let rx = bounds.width / 2.0;
        let ry = bounds.height / 2.0;
        let mask = match shape {
            WrapShape::Rectangle => format!("<rect {}/>", rect(bounds)),
            WrapShape::Ellipse => format!(r#"<ellipse cx="{mx}" cy="{my}" rx="{rx}" ry="{ry}"/>"#),
        };
        write!(out, r#"<g aria-labelledby="art-desc"><desc id="art-desc">{desc}</desc><defs><clipPath id="art-shape">{mask}</clipPath>"#).unwrap();
        for clip in &plan.artwork_clips {
            write!(
                out,
                r#"<clipPath id="art-page-{}"><rect {}/></clipPath>"#,
                clip.page_number,
                rect(clip.clip)
            )
            .unwrap();
        }
        if let Some(raster) = raster {
            write!(out, r#"<image id="art-raster" {} preserveAspectRatio="xMidYMid slice" href="data:image/png;base64,{}"/>"#, rect(bounds), png::base64(raster)).unwrap();
        }
        out.push_str("</defs>");
        for clip in &plan.artwork_clips {
            if raster.is_some() {
                write!(out, r##"<g clip-path="url(#art-page-{})"><g clip-path="url(#art-shape)"><use href="#art-raster"/></g></g>"##, clip.page_number).unwrap();
                continue;
            }
            write!(out, r##"<g clip-path="url(#art-page-{})"><g clip-path="url(#art-shape)"><rect {} fill="#E1E8ED"/><path d="M {} {} L {} {} M {} {} L {} {}" stroke="#596875" stroke-width="0.45"/></g></g>"##,
                clip.page_number, rect(bounds),
                bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height,
                bounds.x + bounds.width, bounds.y, bounds.x, bounds.y + bounds.height
            ).unwrap();
        }
        out.push_str("</g>");
    }
    for ((page, column, run), r, text) in arranged {
        let id = format!("line-{page}-{column}-{run}");
        write!(out, r##"<clipPath id="{id}"><rect {}/></clipPath><text clip-path="url(#{id})" x="{}" y="{}" font-size="{}" font-family="serif" xml:space="preserve">{text}</text>"##,
            rect(r), r.x, r.y + r.height * 0.78, r.height * 0.74).unwrap();
    }
    for p in [plan.spread.left, plan.spread.right] {
        write!(out, r##"<rect {} fill="none" stroke="#596875" stroke-dasharray="1.5 1" stroke-width="0.2"/><text x="{}" y="{}" text-anchor="middle" font-size="2.4" font-family="sans-serif">{}</text>"##,
            rect(p.trim), p.trim.x + p.trim.width / 2.0, p.trim.y + p.trim.height - 1.0, p.number.unwrap()).unwrap();
    }
    write!(out, r##"<path d="M {} {} v {}" fill="none" stroke="#17212A" stroke-width="0.2" stroke-dasharray="1 1"/></svg>"##, plan.spread.fold_x_mm, b.y, b.height).unwrap();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (PrintSpec, GridSpec, ArtworkPlaceholder<'static>) {
        (
            PrintSpec {
                trim_width_mm: 100.0,
                trim_height_mm: 100.0,
                bleed_mm: 3.0,
                inner_margin_mm: 10.0,
                outer_margin_mm: 10.0,
                top_margin_mm: 10.0,
                bottom_margin_mm: 10.0,
                paper_caliper_mm: 0.1,
                page_count: 4,
            },
            GridSpec {
                columns_per_page: 2,
                column_gap_mm: 4.0,
                line_height_mm: 5.0,
                minimum_run_mm: 10.0,
            },
            ArtworkPlaceholder {
                placement: SpreadArtwork {
                    bounds: RectMm {
                        x: 53.0,
                        y: 23.0,
                        width: 100.0,
                        height: 40.0,
                    },
                    allow_outer_bleed: false,
                    fold_keepout_mm: 3.0,
                    wrap_shape: WrapShape::Ellipse,
                    wrap_padding_mm: 2.0,
                },
                description: "Asset <placeholder> & notes",
            },
        )
    }

    #[test]
    fn escaping_order_shared_geometry_and_offline_only() {
        let (p, g, art) = fixture();
        let svg = render_magazine_proof_svg(
            &p,
            1,
            g,
            &[
                ProofLine {
                    page: 3,
                    column: 0,
                    run: 0,
                    text: "Facing page begins here",
                },
                ProofLine {
                    page: 2,
                    column: 0,
                    run: 0,
                    text: "First & <script>not code</script>",
                },
            ],
            Some(&art),
        )
        .unwrap();
        assert!(svg.contains(r#"width="206mm" height="106mm""#));
        assert!(svg.contains("First &amp; &lt;script&gt;not code&lt;/script&gt;"));
        assert!(svg.contains("Asset &lt;placeholder&gt; &amp; notes"));
        assert!(svg.find("First &amp;").unwrap() < svg.find("Facing page").unwrap());
        assert!(!svg.contains("<script") && !svg.contains("href=") && !svg.contains("<image"));
        assert!(svg.contains(r#"<ellipse cx="103" cy="43" rx="50" ry="20"/>"#));
        assert!(svg.contains(r#"id="art-page-2"><rect x="53" y="23" width="47" height="40""#));
        assert!(svg.contains(r#"id="art-page-3"><rect x="106" y="23" width="47" height="40""#));
        assert!(svg.contains(r#"id="line-2-0-0"><rect x="13" y="13" width="38" height="5""#));
    }

    #[test]
    fn rejects_duplicate_missing_and_multiline_runs() {
        let (p, g, _) = fixture();
        let line = |page, run, text| ProofLine {
            page,
            column: 0,
            run,
            text,
        };
        for lines in [
            vec![line(1, 0, "missing page")],
            vec![line(3, 4097, "missing run")],
            vec![line(2, 0, "one"), line(2, 0, "duplicate")],
        ] {
            assert_eq!(
                render_magazine_proof_svg(&p, 1, g, &lines, None),
                Err(MagazineProofError::InvalidLineRun)
            );
        }
        assert_eq!(
            render_magazine_proof_svg(&p, 1, g, &[line(2, 0, "first\nsecond")], None),
            Err(MagazineProofError::InvalidText)
        );
    }

    #[test]
    fn verified_local_rgb_png_uses_one_shared_asset_and_no_markup() {
        let (p, g, art) = fixture();
        let png = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2,
            8, 2, 0, 0, 0, 240, 202, 234, 52, 0, 0, 0, 21, 73, 68, 65, 84, 120, 156, 99, 56, 33,
            34, 2, 68, 34, 26, 39, 128, 136, 1, 153, 3, 0, 100, 186, 7, 209, 86, 20, 130, 146, 0,
            0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let render = |png_bytes| {
            render_magazine_proof_svg_with_raster(
                &p,
                1,
                g,
                &[
                    ProofLine {
                        page: 2,
                        column: 0,
                        run: 0,
                        text: "Left proof",
                    },
                    ProofLine {
                        page: 3,
                        column: 0,
                        run: 0,
                        text: "Right proof",
                    },
                ],
                &RasterArtwork {
                    placement: art.placement,
                    description: "Local PNG <proof>",
                    png_bytes,
                },
            )
        };
        let svg = render(&png).unwrap();
        assert_eq!(svg.matches("data:image/png;base64,iVBORw0KGgo").count(), 1);
        assert_eq!(svg.matches(r##"<use href="#art-raster"/>"##).count(), 2);
        assert!(svg.contains("Local PNG &lt;proof&gt;"));
        assert!(!svg.contains("<proof>"));
        assert!(svg.contains(r#"preserveAspectRatio="xMidYMid slice""#));
        assert_eq!(
            render(&png[..png.len() - 1]),
            Err(MagazineProofError::InvalidPng)
        );
        assert_eq!(
            render(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            Err(MagazineProofError::InvalidPng)
        );
        let mut corrupt = png;
        corrupt[52] ^= 1;
        assert_eq!(render(&corrupt), Err(MagazineProofError::InvalidPng));
        let mut excess = png.to_vec();
        excess.extend_from_slice(b"file://private");
        assert_eq!(render(&excess), Err(MagazineProofError::InvalidPng));
    }
}
