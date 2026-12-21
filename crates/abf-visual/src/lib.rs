//! # abf-visual —— 完整视觉引擎（M2）
//!
//! 确定性、零 AI 的书本全套视觉产出，由三部分组成：
//!
//! - [`render_cover`]：参数化封面（背景 + 程序化纹样 + 标题 + 作者 + 装饰线），
//!   输出 SVG 并锁定 `preserveAspectRatio` 等比缩放；
//! - [`chrome`]：书籍「外壳」视觉组件 —— 卷首过渡页、章节头图（Chapter Banner）、
//!   场景分隔纹样（Scene Divider）、章末尾花（Endpiece）；
//! - [`stylesheet`]：全书美术指导 [`VisualStyleSheet`]，由 [`style_sheet`] 确定性地
//!   从题材 / 配色推导；[`StyleSheetProvider`] 为后续接 LLM 美指 Skill 预留的接口
//!   （M3 接入，本阶段仅留接口 + 确定性实现）。
//!
//! - [`raster`]：位图精加工 —— Luminance-to-Alpha 抠图、边缘羽化、自适应融合、
//!   矢量化（输出 `currentColor` 的 SVG 路径）。
//!
//! 外部资产（shan-shui-inf / roughr / geo_pattern）为可选接入点：当前内置
//! [`PatternKind::Geo`] 确定性实现，其余风格回退到 Geo，保证零外部依赖可编译。

pub mod chrome;
pub mod isbn_barcode;
pub mod promo;
pub mod offline_cover;
pub mod raster;
pub mod stylesheet;
pub mod theme;

pub use theme::{ThemeError, ThemeOverrides, ThemeVariables};

use abf_ir::BookMeta;

pub use chrome::{
    render_book_artwork, render_chapter_banner, render_endpiece, render_scene_divider,
    render_volume_opening, ArtworkKind, BannerOptions, BookArtwork, DividerOptions,
    EndpieceOptions, OpeningOptions,
};
pub use promo::{render_promo_kit, PromoItem, PromoKit};
pub use raster::{
    feather_alpha, fuse_adaptive, luminance_to_alpha, trace_to_svg, AlphaOptions, FeatherOptions,
    FuseOptions, VectorizeOptions, Vectorizer,
};
pub use stylesheet::{
    style_sheet, ArtBrief, DeterministicStyleSheet, Motif, StyleSheetProvider, Typography,
    VisualStyleSheet,
};

/// 所有 SVG 输出统一采用的等比缩放策略：中置、完整容纳、保持宽高比。
/// 禁止拉伸变形，供 EPUB / 印刷 / 前端统一引用。
pub const SVG_PRESERVE_ASPECT: &str = "xMidYMid meet";

/// 封面纹样类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternKind {
    /// 内置几何纹样（确定性伪随机）。
    Geo,
    /// 山水风格（预留，回退 Geo）。
    ShanShui,
    /// 手绘粗糙风格（预留，回退 Geo）。
    Rough,
}

/// 封面配色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverPalette {
    pub background: String,
    pub foreground: String,
    pub accent: String,
}

impl CoverPalette {
    /// 依据索引选择内置配色。
    pub fn from_index(i: usize) -> Self {
        const SETS: &[(&str, &str, &str)] = &[
            ("#1f2a37", "#f5efe1", "#c9a227"), // 靛青 + 米金
            ("#f6f0e4", "#3b3226", "#8c5a3c"), // 宣纸 + 赭石
            ("#0f172a", "#e2e8f0", "#38bdf8"), // 深蓝 + 天青
            ("#2d1b2e", "#f3e8ee", "#e07a5f"), // 紫褐 + 陶土
            ("#10231a", "#e6f2e9", "#7fae8b"), // 墨绿 + 苔青
            ("#26201a", "#efe6d8", "#b38b59"), // 咖 + 驼
        ];
        let (bg, fg, ac) = SETS[i % SETS.len()];
        Self {
            background: bg.to_string(),
            foreground: fg.to_string(),
            accent: ac.to_string(),
        }
    }
}

/// 封面选项。
#[derive(Debug, Clone)]
pub struct CoverOptions {
    pub width: u32,
    pub height: u32,
    pub palette: CoverPalette,
    pub pattern: PatternKind,
    /// 标题每行最大字符数。
    pub title_wrap: usize,
}

impl Default for CoverOptions {
    fn default() -> Self {
        Self {
            width: 1600,
            height: 2560,
            palette: CoverPalette::from_index(0),
            pattern: PatternKind::Geo,
            title_wrap: 7,
        }
    }
}

/// 确定性伪随机数（FNV-1a 播种 + xorshift64）。
pub(crate) struct Rng {
    state: u64,
}

impl Rng {
    pub(crate) fn new(seed_text: &str) -> Self {
        let hash = blake3::hash(seed_text.as_bytes());
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&hash.as_bytes()[..8]);
        let state = u64::from_le_bytes(bytes) | 1;
        Self { state }
    }

    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn next_f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f()
    }
}

pub(crate) fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// 按字符数换行（CJK 友好；对 ASCII 词按空格尽量不切断）。
pub fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let max = max_chars.max(1);
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur_len = 0;
            }
            continue;
        }
        cur.push(ch);
        cur_len += 1;
        if cur_len >= max {
            lines.push(std::mem::take(&mut cur));
            cur_len = 0;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_pattern(kind: PatternKind, opts: &CoverOptions, seed: &str) -> String {
    // 除 Geo 外的风格当前回退到 Geo（预留外部资产接入点）。
    let _ = kind;
    let mut rng = Rng::new(seed);
    let mut out = String::new();
    let w = opts.width as f64;
    let h = opts.height as f64;

    // 装饰性圆 / 多边形 / 线条。
    let count = 14;
    for i in 0..count {
        let cx = rng.range(w * 0.05, w * 0.95);
        let cy = rng.range(h * 0.05, h * 0.75);
        let r = rng.range(w * 0.03, w * 0.16);
        let opacity = 0.04 + rng.next_f() * 0.10;
        if i % 3 == 0 {
            out.push_str(&format!(
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"2\" opacity=\"{op:.3}\"/>\n",
                accent = opts.palette.accent,
                op = opacity
            ));
        } else if i % 3 == 1 {
            // 三角形
            let x2 = cx + rng.range(-r, r);
            let y2 = cy + rng.range(-r, r);
            let x3 = cx + rng.range(-r, r);
            let y3 = cy + rng.range(-r, r);
            out.push_str(&format!(
                "<polygon points=\"{cx:.1},{cy:.1} {x2:.1},{y2:.1} {x3:.1},{y3:.1}\" fill=\"{accent}\" opacity=\"{op:.3}\"/>\n",
                accent = opts.palette.accent,
                op = opacity
            ));
        } else {
            out.push_str(&format!(
                "<line x1=\"{cx:.1}\" y1=\"{cy:.1}\" x2=\"{cx:.1}\" y2=\"{y2:.1}\" stroke=\"{fg}\" stroke-width=\"1\" opacity=\"{op:.3}\"/>\n",
                y2 = cy + rng.range(20.0, h * 0.2),
                fg = opts.palette.foreground,
                op = opacity
            ));
        }
    }
    out
}

/// 生成封面 SVG。
pub fn render_cover(meta: &BookMeta, opts: &CoverOptions) -> String {
    render_cover_with_sheet(meta, opts, None)
}

fn render_cover_with_sheet(
    meta: &BookMeta, opts: &CoverOptions, theme: Option<&VisualStyleSheet>,
) -> String {
    let palette = theme.map_or(&opts.palette, |sheet| &sheet.palette);
    let display_font = theme.map_or("'Noto Serif SC','Source Han Serif SC',serif", |sheet| &sheet.typography.display_family);
    let body_font = theme.map_or("'Noto Sans SC',sans-serif", |sheet| &sheet.typography.body_family);
    let w = opts.width;
    let h = opts.height;
    let title = if meta.title.trim().is_empty() {
        "未命名"
    } else {
        meta.title.trim()
    };
    let seed = format!("{title}|{}", palette.background);
    let (pattern, separator_weight) = match theme {
        None => (render_pattern(opts.pattern, opts, &seed), "3".to_owned()),
        Some(sheet) => {
            let mut motifs = String::new();
            if sheet.density > 0.0 {
                let mut rng = Rng::new(&seed);
                let count = (f64::from(sheet.density) * 3.0).ceil() as u32;
                let wf = f64::from(w);
                let hf = f64::from(h);
                let size = (wf * 0.08).min(hf * 0.10);
                motifs.push_str("<g data-theme-motif=\"inherited\" opacity=\"0.48\">\n");
                for i in 0..count {
                    let x = wf * (f64::from(i + 1) / f64::from(count + 1));
                    motifs.push_str(&chrome::motif_ornament(sheet, x, hf * 0.16, size, &mut rng));
                }
                motifs.push_str("</g>\n");
            }
            (motifs, format!("{:.2}", 3.0 * sheet.line_weight))
        }
    };

    let lines = wrap_text(title, opts.title_wrap);
    let title_font = (h as f64 / 16.0).clamp(40.0, 150.0);
    let line_gap = title_font * 1.25;
    let block_h = line_gap * lines.len() as f64;
    let start_y = (h as f64 * 0.42 - block_h / 2.0) + title_font;

    let mut texts = String::new();
    for (i, line) in lines.iter().enumerate() {
        let y = start_y + i as f64 * line_gap;
        texts.push_str(&format!(
            "<text x=\"{cx}\" y=\"{y:.1}\" font-family=\"{display_font}\" font-size=\"{fs:.1}\" fill=\"{fg}\" text-anchor=\"middle\">{t}</text>\n",
            cx = w / 2,
            fs = title_font,
            fg = palette.foreground,
            t = xml_escape(line)
        ));
    }

    let accent_y = start_y - title_font * 1.1;
    let author = meta.author.as_deref().unwrap_or("");

    let mut author_text = String::new();
    if !author.trim().is_empty() {
        author_text.push_str(&format!(
            "<text x=\"{cx}\" y=\"{y:.1}\" font-family=\"{body_font}\" font-size=\"{fs:.1}\" fill=\"{accent}\" text-anchor=\"middle\">{t}</text>\n",
            cx = w / 2,
            y = h as f64 * 0.90,
            fs = title_font * 0.5,
            accent = palette.accent,
            t = xml_escape(author)
        ));
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"{par}\">\n\
<rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>\n\
{pattern}\
<line x1=\"{lx1}\" y1=\"{ay:.1}\" x2=\"{lx2}\" y2=\"{ay:.1}\" stroke=\"{accent}\" stroke-width=\"{separator_weight}\"/>\n\
{texts}\
{author}\
</svg>\n",
        w = w,
        h = h,
        par = SVG_PRESERVE_ASPECT,
        bg = palette.background,
        lx1 = w / 4,
        lx2 = w * 3 / 4,
        ay = accent_y,
        accent = palette.accent,
        texts = texts,
        author = author_text,
    )
}

/// 视觉引擎接口。
pub trait VisualEngine {
    fn name(&self) -> &str;
    fn render_cover(&self, meta: &BookMeta, opts: &CoverOptions) -> String;
}

/// 默认参数化封面引擎。
#[derive(Debug, Clone, Copy, Default)]
pub struct ParametricCoverEngine;

impl VisualEngine for ParametricCoverEngine {
    fn name(&self) -> &str {
        "abf-parametric-cover"
    }
    fn render_cover(&self, meta: &BookMeta, opts: &CoverOptions) -> String {
        render_cover(meta, opts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(title: &str, author: Option<&str>) -> BookMeta {
        BookMeta {
            title: title.into(),
            author: author.map(str::to_string),
            language: None,
            ..Default::default()
        }
    }

    #[test]
    fn svg_has_dimensions_and_title() {
        let svg = render_cover(&meta("山海经异闻", Some("某作者")), &CoverOptions::default());
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("width=\"1600\""));
        assert!(svg.contains("height=\"2560\""));
        assert!(svg.contains("山海经异闻") || svg.contains("山海经"));
        assert!(svg.contains("某作者"));
    }

    #[test]
    fn escape_special_chars() {
        let opts = CoverOptions {
            title_wrap: 50,
            ..CoverOptions::default()
        };
        let svg = render_cover(&meta("A & B <C>", None), &opts);
        assert!(svg.contains("A &amp; B &lt;C&gt;"));
    }

    #[test]
    fn wrap_text_splits_cjk() {
        let lines = wrap_text("一二三四五六七八九十", 4);
        assert_eq!(lines, vec!["一二三四", "五六七八", "九十"]);
    }

    #[test]
    fn deterministic() {
        let opts = CoverOptions::default();
        let a = render_cover(&meta("确定性", None), &opts);
        let b = render_cover(&meta("确定性", None), &opts);
        assert_eq!(a, b);
    }

    #[test]
    fn all_palettes_render() {
        for i in 0..6 {
            let opts = CoverOptions {
                palette: CoverPalette::from_index(i),
                ..CoverOptions::default()
            };
            let svg = render_cover(&meta("书名", None), &opts);
            assert!(svg.contains("<svg"));
        }
    }
}
