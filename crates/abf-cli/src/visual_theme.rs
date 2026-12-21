//! Bounded JSON entry point for the opt-in visual pipeline.

use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use abf_pipeline::{build_from_bookfile_with_visual_theme, BuildReport, BuildSelection};
use abf_visual::{Motif, ThemeOverrides};
use serde_json::Value;

const MAX_BYTES: u64 = 64 * 1024;

pub(crate) fn build(
    bookfile: &Path,
    selection: &BuildSelection,
    theme: &Path,
) -> Result<BuildReport, Box<dyn Error>> {
    let theme = std::path::absolute(theme)?;
    if !crate::batch::absolute_no_links(&theme)?.is_file() {
        return Err("--visual-theme must be a regular JSON file".into());
    }
    let mut bytes = Vec::new();
    File::open(theme)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("visual theme exceeds 64 KiB".into());
    }
    let overrides = parse_theme(serde_json::from_slice(&bytes)?)?;
    let bookfile = std::path::absolute(bookfile)?;
    if !crate::batch::absolute_no_links(&bookfile)?.is_file() {
        return Err("Bookfile is not a regular file".into());
    }
    let bookfile = bookfile.canonicalize()?;
    let directory = bookfile.parent().ok_or("missing project directory")?;
    crate::batch::validate_output(&directory.join("output"))?;
    Ok(build_from_bookfile_with_visual_theme(
        &bookfile, selection, &overrides,
    )?)
}

fn parse_theme(value: Value) -> Result<ThemeOverrides, Box<dyn Error>> {
    let fields = value.as_object().ok_or("visual theme must be an object")?;
    let mut theme = ThemeOverrides::default();
    for (key, value) in fields {
        let string = || -> Result<String, Box<dyn Error>> {
            value
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("visual theme {key} must be text").into())
        };
        let number = || -> Result<f32, Box<dyn Error>> {
            value
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("visual theme {key} must be a finite number").into())
        };
        match key.as_str() {
            "background" => theme.background = Some(string()?),
            "foreground" => theme.foreground = Some(string()?),
            "accent" => theme.accent = Some(string()?),
            "display_font" => theme.display_font = Some(string()?),
            "body_font" => theme.body_font = Some(string()?),
            "motif" => {
                theme.motif = Some(match string()?.as_str() {
                    "geometric" => Motif::Geometric,
                    "floral" => Motif::Floral,
                    "landscape" => Motif::Landscape,
                    "botanical" => Motif::Botanical,
                    "minimal" => Motif::Minimal,
                    _ => return Err("invalid visual theme motif".into()),
                })
            }
            "line_weight" => theme.line_weight = Some(number()?),
            "density" => theme.density = Some(number()?),
            "corner_radius" => theme.corner_radius = Some(number()?),
            _ => return Err(format!("unknown visual theme field: {key}").into()),
        }
    }
    Ok(theme)
}
