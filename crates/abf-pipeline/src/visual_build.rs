//! Opt-in inheritance for a complete, isolated build.

use abf_layout::DesignTokens;
use abf_visual::{style_sheet, ArtBrief, ThemeVariables};

use super::{BuildRequest, PipelineError, ThemeOverrides};

pub(crate) struct BuildVisualTheme {
    pub(crate) variables: ThemeVariables,
    pub(crate) key: String,
}

fn luminance(hex: &str) -> Option<f64> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |offset| {
        let c = f64::from(u8::from_str_radix(&raw[offset..offset + 2], 16).unwrap()) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4))
}

fn contrast(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (luminance(a)?, luminance(b)?);
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

impl BuildVisualTheme {
    pub(crate) fn resolve(
        req: &BuildRequest,
        overrides: &ThemeOverrides,
    ) -> Result<Self, PipelineError> {
        let base = style_sheet(&ArtBrief {
            title: req.book.meta.title.clone(),
            author: req.book.meta.author.clone(),
            genre: req.art_direction.clone(),
            palette_index: req.palette,
        });
        let variables = ThemeVariables::inherit(&base, overrides.clone())?;
        let s = variables.stylesheet();
        // Accent doubles as heading/link and cover text. When pairing a new
        // background, require the same minimum as for body text.
        for (field, foreground) in [("foreground", s.foreground()), ("accent", s.accent())] {
            let ratio = contrast(foreground, s.background()).expect("ThemeVariables validates hex");
            if ratio < 4.5 {
                return Err(PipelineError::VisualContrast { field, ratio });
            }
        }
        let seed = serde_json::to_vec(&serde_json::json!({
            "schema": "visual-theme-v1",
            "name": s.name,
            "background": s.background(),
            "foreground": s.foreground(),
            "accent": s.accent(),
            "display_font": s.typography.display_family,
            "body_font": s.typography.body_family,
            "motif": format!("{:?}", s.motif),
            "line_weight_bits": s.line_weight.to_bits(),
            "density_bits": s.density.to_bits(),
            "corner_radius_bits": s.corner_radius.to_bits(),
            "cover": [req.cover_w, req.cover_h],
        }))
        .map_err(|e| PipelineError::Layout(e.to_string()))?;
        let key = abf_ir::content_fingerprint(&seed);
        Ok(Self { variables, key })
    }

    pub(crate) fn apply(&self, tokens: &mut DesignTokens) {
        let s = self.variables.stylesheet();
        tokens.color_bg = s.background().to_owned();
        tokens.color_text = s.foreground().to_owned();
        tokens.color_accent = s.accent().to_owned();
        if contrast(&tokens.color_muted, s.background()).is_none_or(|ratio| ratio < 4.5) {
            tokens.color_muted = s.foreground().to_owned();
        }
        tokens.font_serif = s.typography.body_family.clone();
        tokens.font_sans = s.typography.display_family.clone();
    }
}
