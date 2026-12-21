//! Measurements and SVG proof guides for facing-page print preview.
//!
//! Coordinates use millimetres from the top-left of the spread's bleed box.
//! This module describes the guide layer; it does not paginate or render a PDF.

use serde::{Deserialize, Serialize};
use std::fmt::Write;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PrintSpec {
    pub trim_width_mm: f64,
    pub trim_height_mm: f64,
    pub bleed_mm: f64,
    pub inner_margin_mm: f64,
    pub outer_margin_mm: f64,
    pub top_margin_mm: f64,
    pub bottom_margin_mm: f64,
    /// Thickness of a physical sheet, in millimetres (not thickness per page).
    pub paper_caliper_mm: f64,
    pub page_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectMm {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProofPage {
    /// Absent for the facing blank at the beginning or end of the book.
    pub number: Option<u32>,
    pub trim: RectMm,
    /// Mirrored content box; the inner margin is always next to the fold.
    pub content: RectMm,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PrintSpread {
    pub bleed: RectMm,
    pub left: ProofPage,
    pub right: ProofPage,
    pub fold_x_mm: f64,
    /// Paper-block estimate only; does not include cover or binding allowance.
    pub estimated_spine_mm: f64,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Error)]
pub enum PrintProofError {
    #[error("a print proof needs a positive page count")]
    EmptyBook,
    #[error("measurements must be finite, with positive trim and paper caliper and nonnegative margins/bleed")]
    InvalidMeasurements,
    #[error("the margins leave no content area")]
    EmptyContentBox,
    #[error("the requested spread does not exist")]
    InvalidSpread,
}

impl PrintSpec {
    /// Number of spreads including the opening right-hand page and any closing blank.
    pub fn spread_count(&self) -> u32 {
        if self.page_count == 0 {
            0
        } else {
            self.page_count / 2 + 1
        }
    }

    /// Resolve a zero-based spread for left-to-right reading.
    /// Spread 0 places page 1 on the right. Even pages are always on the left.
    pub fn spread(&self, index: u32) -> Result<PrintSpread, PrintProofError> {
        if self.page_count == 0 {
            return Err(PrintProofError::EmptyBook);
        }
        if index >= self.spread_count() {
            return Err(PrintProofError::InvalidSpread);
        }
        let sizes = [
            self.trim_width_mm,
            self.trim_height_mm,
            self.bleed_mm,
            self.inner_margin_mm,
            self.outer_margin_mm,
            self.top_margin_mm,
            self.bottom_margin_mm,
            self.paper_caliper_mm,
        ];
        if sizes.iter().any(|v| !v.is_finite() || *v < 0.0)
            || self.trim_width_mm <= 0.0
            || self.trim_height_mm <= 0.0
            || self.paper_caliper_mm <= 0.0
        {
            return Err(PrintProofError::InvalidMeasurements);
        }

        let w = self.trim_width_mm;
        let h = self.trim_height_mm;
        let b = self.bleed_mm;
        let content_w = w - self.inner_margin_mm - self.outer_margin_mm;
        let content_h = h - self.top_margin_mm - self.bottom_margin_mm;
        if content_w <= 0.0 || content_h <= 0.0 {
            return Err(PrintProofError::EmptyContentBox);
        }

        let spread_w = w * 2.0 + b * 2.0;
        let spread_h = h + b * 2.0;
        let spine = f64::from(self.page_count.div_ceil(2)) * self.paper_caliper_mm;
        if ![spread_w, spread_h, spine].iter().all(|v| v.is_finite()) {
            return Err(PrintProofError::InvalidMeasurements);
        }

        let fold = b + w;
        let even = index * 2;
        let odd = even + 1;
        let page = |x, leading_margin, number| ProofPage {
            number,
            trim: RectMm {
                x,
                y: b,
                width: w,
                height: h,
            },
            content: RectMm {
                x: x + leading_margin,
                y: b + self.top_margin_mm,
                width: content_w,
                height: content_h,
            },
        };
        Ok(PrintSpread {
            bleed: RectMm {
                x: 0.0,
                y: 0.0,
                width: spread_w,
                height: spread_h,
            },
            left: page(b, self.outer_margin_mm, (even != 0).then_some(even)),
            right: page(
                fold,
                self.inner_margin_mm,
                (odd <= self.page_count).then_some(odd),
            ),
            fold_x_mm: fold,
            estimated_spine_mm: spine,
        })
    }
}

/// Deterministic, stand-alone SVG guide layer. It embeds no manuscript data or external resources.
pub fn render_print_guides(spec: &PrintSpec, index: u32) -> Result<String, PrintProofError> {
    let proof = spec.spread(index)?;
    let (w, h) = (proof.bleed.width, proof.bleed.height);
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-label="Facing page print guides">"##
    );
    fn rect(svg: &mut String, id: &str, r: RectMm, fill: &str, stroke: &str, dash: &str) {
        write!(svg, r##"<rect data-guide="{id}" x="{}" y="{}" width="{}" height="{}" fill="{fill}" stroke="{stroke}" stroke-width=".25" stroke-dasharray="{dash}"/>"##,
            r.x, r.y, r.width, r.height).expect("writing to String cannot fail");
    }
    rect(&mut svg, "bleed", proof.bleed, "#fde8eb", "#9f1239", "1 .7");
    for (side, page) in [("left", proof.left), ("right", proof.right)] {
        rect(&mut svg, side, page.trim, "#fff", "#334155", "none");
        if let Some(number) = page.number {
            rect(&mut svg, "content", page.content, "none", "#0369a1", "1 .7");
            let x = page.trim.x + page.trim.width / 2.0;
            let y = page.trim.y + page.trim.height - spec.bottom_margin_mm / 2.0;
            let font_size = (spec.bottom_margin_mm / 2.0).min(3.0);
            if font_size >= 0.5 {
                write!(svg, r##"<text data-page="{number}" x="{x}" y="{y}" font-size="{font_size}" text-anchor="middle" dominant-baseline="middle" fill="#334155">{number}</text>"##)
                    .expect("writing to String cannot fail");
            }
        }
    }
    let fold = proof.fold_x_mm;
    write!(svg, r##"<line data-guide="fold" x1="{fold}" x2="{fold}" y1="0" y2="{h}" stroke="#7c3aed" stroke-width=".35" stroke-dasharray="1 .7"/></svg>"##)
        .expect("writing to String cannot fail");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> PrintSpec {
        PrintSpec {
            trim_width_mm: 148.0,
            trim_height_mm: 210.0,
            bleed_mm: 3.0,
            inner_margin_mm: 18.0,
            outer_margin_mm: 12.0,
            top_margin_mm: 10.0,
            bottom_margin_mm: 16.0,
            paper_caliper_mm: 0.1,
            page_count: 4,
        }
    }

    #[test]
    fn starts_on_recto_and_ends_with_facing_blank_only_when_needed() {
        let mut s = spec();
        assert_eq!(s.spread_count(), 3);
        assert_eq!(
            (
                s.spread(0).unwrap().left.number,
                s.spread(0).unwrap().right.number
            ),
            (None, Some(1))
        );
        assert_eq!(
            (
                s.spread(2).unwrap().left.number,
                s.spread(2).unwrap().right.number
            ),
            (Some(4), None)
        );
        assert_eq!(s.spread(3), Err(PrintProofError::InvalidSpread));
        s.page_count = 3;
        assert_eq!(s.spread_count(), 2);
        assert_eq!(s.spread(1).unwrap().right.number, Some(3));
    }

    #[test]
    fn mirrors_inner_and_outer_margins_around_fold() {
        let spread = spec().spread(1).unwrap();
        assert_eq!(spread.bleed.width, 302.0);
        assert_eq!(spread.bleed.height, 216.0);
        assert_eq!(spread.fold_x_mm, 151.0);
        assert_eq!(
            spread.left.content,
            RectMm {
                x: 15.0,
                y: 13.0,
                width: 118.0,
                height: 184.0
            }
        );
        assert_eq!(
            spread.right.content,
            RectMm {
                x: 169.0,
                y: 13.0,
                width: 118.0,
                height: 184.0
            }
        );
        assert!((spread.estimated_spine_mm - 0.2).abs() < f64::EPSILON);
    }

    #[test]
    fn rejects_impossible_geometry() {
        let mut s = spec();
        s.inner_margin_mm = 140.0;
        assert_eq!(s.spread(0), Err(PrintProofError::EmptyContentBox));
        s = spec();
        s.bleed_mm = f64::NAN;
        assert_eq!(s.spread(0), Err(PrintProofError::InvalidMeasurements));
        s = spec();
        s.page_count = 0;
        assert_eq!(s.spread(0), Err(PrintProofError::EmptyBook));
    }

    #[test]
    fn emits_stable_preview_guides_without_external_assets() {
        let a = render_print_guides(&spec(), 0).unwrap();
        assert_eq!(a, render_print_guides(&spec(), 0).unwrap());
        assert!(a.contains(r#"viewBox="0 0 302 216""#));
        assert!(a.contains(r#"data-guide="fold""#));
        assert!(a.contains(r#"data-page="1""#));
        assert!(!a.contains(r#"data-page="0""#));
        assert!(!a.contains("href="));
    }
}
