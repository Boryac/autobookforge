//! 全书美术指导（Visual Style Sheet）。
//!
//! [`VisualStyleSheet`] 是「一份书稿对应一套统一的视觉语言」的载体：配色、字体气质、
//! 装饰母题、线宽与密度。所有外壳组件（封面 / 卷首 / 章头 / 分隔 / 尾花）都从同一份
//! Style Sheet 取值，保证全书观感一致。
//!
//! 生成方式有两种：
//! - [`DeterministicStyleSheet`]：**本阶段默认实现**，纯规则驱动、零 AI、可复现；
//! - [`StyleSheetProvider`]：为后续接 LLM 美指 Skill 预留的接口（M3 接入）。

use crate::CoverPalette;

/// 字体气质：题字（display）与正文（body）各取一族。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typography {
    /// 题字 / 标题字族（CSS font-family 串）。
    pub display_family: String,
    /// 正文字族。
    pub body_family: String,
}

impl Typography {
    /// 衬线题字（文艺 / 古典）。
    fn serif() -> Self {
        Self {
            display_family: "'Noto Serif SC','Source Han Serif SC',serif".into(),
            body_family: "'Noto Serif SC',serif".into(),
        }
    }
    /// 无衬线题字（商务 / 现代）。
    fn sans() -> Self {
        Self {
            display_family: "'Noto Sans SC','Source Han Sans SC',sans-serif".into(),
            body_family: "'Noto Sans SC',sans-serif".into(),
        }
    }
}

/// 装饰母题（决定纹样的几何语言）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motif {
    /// 几何（直线 / 三角 / 同心圆）。
    Geometric,
    /// 花卉（花瓣 / 藤蔓曲线）。
    Floral,
    /// 山水（层叠山形 / 水波）。
    Landscape,
    /// 植物（枝叶 / 点苔）。
    Botanical,
    /// 极简（仅留细线与留白）。
    Minimal,
}

/// 全书视觉样式表。
#[derive(Debug, Clone, PartialEq)]
pub struct VisualStyleSheet {
    /// 样式表名称（用于缓存键 / 展示）。
    pub name: String,
    /// 配色。
    pub palette: CoverPalette,
    /// 字体气质。
    pub typography: Typography,
    /// 装饰母题。
    pub motif: Motif,
    /// 线宽缩放（相对基准，1.0 为标准）。
    pub line_weight: f32,
    /// 装饰密度（0..=1，越大纹样越繁）。
    pub density: f32,
    /// 圆角比例（0..=1，用于框线与分隔的柔化）。
    pub corner_radius: f32,
}

impl VisualStyleSheet {
    /// 主强调色（供组件直接引用）。
    pub fn accent(&self) -> &str {
        &self.palette.accent
    }
    /// 前景色。
    pub fn foreground(&self) -> &str {
        &self.palette.foreground
    }
    /// 背景色。
    pub fn background(&self) -> &str {
        &self.palette.background
    }
}

/// 美术需求简报：Style Sheet 的输入。
#[derive(Debug, Clone)]
pub struct ArtBrief {
    /// 书名。
    pub title: String,
    /// 作者（可选）。
    pub author: Option<String>,
    /// 题材标签（如「仙侠 / 言情 / 悬疑 / 诗词 / 商务」），可空。
    pub genre: Option<String>,
    /// 内置配色索引（0..=5）。
    pub palette_index: usize,
}

impl ArtBrief {
    /// 以标题 + 配色索引构造最小简报。
    pub fn new(title: impl Into<String>, palette_index: usize) -> Self {
        Self {
            title: title.into(),
            author: None,
            genre: None,
            palette_index,
        }
    }

    /// 附加作者。
    pub fn with_author(mut self, author: Option<String>) -> Self {
        self.author = author;
        self
    }

    /// 附题材。
    pub fn with_genre(mut self, genre: Option<String>) -> Self {
        self.genre = genre;
        self
    }
}

/// Style Sheet 生成器接口。
///
/// 本阶段由 [`DeterministicStyleSheet`] 实现；M3 可由 LLM 美指 Skill 提供另一实现，
/// 两者对上层调用者完全等价（同一 [`VisualStyleSheet`] 输出契约）。
pub trait StyleSheetProvider {
    /// 依据简报推导全书样式表。
    fn derive(&self, brief: &ArtBrief) -> VisualStyleSheet;
}

/// 确定性美术指导：按题材关键词映射母题 + 字体气质，配色沿用内置调色板。
#[derive(Debug, Clone, Copy, Default)]
pub struct DeterministicStyleSheet;

impl StyleSheetProvider for DeterministicStyleSheet {
    fn derive(&self, brief: &ArtBrief) -> VisualStyleSheet {
        let genre = brief
            .genre
            .as_deref()
            .unwrap_or("")
            .to_lowercase();
        let palette = CoverPalette::from_index(brief.palette_index);

        // 题材 → (母题, 字体, 线宽, 密度, 圆角)。
        let (motif, typo, line_weight, density, corner_radius) = if contains_any(
            &genre,
            &["仙侠", "武侠", "玄幻", "山水", "landscape", "fantasy"],
        ) {
            (Motif::Landscape, Typography::serif(), 1.15, 0.62, 0.30)
        } else if contains_any(&genre, &["言情", "爱情", "romance", "古风", "闺阁"]) {
            (Motif::Floral, Typography::serif(), 0.95, 0.70, 0.55)
        } else if contains_any(&genre, &["悬疑", "推理", "惊悚", "crime", "thriller", "horror"]) {
            (Motif::Minimal, Typography::sans(), 1.30, 0.28, 0.05)
        } else if contains_any(&genre, &["诗词", "散文", "随笔", "poetry", "essay", "literary"]) {
            (Motif::Botanical, Typography::serif(), 0.85, 0.45, 0.40)
        } else if contains_any(&genre, &["商务", "经管", "科技", "business", "tech"]) {
            (Motif::Geometric, Typography::sans(), 1.10, 0.35, 0.10)
        } else {
            (Motif::Geometric, Typography::serif(), 1.0, 0.50, 0.25)
        };

        VisualStyleSheet {
            name: format!("deterministic/{motif:?}").to_lowercase(),
            palette,
            typography: typo,
            motif,
            line_weight,
            density,
            corner_radius,
        }
    }
}

/// 便捷函数：用确定性实现推导样式表。
pub fn style_sheet(brief: &ArtBrief) -> VisualStyleSheet {
    DeterministicStyleSheet.derive(brief)
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genre_maps_to_motif() {
        let cases = [
            ("仙侠", Motif::Landscape),
            ("言情", Motif::Floral),
            ("悬疑推理", Motif::Minimal),
            ("古典诗词", Motif::Botanical),
            ("商务经管", Motif::Geometric),
        ];
        for (genre, expect) in cases {
            let brief = ArtBrief::new("书", 0).with_genre(Some(genre.into()));
            assert_eq!(style_sheet(&brief).motif, expect, "genre={genre}");
        }
    }

    #[test]
    fn unknown_genre_defaults_geometric() {
        let brief = ArtBrief::new("书", 2);
        let sheet = style_sheet(&brief);
        assert_eq!(sheet.motif, Motif::Geometric);
        assert_eq!(sheet.palette.background, CoverPalette::from_index(2).background);
    }

    #[test]
    fn range_fields_in_bounds() {
        let sheet = style_sheet(&ArtBrief::new("书", 1));
        assert!(sheet.density >= 0.0 && sheet.density <= 1.0);
        assert!(sheet.line_weight > 0.0);
        assert!(sheet.corner_radius >= 0.0 && sheet.corner_radius <= 1.0);
    }

    #[test]
    fn deterministic_repeatable() {
        let brief = ArtBrief::new("山海经", 3).with_genre(Some("仙侠".into()));
        assert_eq!(style_sheet(&brief), style_sheet(&brief));
    }
}
