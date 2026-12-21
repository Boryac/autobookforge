//! Explicit line runs and optional cross-spread artwork for print-size SVG proof.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use abf_layout::magazine::{GridSpec, SpreadArtwork};
use abf_layout::magazine_proof::{
    render_magazine_proof_svg, render_magazine_proof_svg_with_raster, ArtworkPlaceholder,
    ProofLine, RasterArtwork,
};
use abf_layout::print_proof::PrintSpec;
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 本地版面清单（schema_version 1、物理单位 mm）。
    manifest: PathBuf,
    /// 新的 SVG 校样文件。
    #[arg(long)]
    out: PathBuf,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let input = io::input(&args.manifest)?;
    let out = io::out(&args.out, "svg")?;
    let value: Value = serde_json::from_slice(&io::bounded(&input, 512 * 1024)?)?;
    io::object(
        &value,
        &[
            "schema_version",
            "print",
            "spread_index",
            "grid",
            "lines",
            "artwork",
        ],
    )?;
    if value["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version 1".into());
    }
    io::object(
        &value["print"],
        &[
            "trim_width_mm",
            "trim_height_mm",
            "bleed_mm",
            "inner_margin_mm",
            "outer_margin_mm",
            "top_margin_mm",
            "bottom_margin_mm",
            "paper_caliper_mm",
            "page_count",
        ],
    )?;
    io::object(
        &value["grid"],
        &[
            "columns_per_page",
            "column_gap_mm",
            "line_height_mm",
            "minimum_run_mm",
        ],
    )?;
    let print: PrintSpec = serde_json::from_value(value["print"].clone())?;
    let grid: GridSpec = serde_json::from_value(value["grid"].clone())?;
    let spread_index = unsigned(&value, "spread_index")?.try_into()?;
    let rows = value["lines"]
        .as_array()
        .filter(|rows| rows.len() <= 4096)
        .ok_or("invalid authored line count")?;
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        io::object(row, &["page", "column", "run", "text"])?;
        lines.push(ProofLine {
            page: unsigned(row, "page")?.try_into()?,
            column: unsigned(row, "column")?.try_into()?,
            run: unsigned(row, "run")?.try_into()?,
            text: row["text"].as_str().ok_or("line text must be a string")?,
        });
    }
    let artwork = &value["artwork"];
    let result = if artwork.is_null() {
        render_magazine_proof_svg(&print, spread_index, grid, &lines, None)?
    } else {
        let png = artwork.get("png");
        if png.is_some() {
            io::object(artwork, &["placement", "description", "png"])?;
        } else {
            io::object(artwork, &["placement", "description"])?;
        }
        let placement = &artwork["placement"];
        io::object(
            placement,
            &[
                "bounds",
                "allow_outer_bleed",
                "fold_keepout_mm",
                "wrap_shape",
                "wrap_padding_mm",
            ],
        )?;
        io::object(&placement["bounds"], &["x", "y", "width", "height"])?;
        let placement: SpreadArtwork = serde_json::from_value(placement.clone())?;
        let description = artwork["description"]
            .as_str()
            .ok_or("artwork description must be a string")?;
        if let Some(png) = png {
            let png = png
                .as_str()
                .filter(|path| path.len() <= 1024 && path.split('/').all(io::safe_part))
                .ok_or("PNG must be a safe path relative to the spread manifest")?;
            if !std::path::Path::new(png)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                return Err("artwork file must be PNG".into());
            }
            let root = input.parent().ok_or("manifest parent is missing")?;
            let path = io::input(&root.join(png))?;
            if !path.starts_with(root) {
                return Err("artwork escapes spread directory".into());
            }
            let png_bytes = io::bounded(&path, 16 * 1024 * 1024)?;
            render_magazine_proof_svg_with_raster(
                &print,
                spread_index,
                grid,
                &lines,
                &RasterArtwork {
                    placement,
                    description,
                    png_bytes: &png_bytes,
                },
            )?
        } else {
            render_magazine_proof_svg(
                &print,
                spread_index,
                grid,
                &lines,
                Some(&ArtworkPlaceholder {
                    placement,
                    description,
                }),
            )?
        }
    };
    File::create_new(&out)?.write_all(result.as_bytes())?;
    println!(
        "{}",
        json!({"schema_version":1,"proof":out,"spread_index":spread_index,"authored_runs":lines.len()})
    );
    Ok(())
}

fn unsigned(value: &Value, field: &str) -> Result<u64> {
    value[field]
        .as_u64()
        .ok_or_else(|| format!("{field} must be an unsigned integer").into())
}
