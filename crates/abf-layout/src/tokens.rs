//! Design Tokens：确定性、可序列化的设计令牌。

use serde::{Deserialize, Serialize};

/// 设计令牌（字体 / 字号 / 行高 / 配色 / 间距）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignTokens {
    pub font_serif: String,
    pub font_sans: String,
    pub font_mono: String,
    pub base_font_size: u16,
    pub line_height: f32,
    pub size_small: u16,
    pub size_large: u16,
    pub size_h1: u16,
    pub size_h2: u16,
    pub color_text: String,
    pub color_muted: String,
    pub color_bg: String,
    pub color_accent: String,
    pub paragraph_indent_em: f32,
    pub paragraph_spacing_em: f32,
}

impl DesignTokens {
    /// 内置预设对应的令牌；未知预设回退到 `simple`。
    pub fn from_preset(preset: &str) -> Self {
        match preset {
            "literary" => Self {
                font_serif: "'Source Han Serif SC','Noto Serif SC',serif".into(),
                font_sans: "'Source Han Sans SC','Noto Sans SC',sans-serif".into(),
                font_mono: "'JetBrains Mono',monospace".into(),
                base_font_size: 17,
                line_height: 1.9,
                size_small: 14,
                size_large: 19,
                size_h1: 26,
                size_h2: 21,
                color_text: "#33302b".into(),
                color_muted: "#8a8378".into(),
                color_bg: "#fbf9f4".into(),
                color_accent: "#8c5a3c".into(),
                paragraph_indent_em: 2.0,
                paragraph_spacing_em: 0.4,
            },
            "business" => Self {
                font_serif: "'Source Han Sans SC','Noto Sans SC',sans-serif".into(),
                font_sans: "'Source Han Sans SC','Noto Sans SC',sans-serif".into(),
                font_mono: "'JetBrains Mono',monospace".into(),
                base_font_size: 16,
                line_height: 1.7,
                size_small: 13,
                size_large: 18,
                size_h1: 24,
                size_h2: 20,
                color_text: "#1f2933".into(),
                color_muted: "#6b7280".into(),
                color_bg: "#ffffff".into(),
                color_accent: "#1f4e79".into(),
                paragraph_indent_em: 0.0,
                paragraph_spacing_em: 0.8,
            },
            "classic" => Self {
                font_serif: "'Source Han Serif SC','Noto Serif SC',serif".into(),
                font_sans: "'Source Han Serif SC',serif".into(),
                font_mono: "'JetBrains Mono',monospace".into(),
                base_font_size: 18,
                line_height: 2.0,
                size_small: 15,
                size_large: 20,
                size_h1: 28,
                size_h2: 22,
                color_text: "#3b3226".into(),
                color_muted: "#8b7d68".into(),
                color_bg: "#f6f0e4".into(),
                color_accent: "#6b4f2a".into(),
                paragraph_indent_em: 2.0,
                paragraph_spacing_em: 0.2,
            },
            // simple / 未知
            _ => Self {
                font_serif: "'Source Han Serif SC','Noto Serif SC',serif".into(),
                font_sans: "'Source Han Sans SC','Noto Sans SC',sans-serif".into(),
                font_mono: "'JetBrains Mono',monospace".into(),
                base_font_size: 16,
                line_height: 1.8,
                size_small: 13,
                size_large: 18,
                size_h1: 24,
                size_h2: 20,
                color_text: "#222222".into(),
                color_muted: "#767676".into(),
                color_bg: "#ffffff".into(),
                color_accent: "#555555".into(),
                paragraph_indent_em: 2.0,
                paragraph_spacing_em: 0.5,
            },
        }
    }

    /// 默认令牌（simple 预设）。
    pub fn default_simple() -> Self {
        Self::from_preset("simple")
    }

    /// 生成 `:root` 上的 CSS 变量声明（不含选择器）。
    pub fn css_variables(&self) -> String {
        let mut vars = Vec::new();
        vars.push(format!("--abf-font-serif: {};", self.font_serif));
        vars.push(format!("--abf-font-sans: {};", self.font_sans));
        vars.push(format!("--abf-font-mono: {};", self.font_mono));
        vars.push(format!("--abf-base-size: {}px;", self.base_font_size));
        vars.push(format!("--abf-line-height: {};", self.line_height));
        vars.push(format!("--abf-size-small: {}px;", self.size_small));
        vars.push(format!("--abf-size-large: {}px;", self.size_large));
        vars.push(format!("--abf-size-h1: {}px;", self.size_h1));
        vars.push(format!("--abf-size-h2: {}px;", self.size_h2));
        vars.push(format!("--abf-color-text: {};", self.color_text));
        vars.push(format!("--abf-color-muted: {};", self.color_muted));
        vars.push(format!("--abf-color-bg: {};", self.color_bg));
        vars.push(format!("--abf-color-accent: {};", self.color_accent));
        vars.push(format!("--abf-indent: {}em;", self.paragraph_indent_em));
        vars.push(format!("--abf-para-space: {}em;", self.paragraph_spacing_em));
        vars.join("\n  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_muted_foreground_meets_minimum_text_contrast() {
        fn luminance(hex: &str) -> f64 {
            let channels: Vec<_> = (1..hex.len()).step_by(2).map(|i| {
                let c = f64::from(u8::from_str_radix(&hex[i..i+2], 16).unwrap()) / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            }).collect();
            channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722
        }
        let spec = DesignTokens::default_simple();
        let (a, b) = (luminance(&spec.color_bg), luminance(&spec.color_muted));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(ratio >= 4.5, "default muted text contrast {ratio:.2}:1");
    }

    #[test]
    fn presets_differ() {
        let a = DesignTokens::from_preset("simple");
        let b = DesignTokens::from_preset("classic");
        assert_ne!(a.base_font_size, b.base_font_size);
        assert_ne!(a.color_bg, b.color_bg);
    }

    #[test]
    fn unknown_falls_back() {
        let a = DesignTokens::from_preset("nope");
        let b = DesignTokens::default_simple();
        assert_eq!(a, b);
    }

    #[test]
    fn css_variables_contain_size_and_color() {
        let t = DesignTokens::from_preset("literary");
        let css = t.css_variables();
        assert!(css.contains("--abf-base-size: 17px;"));
        assert!(css.contains("--abf-color-bg:"));
    }
}
