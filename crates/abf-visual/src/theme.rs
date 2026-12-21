//! One validated visual theme for the cover, interior artwork and promotion kit.

use abf_ir::BookMeta;

use crate::{chrome, promo, render_cover_with_sheet, CoverOptions, Motif, VisualStyleSheet};
use std::fmt;

/// Overrides applied once to the supplied book style. Missing fields inherit.
#[derive(Debug, Clone, Default)]
pub struct ThemeOverrides {
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub accent: Option<String>,
    pub display_font: Option<String>,
    pub body_font: Option<String>,
    pub motif: Option<Motif>,
    pub line_weight: Option<f32>,
    pub density: Option<f32>,
    pub corner_radius: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeError {
    pub field: &'static str,
    pub reason: &'static str,
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid visual theme {}: {}", self.field, self.reason)
    }
}
impl std::error::Error for ThemeError {}

/// Checked inherited variables. The enclosed style is not mutably exposed:
/// each consumer gets the same validated source of truth.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeVariables(VisualStyleSheet);

fn is_hex_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn is_font_list(value: &str) -> bool {
    let mut count = 0;
    for font in value.split(',') {
        count += 1;
        let font = font.trim();
        let family = if font.starts_with('\'') || font.ends_with('\'') {
            let Some(name) = font
                .strip_prefix('\'')
                .and_then(|name| name.strip_suffix('\''))
            else {
                return false;
            };
            name
        } else {
            font
        };
        if !(1..=64).contains(&family.chars().count())
            || !family.chars().any(char::is_alphabetic)
            || !family
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        {
            return false;
        }
    }
    (1..=8).contains(&count)
}

impl ThemeVariables {
    /// Resolve the initial style and overrides together, validating inherited
    /// as well as editable values before interpolating them into SVG attributes.
    pub fn inherit(base: &VisualStyleSheet, overrides: ThemeOverrides) -> Result<Self, ThemeError> {
        let mut resolved = base.clone();
        if let Some(v) = overrides.background {
            resolved.palette.background = v;
        }
        if let Some(v) = overrides.foreground {
            resolved.palette.foreground = v;
        }
        if let Some(v) = overrides.accent {
            resolved.palette.accent = v;
        }
        if let Some(v) = overrides.display_font {
            resolved.typography.display_family = v;
        }
        if let Some(v) = overrides.body_font {
            resolved.typography.body_family = v;
        }
        if let Some(v) = overrides.motif {
            resolved.motif = v;
        }
        if let Some(v) = overrides.line_weight {
            resolved.line_weight = v;
        }
        if let Some(v) = overrides.density {
            resolved.density = v;
        }
        if let Some(v) = overrides.corner_radius {
            resolved.corner_radius = v;
        }

        for (field, value) in [
            ("background", &resolved.palette.background),
            ("foreground", &resolved.palette.foreground),
            ("accent", &resolved.palette.accent),
        ] {
            if !is_hex_color(value) {
                return Err(ThemeError {
                    field,
                    reason: "expected #RRGGBB",
                });
            }
        }
        for (field, value) in [
            ("display_font", &resolved.typography.display_family),
            ("body_font", &resolved.typography.body_family),
        ] {
            if !is_font_list(value) {
                return Err(ThemeError {
                    field,
                    reason: "expected 1–8 safe font family names",
                });
            }
        }
        for (field, value, range) in [
            ("line_weight", resolved.line_weight, 0.25..=3.0),
            ("density", resolved.density, 0.0..=1.0),
            ("corner_radius", resolved.corner_radius, 0.0..=1.0),
        ] {
            if !range.contains(&value) {
                return Err(ThemeError {
                    field,
                    reason: "value outside supported range",
                });
            }
        }
        Ok(Self(resolved))
    }

    /// Share the read-only resolved style with existing style-based renderers.
    pub fn stylesheet(&self) -> &VisualStyleSheet {
        &self.0
    }

    /// Use the existing cover renderer with dimensions and wrapping from options.
    /// Palette and motif come from the resolved theme, never the cover options.
    pub fn cover(&self, meta: &BookMeta, geometry: &CoverOptions) -> String {
        render_cover_with_sheet(meta, geometry, Some(self.stylesheet()))
    }

    pub fn artwork(
        &self,
        volume_label: Option<&str>,
        subtitle: Option<&str>,
        chapter_titles: &[String],
    ) -> chrome::BookArtwork {
        chrome::render_book_artwork(
            self.stylesheet(),
            volume_label.map(str::to_owned),
            subtitle.map(str::to_owned),
            chapter_titles,
        )
    }

    pub fn promo(&self, meta: &BookMeta) -> promo::PromoKit {
        promo::render_promo_kit_with_shared_motif(meta, self.stylesheet(), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{style_sheet, ArtBrief, CoverPalette, PatternKind};

    fn theme() -> ThemeVariables {
        let base = style_sheet(&ArtBrief::new("Test", 0));
        ThemeVariables::inherit(
            &base,
            ThemeOverrides {
                accent: Some("#123456".to_owned()),
                display_font: Some("'示例字体','Noto Sans SC',sans-serif".into()),
                body_font: Some("KaiTi,serif".into()),
                motif: Some(Motif::Floral),
                line_weight: Some(2.0),
                ..ThemeOverrides::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn cover_head_divider_and_promo_share_theme_without_overwriting_cover_geometry() {
        let theme = theme();
        let meta = BookMeta {
            title: "Book <test>".into(),
            author: Some("Author".into()),
            ..Default::default()
        };
        let options = CoverOptions {
            width: 600,
            height: 960,
            palette: CoverPalette::from_index(4),
            pattern: PatternKind::Rough,
            title_wrap: 25,
        };
        let cover = theme.cover(&meta, &options);
        assert_eq!(theme.cover(&meta, &options), cover);
        assert!(cover.contains(r#"viewBox="0 0 600 960""#));
        assert!(cover.contains("Book &lt;test&gt;"));
        assert!(cover.contains("'示例字体','Noto Sans SC',sans-serif"));
        assert!(cover.contains(r#"font-family="KaiTi,serif""#));
        assert!(!cover.contains(&options.palette.background));

        let kit = theme.artwork(Some("Opening"), Some("Subtitle"), &["Chapter".into()]);
        assert_eq!(&kit.style, theme.stylesheet());
        let promo = theme.promo(&meta);
        for svg in [
            &cover,
            &kit.volume_opening,
            &kit.banners[0],
            &kit.dividers[0],
            &promo.items[0].svg,
        ] {
            assert!(svg.contains("#123456"));
        }
        for svg in [
            &cover,
            &kit.volume_opening,
            &kit.banners[0],
            &kit.dividers[0],
        ] {
            assert!(svg.contains("<ellipse"));
        }
        assert!(kit.banners[0].contains("'示例字体','Noto Sans SC',sans-serif"));
        assert!(promo.items[0]
            .svg
            .contains("'示例字体','Noto Sans SC',sans-serif"));
        assert!(promo.items[0].svg.contains("<ellipse"));
        assert!(crate::render_cover(&meta, &options).contains(&options.palette.background));
    }

    #[test]
    fn rejects_unchecked_external_style_attributes_and_bounds() {
        let base = style_sheet(&ArtBrief::new("Test", 0));
        let error = ThemeVariables::inherit(
            &base,
            ThemeOverrides {
                accent: Some(r#"url(https://bad.example)"#.into()),
                ..ThemeOverrides::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.field, "accent");
        let error = ThemeVariables::inherit(
            &base,
            ThemeOverrides {
                display_font: Some(r#"Test" onload="bad"#.into()),
                ..ThemeOverrides::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.field, "display_font");
        let error = ThemeVariables::inherit(
            &base,
            ThemeOverrides {
                density: Some(f32::NAN),
                ..ThemeOverrides::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.field, "density");
    }

    #[test]
    fn inherited_palette_and_fonts_remain_intact_and_zero_density_keeps_cover_clear() {
        let base = style_sheet(&ArtBrief::new("Test", 3));
        assert_eq!(
            ThemeVariables::inherit(&base, ThemeOverrides::default())
                .unwrap()
                .stylesheet(),
            &base
        );
        let theme = ThemeVariables::inherit(
            &base,
            ThemeOverrides {
                density: Some(0.0),
                motif: Some(Motif::Floral),
                ..ThemeOverrides::default()
            },
        )
        .unwrap();
        let cover = theme.cover(
            &BookMeta {
                title: "Plain".into(),
                ..Default::default()
            },
            &CoverOptions::default(),
        );
        assert!(!cover.contains("data-theme-motif"));
        assert!(cover.contains(&base.palette.background));
    }
}
