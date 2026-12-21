//! Physical-size proof for one right fore-edge fold-in flap (PRD #06).
//! The unfolded coordinate frame includes the two facing leaves plus one flap.

use crate::print_proof::{PrintProofError, PrintSpec, PrintSpread, RectMm};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FoldoutSpec {
    pub flap_width_mm: f64,
    /// Minimum clearance from folded flap tip to the book's binding fold.
    /// The normal inner margin is also respected, even when this value is smaller.
    pub tuck_clearance_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RightFoldout {
    pub facing: PrintSpread,
    /// Entire unfolded panel area plus outer bleed; origin unchanged.
    pub expanded_bleed: RectMm,
    pub open_flap: RectMm,
    /// Footprint after reflecting the open flap inside the right leaf.
    pub folded_flap: RectMm,
    pub flap_hinge_x_mm: f64,
    pub actual_tuck_clearance_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum FoldoutError {
    #[error(transparent)]
    Print(#[from] PrintProofError),
    #[error("foldout requires two numbered facing leaves")]
    MissingFacingPage,
    #[error("flap must have positive finite width and finite non-negative clearance")]
    InvalidFlap,
    #[error("folded flap crosses the required spacing from the binding fold")]
    FlapCannotStow,
    #[error("flap label must be one nonblank line with at most 120 Unicode scalars")]
    InvalidLabel,
}

pub fn plan_right_foldout(
    print: &PrintSpec,
    spread_index: u32,
    flap: FoldoutSpec,
) -> Result<RightFoldout, FoldoutError> {
    let facing = print.spread(spread_index)?;
    if facing.left.number.is_none() || facing.right.number.is_none() {
        return Err(FoldoutError::MissingFacingPage);
    }
    if !flap.flap_width_mm.is_finite()
        || flap.flap_width_mm <= 0.0
        || !flap.tuck_clearance_mm.is_finite()
        || flap.tuck_clearance_mm < 0.0
    {
        return Err(FoldoutError::InvalidFlap);
    }
    let leaf = facing.right.trim;
    let required = flap.tuck_clearance_mm.max(print.inner_margin_mm);
    let actual = leaf.width - flap.flap_width_mm;
    if actual <= 0.0 || actual < required {
        return Err(FoldoutError::FlapCannotStow);
    }
    let hinge = leaf.x + leaf.width;
    let expanded_width = facing.bleed.width + flap.flap_width_mm;
    if !expanded_width.is_finite()
        || hinge + flap.flap_width_mm <= hinge
        || hinge - flap.flap_width_mm >= hinge
    {
        return Err(FoldoutError::InvalidFlap);
    }
    let mut expanded_bleed = facing.bleed;
    expanded_bleed.width = expanded_width;
    let open_flap = RectMm {
        x: hinge,
        y: leaf.y,
        width: flap.flap_width_mm,
        height: leaf.height,
    };
    let folded_flap = RectMm {
        x: hinge - flap.flap_width_mm,
        ..open_flap
    };
    Ok(RightFoldout {
        facing,
        expanded_bleed,
        open_flap,
        folded_flap,
        flap_hinge_x_mm: hinge,
        actual_tuck_clearance_mm: actual,
    })
}

fn geometry(r: RectMm) -> String {
    format!(
        r#"x="{}" y="{}" width="{}" height="{}""#,
        r.x, r.y, r.width, r.height
    )
}

/// The SVG is a front-side mock-up with calibration reference, not a cut die,
/// reverse-side imposition, paper compensation or production print certification.
pub fn render_right_foldout_svg(
    print: &PrintSpec,
    spread_index: u32,
    spec: FoldoutSpec,
    flap_label: &str,
) -> Result<String, FoldoutError> {
    if flap_label.trim().is_empty()
        || flap_label.chars().count() > 120
        || flap_label.chars().any(|c| {
            c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}')
        })
    {
        return Err(FoldoutError::InvalidLabel);
    }
    let label = flap_label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let p = plan_right_foldout(print, spread_index, spec)?;
    let b = p.expanded_bleed;
    let a = p.open_flap;
    let w = b.width;
    let h = b.height;
    let outer_trim = RectMm {
        x: p.facing.left.trim.x,
        y: a.y,
        width: w - 2.0 * print.bleed_mm,
        height: a.height,
    };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" role="img" aria-labelledby="proof-title"><title id="proof-title">Right fold-in flap proof</title><rect data-guide="expanded-bleed" {} fill="#FBE8EF"/><rect data-guide="trim" {} fill="white"/><rect data-guide="folded-footprint" {} fill="#F3F6FA" stroke="#67798C" stroke-width=".24" stroke-dasharray="1.4 1"/><rect data-guide="open-flap" {} fill="#E4F4F1"/><rect data-guide="trim-outline" {} fill="none" stroke="#334155" stroke-width=".25"/><defs><clipPath id="flap-label-clip"><rect {}/></clipPath></defs>"##,
        geometry(b),
        geometry(outer_trim),
        geometry(p.folded_flap),
        geometry(a),
        geometry(outer_trim),
        geometry(a)
    );
    for (id, x, color) in [
        ("binding-fold", p.facing.fold_x_mm, "#453182"),
        ("flap-hinge", p.flap_hinge_x_mm, "#0E654F"),
    ] {
        write!(svg, r#"<line data-guide="{id}" x1="{x}" y1="0" x2="{x}" y2="{h}" stroke="{color}" stroke-width=".35" stroke-dasharray="2 1"/>"#).unwrap();
    }
    for page in [p.facing.left, p.facing.right] {
        let n = page.number.unwrap();
        write!(svg, r##"<rect data-guide="content" {} fill="none" stroke="#517087" stroke-width=".24" stroke-dasharray="1.5 1"/><text x="{}" y="{}" text-anchor="middle" font-family="sans-serif" font-size="2.5">{n}</text>"##,
            geometry(page.content), page.trim.x + page.trim.width / 2.0, page.trim.y + page.trim.height * 0.94).unwrap();
    }
    write!(svg, r##"<text clip-path="url(#flap-label-clip)" x="{}" y="{}" font-family="sans-serif" font-size="{}" text-anchor="middle">{label}</text>"##,
        a.x + a.width / 2.0, a.y + a.height / 2.0, (a.width / 4.0).min(3.5)).unwrap();
    let ruler = 50.0_f64.min((p.facing.left.trim.width * 0.8).floor());
    if ruler >= 1.0 {
        let x = p.facing.left.trim.x + p.facing.left.trim.width * 0.1;
        let y = p.facing.left.trim.y + p.facing.left.trim.height * 0.84;
        let label_y = y - (p.facing.left.trim.height * 0.025).min(2.0);
        write!(svg, r##"<path data-guide="calibration" d="M {x} {y} h {ruler} m 0 -1 v 2 m -{ruler} 0 v -2" stroke="#334155" stroke-width=".24" fill="none"/><text x="{x}" y="{label_y}" font-family="sans-serif" font-size="2.4">{ruler} mm</text>"##).unwrap();
    }
    svg.push_str("</svg>");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print() -> PrintSpec {
        PrintSpec {
            trim_width_mm: 100.0,
            trim_height_mm: 100.0,
            bleed_mm: 3.0,
            inner_margin_mm: 12.0,
            outer_margin_mm: 10.0,
            top_margin_mm: 10.0,
            bottom_margin_mm: 10.0,
            paper_caliper_mm: 0.1,
            page_count: 4,
        }
    }
    fn flap() -> FoldoutSpec {
        FoldoutSpec {
            flap_width_mm: 55.0,
            tuck_clearance_mm: 20.0,
        }
    }

    #[test]
    fn extends_outer_bleed_reuses_facing_and_reflects_flap_inward() {
        let print = print();
        let p = plan_right_foldout(&print, 1, flap()).unwrap();
        assert_eq!(p.facing, print.spread(1).unwrap());
        assert_eq!(
            p.expanded_bleed,
            RectMm {
                x: 0.0,
                y: 0.0,
                width: 261.0,
                height: 106.0
            }
        );
        assert_eq!(p.flap_hinge_x_mm, 203.0);
        assert_eq!(
            p.open_flap,
            RectMm {
                x: 203.0,
                y: 3.0,
                width: 55.0,
                height: 100.0
            }
        );
        assert_eq!(
            p.folded_flap,
            RectMm {
                x: 148.0,
                ..p.open_flap
            }
        );
        assert_eq!(
            p.actual_tuck_clearance_mm,
            p.folded_flap.x - p.facing.fold_x_mm
        );
        assert_eq!(p.actual_tuck_clearance_mm, 45.0);
        assert_eq!(
            p.expanded_bleed.width - p.open_flap.x - p.open_flap.width,
            3.0
        );
    }

    #[test]
    fn rejects_binding_overlap_and_incomplete_or_invalid_spreads() {
        for index in [0, 2] {
            assert_eq!(
                plan_right_foldout(&print(), index, flap()),
                Err(FoldoutError::MissingFacingPage)
            );
        }
        let overlap = FoldoutSpec {
            flap_width_mm: 89.0,
            tuck_clearance_mm: 0.0,
        };
        assert_eq!(
            plan_right_foldout(&print(), 1, overlap),
            Err(FoldoutError::FlapCannotStow)
        );
        let exact = FoldoutSpec {
            flap_width_mm: 80.0,
            tuck_clearance_mm: 20.0,
        };
        assert_eq!(
            plan_right_foldout(&print(), 1, exact)
                .unwrap()
                .actual_tuck_clearance_mm,
            20.0
        );
        let beyond = FoldoutSpec {
            flap_width_mm: 81.0,
            ..exact
        };
        assert_eq!(
            plan_right_foldout(&print(), 1, beyond),
            Err(FoldoutError::FlapCannotStow)
        );
        for bad in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert_eq!(
                plan_right_foldout(
                    &print(),
                    1,
                    FoldoutSpec {
                        flap_width_mm: bad,
                        ..flap()
                    }
                ),
                Err(FoldoutError::InvalidFlap)
            );
        }
    }

    #[test]
    fn exposes_press_geometry_and_escapes_author_input_without_links() {
        let svg = render_right_foldout_svg(&print(), 1, flap(), "Flap & <proof>").unwrap();
        assert_eq!(
            svg,
            render_right_foldout_svg(&print(), 1, flap(), "Flap & <proof>").unwrap()
        );
        assert!(svg.contains(r#"width="261mm" height="106mm" viewBox="0 0 261 106""#));
        assert!(svg.contains(r#"data-guide="binding-fold" x1="103""#));
        assert!(svg.contains(r#"data-guide="flap-hinge" x1="203""#));
        assert!(svg.contains(r#"data-guide="calibration" d="M 13 87 h 50"#));
        assert!(svg.contains("Flap &amp; &lt;proof&gt;"));
        assert!(!svg.contains("href="));
        assert_eq!(
            render_right_foldout_svg(&print(), 1, flap(), "No\nNewline"),
            Err(FoldoutError::InvalidLabel)
        );
    }
}
