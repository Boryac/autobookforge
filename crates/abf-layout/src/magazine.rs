//! Grid and wrap planning for two-page magazine/album spreads (PRD #06).
//!
//! Plans only physical geometry, not text shaping or final imposition. A PDF or
//! web proof renderer can walk the returned line runs and use the artwork clips
//! with one shared image transform. Reflowable formats should fall back to a
//! figure followed by ordinary paragraphs rather than hard positioning.

use crate::print_proof::{PrintProofError, PrintSpec, PrintSpread, RectMm};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WrapShape {
    Rectangle,
    Ellipse,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpreadArtwork {
    /// Coordinates in the continuous spread (same origin as PrintSpec::spread).
    pub bounds: RectMm,
    pub allow_outer_bleed: bool,
    /// Reserve this much on each side of the physical centre fold.
    pub fold_keepout_mm: f64,
    pub wrap_shape: WrapShape,
    /// Minimum gap between image edge and text line runs.
    pub wrap_padding_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridSpec {
    pub columns_per_page: u8,
    pub column_gap_mm: f64,
    pub line_height_mm: f64,
    /// Eliminate too-short fragments near the edges of the artwork.
    pub minimum_run_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridColumn {
    pub page_number: u32,
    pub column: u8,
    pub bounds: RectMm,
    /// In reading order. A row may contain two disjoint runs or be completely excluded.
    pub lines: Vec<LineRun>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LineRun {
    pub row: u32,
    pub bounds: RectMm,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ArtworkClip {
    pub page_number: u32,
    /// Clip in spread coordinates. Draw the same unscaled artwork rectangle
    /// for each clip, and translate spread origin only when rendering a single leaf.
    pub clip: RectMm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MagazineSpread {
    pub spread: PrintSpread,
    pub columns: Vec<GridColumn>,
    pub artwork_bounds: Option<RectMm>,
    /// Apply the shape once in the shared artwork bounds before clipping each page.
    pub artwork_shape: Option<WrapShape>,
    pub artwork_clips: Vec<ArtworkClip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum MagazineError {
    #[error(transparent)]
    Print(#[from] PrintProofError),
    #[error("a magazine spread requires two actual facing pages, not a blank leaf")]
    MissingFacingPage,
    #[error("column count, gaps, line height or minimum run is invalid")]
    InvalidGrid,
    #[error("more than 4096 lines per column; check geometry units")]
    ExcessRows,
    #[error("artwork must fit the allowed trim or outer bleed rectangle")]
    ArtworkOutsideBounds,
    #[error("artwork must extend onto both pages outside the fold keepout")]
    ArtworkDoesNotCrossFold,
}

fn right(r: RectMm) -> f64 {
    r.x + r.width
}
fn bottom(r: RectMm) -> f64 {
    r.y + r.height
}

fn rect_between(x: f64, y: f64, r: f64, b: f64) -> RectMm {
    RectMm {
        x,
        y,
        width: r - x,
        height: b - y,
    }
}

fn fits(inner: RectMm, outer: RectMm) -> bool {
    [
        inner.x,
        inner.y,
        inner.width,
        inner.height,
        right(inner),
        bottom(inner),
    ]
    .iter()
    .all(|x| x.is_finite())
        && inner.width > 0.0
        && inner.height > 0.0
        && inner.x >= outer.x
        && inner.y >= outer.y
        && right(inner) <= right(outer)
        && bottom(inner) <= bottom(outer)
}

fn place_artwork(
    spread: PrintSpread,
    numbers: [u32; 2],
    art: &SpreadArtwork,
) -> Result<Vec<ArtworkClip>, MagazineError> {
    let r = art.bounds;
    let trim = rect_between(
        spread.left.trim.x,
        spread.left.trim.y,
        right(spread.right.trim),
        bottom(spread.right.trim),
    );
    let allowed = if art.allow_outer_bleed {
        spread.bleed
    } else {
        trim
    };
    if !fits(r, allowed) || !art.wrap_padding_mm.is_finite() || art.wrap_padding_mm < 0.0 {
        return Err(MagazineError::ArtworkOutsideBounds);
    }
    let g = art.fold_keepout_mm;
    let f = spread.fold_x_mm;
    if !g.is_finite() || g < 0.0 || !(r.x < f - g && right(r) > f + g) {
        return Err(MagazineError::ArtworkDoesNotCrossFold);
    }
    Ok(vec![
        ArtworkClip {
            page_number: numbers[0],
            clip: rect_between(r.x, r.y, f - g, bottom(r)),
        },
        ArtworkClip {
            page_number: numbers[1],
            clip: rect_between(f + g, r.y, right(r), bottom(r)),
        },
    ])
}

/// Exclude the union of the widest shape slice over a complete line-height
/// band, including vertical and horizontal padding. Taking only the row centre
/// would allow ascenders and descenders to intrude into the image.
fn occupied_interval(art: &SpreadArtwork, y: f64, height: f64) -> Option<(f64, f64)> {
    let r = art.bounds;
    let p = art.wrap_padding_mm;
    let y0 = y - p;
    let y1 = y + height + p;
    if y1 <= r.y || y0 >= bottom(r) {
        return None;
    }
    if art.wrap_shape == WrapShape::Rectangle {
        return Some((r.x - p, right(r) + p));
    }
    let ry = r.height / 2.0;
    let cy = r.y + ry;
    let dy = (cy.clamp(y0, y1) - cy) / ry;
    let dx = (1.0 - dy * dy).clamp(0.0, 1.0).sqrt() * r.width / 2.0;
    let cx = r.x + r.width / 2.0;
    Some((cx - dx - p, cx + dx + p))
}

fn column_lines(
    column: RectMm,
    grid: GridSpec,
    art: Option<&SpreadArtwork>,
) -> Result<Vec<LineRun>, MagazineError> {
    let rows = (column.height / grid.line_height_mm).floor();
    if rows > 4096.0 {
        return Err(MagazineError::ExcessRows);
    }
    let mut lines = Vec::new();
    for row in 0..rows as u32 {
        let y = column.y + f64::from(row) * grid.line_height_mm;
        let mut push = |x, end| {
            if end - x >= grid.minimum_run_mm {
                let bounds = rect_between(x, y, end, y + grid.line_height_mm);
                lines.push(LineRun { row, bounds });
            }
        };
        match art.and_then(|a| occupied_interval(a, y, grid.line_height_mm)) {
            Some((lo, hi)) if lo < right(column) && hi > column.x => {
                push(column.x, lo.min(right(column)));
                push(hi.max(column.x), right(column));
            }
            _ => push(column.x, right(column)),
        }
    }
    Ok(lines)
}

pub fn plan_magazine_spread(
    print: &PrintSpec,
    spread_index: u32,
    grid: GridSpec,
    art: Option<&SpreadArtwork>,
) -> Result<MagazineSpread, MagazineError> {
    let spread = print.spread(spread_index)?;
    let (Some(left), Some(right_page)) = (spread.left.number, spread.right.number) else {
        return Err(MagazineError::MissingFacingPage);
    };
    if !(1..=8).contains(&grid.columns_per_page)
        || ![grid.column_gap_mm, grid.line_height_mm, grid.minimum_run_mm]
            .iter()
            .all(|x| x.is_finite())
        || grid.column_gap_mm < 0.0
        || grid.line_height_mm <= 0.0
        || grid.minimum_run_mm <= 0.0
    {
        return Err(MagazineError::InvalidGrid);
    }
    let artwork_clips = match art {
        None => Vec::new(),
        Some(art) => place_artwork(spread, [left, right_page], art)?,
    };
    let mut columns = Vec::new();
    for (number, area) in [
        (left, spread.left.content),
        (right_page, spread.right.content),
    ] {
        let n = f64::from(grid.columns_per_page);
        let w = (area.width - (n - 1.0) * grid.column_gap_mm) / n;
        if !w.is_finite() || w < grid.minimum_run_mm || area.height < grid.line_height_mm {
            return Err(MagazineError::InvalidGrid);
        }
        for column in 0..grid.columns_per_page {
            let bounds = RectMm {
                x: area.x + f64::from(column) * (w + grid.column_gap_mm),
                y: area.y,
                width: w,
                height: area.height,
            };
            let lines = column_lines(bounds, grid, art)?;
            columns.push(GridColumn {
                page_number: number,
                column,
                bounds,
                lines,
            });
        }
    }
    Ok(MagazineSpread {
        spread,
        columns,
        artwork_bounds: art.map(|a| a.bounds),
        artwork_shape: art.map(|a| a.wrap_shape),
        artwork_clips,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print() -> PrintSpec {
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
        }
    }

    fn grid() -> GridSpec {
        GridSpec {
            columns_per_page: 2,
            column_gap_mm: 4.0,
            line_height_mm: 5.0,
            minimum_run_mm: 10.0,
        }
    }

    fn artwork() -> SpreadArtwork {
        SpreadArtwork {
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
        }
    }

    #[test]
    fn columns_and_clips_preserve_gaps_in_shared_spread_coordinates() {
        let art = artwork();
        let result = plan_magazine_spread(&print(), 1, grid(), Some(&art)).unwrap();
        assert_eq!(
            result
                .columns
                .iter()
                .map(|c| c.bounds.x)
                .collect::<Vec<_>>(),
            [13.0, 55.0, 113.0, 155.0]
        );
        assert_eq!(result.columns[0].bounds.width, 38.0);
        assert_eq!(result.artwork_bounds, Some(art.bounds));
        assert_eq!(result.artwork_clips[0].page_number, 2);
        assert_eq!(right(result.artwork_clips[0].clip), 100.0);
        assert_eq!(result.artwork_clips[1].page_number, 3);
        assert_eq!(result.artwork_clips[1].clip.x, 106.0);
        assert_eq!(right(result.artwork_clips[1].clip), 153.0);
    }

    #[test]
    fn ellipse_returns_more_text_width_near_tips_than_rectangle() {
        let mut art = artwork();
        let ellipse = plan_magazine_spread(&print(), 1, grid(), Some(&art)).unwrap();
        art.wrap_shape = WrapShape::Rectangle;
        let rectangle = plan_magazine_spread(&print(), 1, grid(), Some(&art)).unwrap();
        let run = |spread: &MagazineSpread, col: usize, row: u32| -> f64 {
            spread.columns[col]
                .lines
                .iter()
                .filter(|l| l.row == row)
                .map(|l| l.bounds.width)
                .sum()
        };
        assert!(run(&ellipse, 1, 1) > run(&rectangle, 1, 1));
        assert_eq!(run(&ellipse, 1, 6), 0.0);
        assert!(ellipse.columns.iter().all(|c| c
            .lines
            .iter()
            .all(|l| l.bounds.width >= grid().minimum_run_mm)));
    }

    #[test]
    fn checks_outer_bleed_width_and_physical_facing_pages() {
        let mut art = artwork();
        art.bounds.y = 0.0;
        assert_eq!(
            plan_magazine_spread(&print(), 1, grid(), Some(&art)),
            Err(MagazineError::ArtworkOutsideBounds)
        );
        art.allow_outer_bleed = true;
        assert!(plan_magazine_spread(&print(), 1, grid(), Some(&art)).is_ok());
        art.bounds.width = 300.0;
        assert_eq!(
            plan_magazine_spread(&print(), 1, grid(), Some(&art)),
            Err(MagazineError::ArtworkOutsideBounds)
        );
        assert_eq!(
            plan_magazine_spread(&print(), 0, grid(), None),
            Err(MagazineError::MissingFacingPage)
        );
        assert_eq!(
            plan_magazine_spread(&print(), 2, grid(), None),
            Err(MagazineError::MissingFacingPage)
        );
    }

    #[test]
    fn rejects_unusable_fold_or_column_spacing() {
        let mut art = artwork();
        art.fold_keepout_mm = 50.0;
        assert_eq!(
            plan_magazine_spread(&print(), 1, grid(), Some(&art)),
            Err(MagazineError::ArtworkDoesNotCrossFold)
        );
        let mut wide_gap = grid();
        wide_gap.column_gap_mm = 78.0;
        assert_eq!(
            plan_magazine_spread(&print(), 1, wide_gap, None),
            Err(MagazineError::InvalidGrid)
        );
    }
}
