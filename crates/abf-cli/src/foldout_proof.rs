//! Authored front-side proof of one right fore-edge fold-in flap.
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use abf_layout::foldout::{render_right_foldout_svg, FoldoutSpec};
use abf_layout::print_proof::PrintSpec;
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Local schema-v1 JSON with all dimensions in mm.
    manifest: PathBuf,
    /// New .svg proof. Not a cut die or production print certification.
    #[arg(long)]
    out: PathBuf,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let input = io::input(&args.manifest)?;
    let out = io::out(&args.out, "svg")?;
    let v: Value = serde_json::from_slice(&io::bounded(&input, 16 * 1024)?)?;
    io::object(
        &v,
        &[
            "schema_version",
            "print",
            "spread_index",
            "flap",
            "flap_label",
        ],
    )?;
    if v["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version 1".into());
    }
    io::object(
        &v["print"],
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
    io::object(&v["flap"], &["flap_width_mm", "tuck_clearance_mm"])?;
    let print: PrintSpec = serde_json::from_value(v["print"].clone())?;
    let flap: FoldoutSpec = serde_json::from_value(v["flap"].clone())?;
    let spread = v["spread_index"]
        .as_u64()
        .ok_or("spread_index must be an unsigned integer")?
        .try_into()?;
    let label = v["flap_label"]
        .as_str()
        .ok_or("flap_label must be a string")?;
    let svg = render_right_foldout_svg(&print, spread, flap, label)?;
    File::create_new(&out)?.write_all(svg.as_bytes())?;
    println!(
        "{}",
        json!({"schema_version":1,"proof":out,"spread_index":spread,"kind":"right_fold_in_geometry_proof"})
    );
    Ok(())
}
