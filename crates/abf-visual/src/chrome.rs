//! 书籍外壳视觉组件（SVG）：卷首过渡页、章节头图、场景分隔纹样、章末尾花。
//!
//! 全部组件从同一份 [`VisualStyleSheet`] 取色 / 取值，输出带
//! `preserveAspectRatio="xMidYMid meet"` 的等比 SVG，供 EPUB / 印刷 / Studio 前端统一引用。
//! 纹样由 [`Motif`] 驱动、[`Rng`] 确定性生成（同一输入必得同一 SVG）。

use crate::stylesheet::{Motif, VisualStyleSheet};
use crate::{xml_escape, Rng, SVG_PRESERVE_ASPECT};

/// 卷首过渡页选项。
#[derive(Debug, Clone)]
pub struct OpeningOptions {
    pub width: u32,
    pub height: u32,
    /// 卷名 / 分卷标题（可选）。
    pub volume_label: Option<String>,
    /// 副标题 / 题记（可选）。
    pub subtitle: Option<String>,
}

impl Default for OpeningOptions {
    fn default() -> Self {
        Self {
            width: 1600,
            height: 2560,
            volume_label: None,
            subtitle: None,
        }
    }
}

/// 章节头图选项。
#[derive(Debug, Clone)]
pub struct BannerOptions {
    pub width: u32,
    pub height: u32,
    /// 章节标题（可选，绘制于纹样下方）。
    pub label: Option<String>,
    /// 章节序号（可选，用于装饰性编号）。
    pub index: Option<usize>,
}

impl Default for BannerOptions {
    fn default() -> Self {
        Self {
            width: 1600,
            height: 360,
            label: None,
            index: None,
        }
    }
}

/// 场景分隔纹样选项。
#[derive(Debug, Clone)]
pub struct DividerOptions {
    pub width: u32,
    pub height: u32,
    /// 变体种子（换一个种子换一种排布）。
    pub variant: u32,
}

impl Default for DividerOptions {
    fn default() -> Self {
        Self {
            width: 800,
            height: 120,
            variant: 0,
        }
    }
}

/// 章末尾花选项。
#[derive(Debug, Clone)]
pub struct EndpieceOptions {
    pub width: u32,
    pub height: u32,
    pub variant: u32,
}

impl Default for EndpieceOptions {
    fn default() -> Self {
        Self {
            width: 400,
            height: 200,
            variant: 0,
        }
    }
}

/// 视觉资产种类（供登记 / 路由 / 前端选用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkKind {
    /// 封面。
    Cover,
    /// 卷首过渡页插画。
    VolumeOpening,
    /// 章节头图。
    ChapterBanner,
    /// 场景分隔纹样。
    SceneDivider,
    /// 章末尾花。
    Endpiece,
}

/// 一本书的全套外壳美术产出（封面由 [`crate::render_cover`] 单独生成）。
#[derive(Debug, Clone)]
pub struct BookArtwork {
    pub style: VisualStyleSheet,
    pub volume_opening: String,
    pub banners: Vec<String>,
    pub dividers: Vec<String>,
    pub endpieces: Vec<String>,
}

fn svg_open(w: u32, h: u32) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"{par}\">\n",
        w = w,
        h = h,
        par = SVG_PRESERVE_ASPECT
    )
}

/// 在 (cx, cy) 处画一个母题装饰，`size` 为标称半径。
pub(crate) fn motif_ornament(sheet: &VisualStyleSheet, cx: f64, cy: f64, size: f64, rng: &mut Rng) -> String {
    let accent = sheet.accent();
    let fg = sheet.foreground();
    let sw = (2.0 * sheet.line_weight).max(0.5);
    let mut out = String::new();
    match sheet.motif {
        Motif::Geometric => {
            // 同心菱形。
            for k in 0..3 {
                let s = size * (1.0 - 0.28 * k as f64);
                out.push_str(&format!(
                    "<polygon points=\"{cx:.1},{y1:.1} {x2:.1},{cy:.1} {cx:.1},{y2:.1} {x1:.1},{cy:.1}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"{op:.2}\"/>\n",
                    y1 = cy - s, x2 = cx + s, y2 = cy + s, x1 = cx - s,
                    op = 0.9 - 0.2 * k as f64
                ));
            }
            out.push_str(&format!(
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{accent}\"/>\n",
                r = (size * 0.10).max(2.0)
            ));
        }
        Motif::Floral => {
            // 花瓣（旋转椭圆）。
            let petals = 6;
            for k in 0..petals {
                let ang = std::f64::consts::PI * 2.0 * k as f64 / petals as f64;
                let px = cx + ang.cos() * size * 0.5;
                let py = cy + ang.sin() * size * 0.5;
                let rot = ang.to_degrees();
                out.push_str(&format!(
                    "<ellipse cx=\"{px:.1}\" cy=\"{py:.1}\" rx=\"{rx:.1}\" ry=\"{ry:.1}\" transform=\"rotate({rot:.1} {px:.1} {py:.1})\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"0.85\"/>\n",
                    rx = size * 0.42, ry = size * 0.20
                ));
            }
            out.push_str(&format!(
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{accent}\"/>\n",
                r = (size * 0.14).max(2.0)
            ));
        }
        Motif::Landscape => {
            // 层叠山形 + 水波。
            for k in 0..3 {
                let base = cy + size * (0.35 - 0.25 * k as f64);
                let span = size * (1.0 - 0.15 * k as f64);
                out.push_str(&format!(
                    "<polyline points=\"{x0:.1},{base:.1} {x1:.1},{peak:.1} {x2:.1},{base:.1}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{sw:.1}\" opacity=\"{op:.2}\"/>\n",
                    x0 = cx - span, x1 = cx, x2 = cx + span,
                    peak = base - size * (0.5 - 0.12 * k as f64),
                    c = if k == 1 { accent } else { fg },
                    op = 0.9 - 0.2 * k as f64
                ));
            }
            out.push_str(&format!(
                "<path d=\"M {x0:.1} {y:.1} Q {qx:.1} {qy:.1} {cx:.1} {y:.1} T {x1:.1} {y:.1}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\"/>\n",
                x0 = cx - size, x1 = cx + size, y = cy + size * 0.55,
                qx = cx - size * 0.5, qy = cy + size * 0.35
            ));
        }
        Motif::Botanical => {
            // 枝干 + 叶片 + 点苔。
            out.push_str(&format!(
                "<line x1=\"{cx:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{fg}\" stroke-width=\"{sw:.1}\" opacity=\"0.8\"/>\n",
                y1 = cy + size * 0.7, x2 = cx + size * 0.5, y2 = cy - size * 0.5
            ));
            let leaves = 5;
            for k in 0..leaves {
                let t = k as f64 / (leaves - 1) as f64;
                let lx = cx + size * 0.5 * t;
                let ly = cy + size * (0.7 - 1.2 * t);
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                out.push_str(&format!(
                    "<ellipse cx=\"{ex:.1}\" cy=\"{ly:.1}\" rx=\"{rx:.1}\" ry=\"{ry:.1}\" transform=\"rotate({rot:.1} {ex:.1} {ly:.1})\" fill=\"{accent}\" opacity=\"0.75\"/>\n",
                    ex = lx + side * size * 0.22, rx = size * 0.18, ry = size * 0.08,
                    rot = side * 35.0
                ));
            }
            let _ = rng;
        }
        Motif::Minimal => {
            // 单线 + 小点。
            out.push_str(&format!(
                "<line x1=\"{x1:.1}\" y1=\"{cy:.1}\" x2=\"{x2:.1}\" y2=\"{cy:.1}\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"0.85\"/>\n",
                x1 = cx - size, x2 = cx + size
            ));
            out.push_str(&format!(
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{accent}\"/>\n",
                r = (size * 0.12).max(2.0)
            ));
        }
    }
    out
}

/// 生成卷首过渡页插画。
pub fn render_volume_opening(sheet: &VisualStyleSheet, opts: &OpeningOptions) -> String {
    let w = opts.width;
    let h = opts.height;
    let (wf, hf) = (w as f64, h as f64);
    let cx = wf / 2.0;
    let cy = hf * 0.40;
    let mut rng = Rng::new(&format!("opening|{}|{}", sheet.name, opts.volume_label.clone().unwrap_or_default()));

    let mut body = String::new();
    body.push_str(&format!(
        "<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n",
        w = w,
        h = h,
        bg = sheet.background()
    ));
    // 外框。
    let margin = wf * 0.08;
    body.push_str(&format!(
        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"0.55\"/>\n",
        x = margin, y = margin, rw = wf - margin * 2.0, rh = hf - margin * 2.0,
        accent = sheet.accent(), sw = 2.0 * sheet.line_weight
    ));
    body.push_str(&motif_ornament(sheet, cx, cy, wf * 0.22, &mut rng));

    let label = opts.volume_label.clone().unwrap_or_default();
    if !label.trim().is_empty() {
        let font = (wf / 12.0).clamp(48.0, 160.0);
        let lines = crate::wrap_text(label.trim(), 6);
        let gap = font * 1.3;
        let start = hf * 0.66;
        for (i, line) in lines.iter().enumerate() {
            body.push_str(&format!(
                "<text x=\"{cx:.1}\" y=\"{y:.1}\" font-family=\"{fam}\" font-size=\"{fs:.1}\" fill=\"{fg}\" text-anchor=\"middle\">{t}</text>\n",
                cx = cx, y = start + i as f64 * gap, fam = sheet.typography.display_family,
                fs = font, fg = sheet.foreground(), t = xml_escape(line)
            ));
        }
    }
    if let Some(sub) = &opts.subtitle {
        if !sub.trim().is_empty() {
            body.push_str(&format!(
                "<text x=\"{cx:.1}\" y=\"{y:.1}\" font-family=\"{fam}\" font-size=\"{fs:.1}\" fill=\"{accent}\" text-anchor=\"middle\">{t}</text>\n",
                cx = cx, y = hf * 0.86, fam = sheet.typography.body_family,
                fs = (wf / 40.0).clamp(20.0, 64.0), accent = sheet.accent(), t = xml_escape(sub)
            ));
        }
    }

    format!("{}{}</svg>\n", svg_open(w, h), body)
}

/// 生成章节头图（Chapter Banner）。
pub fn render_chapter_banner(sheet: &VisualStyleSheet, opts: &BannerOptions) -> String {
    let w = opts.width;
    let h = opts.height;
    let (wf, hf) = (w as f64, h as f64);
    let cx = wf / 2.0;
    let mut rng = Rng::new(&format!(
        "banner|{}|{}|{:?}",
        sheet.name,
        opts.index.unwrap_or(0),
        opts.label.clone().unwrap_or_default()
    ));

    let mut body = String::new();
    body.push_str(&format!(
        "<rect width=\"{w}\" height=\"{h}\" fill=\"none\"/>\n",
        w = w,
        h = h
    ));
    // 上下双线。
    let inset = wf * 0.10;
    for (y, op) in [(hf * 0.14, 0.7), (hf * 0.86, 0.45)] {
        body.push_str(&format!(
            "<line x1=\"{x1:.1}\" y1=\"{y:.1}\" x2=\"{x2:.1}\" y2=\"{y:.1}\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"{op:.2}\"/>\n",
            x1 = inset, x2 = wf - inset, y = y, accent = sheet.accent(),
            sw = 2.0 * sheet.line_weight, op = op
        ));
    }
    body.push_str(&motif_ornament(sheet, cx, hf * 0.30, hf * 0.18, &mut rng));

    if let Some(label) = &opts.label {
        if !label.trim().is_empty() {
            body.push_str(&format!(
                "<text x=\"{cx:.1}\" y=\"{y:.1}\" font-family=\"{fam}\" font-size=\"{fs:.1}\" fill=\"{fg}\" text-anchor=\"middle\">{t}</text>\n",
                cx = cx, y = hf * 0.68, fam = sheet.typography.display_family,
                fs = (hf * 0.26).clamp(28.0, 120.0), fg = sheet.foreground(), t = xml_escape(label.trim())
            ));
        }
    }

    format!("{}{}</svg>\n", svg_open(w, h), body)
}

/// 生成场景分隔纹样（Scene Divider）。
pub fn render_scene_divider(sheet: &VisualStyleSheet, opts: &DividerOptions) -> String {
    let w = opts.width;
    let h = opts.height;
    let (wf, hf) = (w as f64, h as f64);
    let cx = wf / 2.0;
    let cy = hf / 2.0;
    let mut rng = Rng::new(&format!("divider|{}|{}", sheet.name, opts.variant));

    let mut body = String::new();
    // 两侧渐隐线。
    let gap = hf * 1.4;
    for (x1, x2) in [(wf * 0.06, cx - gap), (cx + gap, wf * 0.94)] {
        body.push_str(&format!(
            "<line x1=\"{x1:.1}\" y1=\"{cy:.1}\" x2=\"{x2:.1}\" y2=\"{cy:.1}\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"0.55\" stroke-linecap=\"round\"/>\n",
            x1 = x1, x2 = x2, cy = cy, accent = sheet.accent(), sw = 1.6 * sheet.line_weight
        ));
    }
    body.push_str(&motif_ornament(sheet, cx, cy, hf * 0.32, &mut rng));
    format!("{}{}</svg>\n", svg_open(w, h), body)
}

/// 生成章末尾花（Endpiece）。
pub fn render_endpiece(sheet: &VisualStyleSheet, opts: &EndpieceOptions) -> String {
    let w = opts.width;
    let h = opts.height;
    let (wf, hf) = (w as f64, h as f64);
    let cx = wf / 2.0;
    let cy = hf * 0.55;
    let mut rng = Rng::new(&format!("endpiece|{}|{}", sheet.name, opts.variant));

    let mut body = String::new();
    body.push_str(&motif_ornament(sheet, cx, cy, hf * 0.30, &mut rng));
    // 底部收束短横。
    body.push_str(&format!(
        "<line x1=\"{x1:.1}\" y1=\"{y:.1}\" x2=\"{x2:.1}\" y2=\"{y:.1}\" stroke=\"{accent}\" stroke-width=\"{sw:.1}\" opacity=\"0.6\"/>\n",
        x1 = cx - wf * 0.14, x2 = cx + wf * 0.14, y = hf * 0.88,
        accent = sheet.accent(), sw = 2.0 * sheet.line_weight
    ));
    format!("{}{}</svg>\n", svg_open(w, h), body)
}

/// 为一本书生成全套外壳美术（卷首 + 每章头图 + 通用分隔 / 尾花）。
pub fn render_book_artwork(
    sheet: &VisualStyleSheet,
    volume_label: Option<String>,
    subtitle: Option<String>,
    chapter_titles: &[String],
) -> BookArtwork {
    let volume_opening = render_volume_opening(
        sheet,
        &OpeningOptions {
            volume_label,
            subtitle,
            ..OpeningOptions::default()
        },
    );
    let banners = chapter_titles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            render_chapter_banner(
                sheet,
                &BannerOptions {
                    label: Some(t.clone()),
                    index: Some(i + 1),
                    ..BannerOptions::default()
                },
            )
        })
        .collect();
    let dividers = (0..2)
        .map(|v| render_scene_divider(sheet, &DividerOptions { variant: v, ..DividerOptions::default() }))
        .collect();
    let endpieces = (0..1)
        .map(|v| render_endpiece(sheet, &EndpieceOptions { variant: v, ..EndpieceOptions::default() }))
        .collect();
    BookArtwork {
        style: sheet.clone(),
        volume_opening,
        banners,
        dividers,
        endpieces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stylesheet::style_sheet;
    use crate::ArtBrief;

    fn sheet() -> VisualStyleSheet {
        style_sheet(&ArtBrief::new("测试书", 0).with_genre(Some("仙侠".into())))
    }

    #[test]
    fn all_components_are_svg_with_aspect_lock() {
        let s = sheet();
        let svgs = [
            render_volume_opening(&s, &OpeningOptions::default()),
            render_chapter_banner(&s, &BannerOptions::default()),
            render_scene_divider(&s, &DividerOptions::default()),
            render_endpiece(&s, &EndpieceOptions::default()),
        ];
        for svg in svgs {
            assert!(svg.starts_with("<?xml"));
            assert!(svg.contains("<svg"));
            assert!(svg.contains("preserveAspectRatio=\"xMidYMid meet\""));
            assert!(svg.trim_end().ends_with("</svg>"));
        }
    }

    #[test]
    fn banner_label_rendered_and_escaped() {
        let s = sheet();
        let svg = render_chapter_banner(
            &s,
            &BannerOptions {
                label: Some("A & B".into()),
                ..BannerOptions::default()
            },
        );
        assert!(svg.contains("A &amp; B"));
    }

    #[test]
    fn deterministic() {
        let s = sheet();
        let a = render_scene_divider(&s, &DividerOptions::default());
        let b = render_scene_divider(&s, &DividerOptions::default());
        assert_eq!(a, b);
    }

    #[test]
    fn book_artwork_counts() {
        let s = sheet();
        let titles: Vec<String> = vec!["第一章".into(), "第二章".into(), "第三章".into()];
        let art = render_book_artwork(&s, Some("卷一".into()), None, &titles);
        assert_eq!(art.banners.len(), 3);
        assert!(!art.dividers.is_empty());
        assert!(!art.endpieces.is_empty());
        assert!(art.volume_opening.contains("卷一"));
    }

    #[test]
    fn every_motif_renders() {
        for p in 0..6 {
            let s = style_sheet(&ArtBrief::new("书", p));
            assert!(render_scene_divider(&s, &DividerOptions::default()).contains("<svg"));
        }
    }
}
