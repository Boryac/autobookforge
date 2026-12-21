//! Fixed-layout children's picture-book XHTML page compiler (PRD #02).
//! The EPUB packager is responsible for manifest assets, the spine and OPF rendition metadata.

use serde::{Deserialize, Serialize};
use std::fmt::Write;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingPanel {
    pub rect: PixelRect,
    pub text: String,
    pub font_px: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IllustrationPanel {
    pub rect: PixelRect,
    /// Manifest path relative to this XHTML file, such as "art/chapter1.png".
    /// External URLs, traversal, fragments, percent escapes and data URLs are not accepted.
    pub asset_path: String,
    /// Use an empty value only for a decorative image.
    pub alt: String,
    #[serde(default)]
    pub decorative: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureBookPage {
    pub width_px: u32,
    pub height_px: u32,
    pub language: String,
    pub title: String,
    pub illustration: IllustrationPanel,
    pub child: ReadingPanel,
    /// Optional separate parent guide; follows the children's text in reading order.
    #[serde(default)]
    pub parent: Option<ReadingPanel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PictureBookError {
    #[error("fixed-layout viewport dimensions must be nonzero")]
    InvalidViewport,
    #[error("{0} lies outside the viewport or has no area")]
    PanelOutOfBounds(&'static str),
    #[error("{0} and {1} overlap")]
    OverlappingPanels(&'static str, &'static str),
    #[error("{0} requires nonempty text and a font size between 8px and the panel height")]
    InvalidTextPanel(&'static str),
    #[error("invalid relative illustration path")]
    InvalidAssetPath,
    #[error("informative illustration requires alt text")]
    MissingAlt,
    #[error("title and language must identify the page")]
    InvalidMetadata,
}

impl PixelRect {
    fn inside(self, w: u32, h: u32) -> bool {
        self.width > 0
            && self.height > 0
            && self.x.checked_add(self.width).is_some_and(|end| end <= w)
            && self.y.checked_add(self.height).is_some_and(|end| end <= h)
    }

    /// Only call after validating both rectangles against the viewport.
    fn overlaps(self, rhs: Self) -> bool {
        self.x < rhs.x + rhs.width
            && rhs.x < self.x + self.width
            && self.y < rhs.y + rhs.height
            && rhs.y < self.y + self.height
    }
}

fn is_local_asset(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        })
}

fn xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t'
            | '\n'
            | '\r'
            | '\u{20}'..='\u{d7ff}'
            | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}' => out.push(ch),
            _ => out.push('\u{fffd}'),
        }
    }
    out
}

impl PictureBookPage {
    pub fn validate(&self) -> Result<(), PictureBookError> {
        if self.width_px == 0 || self.height_px == 0 {
            return Err(PictureBookError::InvalidViewport);
        }
        let valid_language = self.language.split('-').all(|subtag| {
            !subtag.is_empty()
                && subtag.len() <= 8
                && subtag.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        if self.title.trim().is_empty() || !valid_language {
            return Err(PictureBookError::InvalidMetadata);
        }
        if !is_local_asset(&self.illustration.asset_path) {
            return Err(PictureBookError::InvalidAssetPath);
        }
        if self.illustration.alt.trim().is_empty() && !self.illustration.decorative {
            return Err(PictureBookError::MissingAlt);
        }
        let mut panels = vec![
            ("illustration", self.illustration.rect),
            ("child", self.child.rect),
        ];
        if let Some(parent) = &self.parent {
            panels.push(("parent", parent.rect));
        }
        for &(name, rect) in &panels {
            if !rect.inside(self.width_px, self.height_px) {
                return Err(PictureBookError::PanelOutOfBounds(name));
            }
        }
        for (i, &(name, rect)) in panels.iter().enumerate() {
            for &(other, rhs) in &panels[i + 1..] {
                if rect.overlaps(rhs) {
                    return Err(PictureBookError::OverlappingPanels(name, other));
                }
            }
        }
        for (name, panel) in [
            ("child", Some(&self.child)),
            ("parent", self.parent.as_ref()),
        ] {
            if let Some(panel) = panel {
                if panel.text.trim().is_empty() || !(8..=panel.rect.height).contains(&panel.font_px)
                {
                    return Err(PictureBookError::InvalidTextPanel(name));
                }
            }
        }
        Ok(())
    }

    /// Emit an EPUB-compatible XHTML spine item including the fixed viewport declaration.
    /// The three panels keep semantic reading order even if positioning CSS is ignored.
    pub fn render_xhtml(&self) -> Result<String, PictureBookError> {
        self.validate()?;
        let lang = &self.language;
        let (w, h) = (self.width_px, self.height_px);
        let mut page = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" lang="{lang}" xml:lang="{lang}"><head><title>{}</title><meta name="viewport" content="width={w}, height={h}"/><style>body{{margin:0;padding:0}} main{{position:relative;width:{w}px;height:{h}px}} .panel{{position:absolute;box-sizing:border-box}} .reading{{overflow-wrap:anywhere;white-space:pre-wrap;line-height:1.25}} img{{width:100%;height:100%;object-fit:contain}}</style></head><body><main>"#,
            xml_text(&self.title),
        );
        fn coordinate(r: PixelRect) -> String {
            format!(
                "left:{}px;top:{}px;width:{}px;height:{}px",
                r.x, r.y, r.width, r.height
            )
        }
        let art = &self.illustration;
        let alt = if art.decorative {
            String::new()
        } else {
            xml_text(&art.alt)
        };
        write!(
            page,
            r#"<div class="panel" style="{}"><img src="{}" alt="{alt}"/></div>"#,
            coordinate(art.rect),
            art.asset_path
        )
        .expect("writing to String cannot fail");
        fn reading(page: &mut String, tag: &str, id: &str, panel: &ReadingPanel) {
            write!(
                page,
                r#"<{tag} id="{id}" class="panel reading" style="{};font-size:{}px">{}</{tag}>"#,
                coordinate(panel.rect),
                panel.font_px,
                xml_text(&panel.text)
            )
            .expect("writing to String cannot fail");
        }
        reading(&mut page, "section", "child-reading", &self.child);
        if let Some(parent) = &self.parent {
            reading(&mut page, "aside", "parent-guide", parent);
        }
        page.push_str("</main></body></html>");
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> PictureBookPage {
        let rect = |y, height| PixelRect {
            x: 0,
            y,
            width: 500,
            height,
        };
        PictureBookPage {
            language: "zh-CN".into(),
            title: "风和 <鸟>".into(),
            width_px: 500,
            height_px: 650,
            illustration: IllustrationPanel {
                rect: rect(0, 350),
                asset_path: "art/bird.jpg".into(),
                alt: "鸟 & 花".into(),
                decorative: false,
            },
            child: ReadingPanel {
                rect: rect(350, 200),
                text: "小鸟\n飞过河岸".into(),
                font_px: 30,
            },
            parent: Some(ReadingPanel {
                rect: rect(550, 100),
                text: "问一问：它要去哪？".into(),
                font_px: 16,
            }),
        }
    }

    #[test]
    fn binds_viewport_and_coordinates_preserving_dom_reading_order() {
        let xhtml = page().render_xhtml().unwrap();
        assert!(xhtml.contains(r#"name="viewport" content="width=500, height=650""#));
        assert!(xhtml.contains(r#"left:0px;top:350px;width:500px;height:200px;font-size:30px"#));
        assert!(xhtml.contains("风和 &lt;鸟&gt;"));
        assert!(xhtml.contains(r#"alt="鸟 &amp; 花""#));
        assert!(xhtml.find("child-reading").unwrap() < xhtml.find("parent-guide").unwrap());
    }

    #[test]
    fn validates_bounds_with_overflow_and_rejects_overlapping_panels() {
        let mut spec = page();
        spec.child.rect.x = u32::MAX;
        assert_eq!(
            spec.validate(),
            Err(PictureBookError::PanelOutOfBounds("child"))
        );
        spec = page();
        spec.parent.as_mut().unwrap().rect.y = 549;
        assert_eq!(
            spec.validate(),
            Err(PictureBookError::OverlappingPanels("child", "parent"))
        );
    }

    #[test]
    fn rejects_remote_urls_traversal_and_missing_alt() {
        for path in [
            "https://example.com/a.svg",
            "../art/a.svg",
            "foo/%2E%2E/a.jpg",
            "/a.svg",
            "a\\b.jpg",
            "data:image/png;base64,a",
        ] {
            let mut spec = page();
            spec.illustration.asset_path = path.into();
            assert_eq!(
                spec.validate(),
                Err(PictureBookError::InvalidAssetPath),
                "{path}"
            );
        }
        let mut spec = page();
        spec.illustration.alt.clear();
        assert_eq!(spec.validate(), Err(PictureBookError::MissingAlt));
        spec.illustration.decorative = true;
        assert!(spec.render_xhtml().unwrap().contains(r#"alt="""#));
    }

    #[test]
    fn parent_guide_is_optional() {
        let mut spec = page();
        spec.parent = None;
        let xhtml = spec.render_xhtml().unwrap();
        assert!(!xhtml.contains("parent-guide"));
        assert!(xhtml.contains("小鸟\n飞过河岸"));
    }
}
