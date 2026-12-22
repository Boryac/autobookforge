//! EPUB 可达性（Accessibility）发现元数据：schema.org `accessMode` / `accessibilityFeature`
//! / `accessibilitySummary` / `accessibilityHazard` + `dcterms:conformsTo`。
//!
//! 让产出的 EPUB 真正携带 EPUB Accessibility 1.1 要求的发现元数据，供阅读系统与
//! 下游合规检测识别。默认按「可重排纯文本」建模。

use serde::{Deserialize, Serialize};

use crate::html::escape_html;

/// EPUB Accessibility 1.1 发现元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityMetadata {
    /// 访问模式（`textual` / `visual`）。
    pub access_modes: Vec<String>,
    /// 足以访问内容的模式（如 `textual`）。
    pub access_mode_sufficient: Vec<String>,
    /// 可达性特性（`structuralNavigation` / `tableOfContents` / `alternativeText` 等）。
    pub features: Vec<String>,
    /// 危险特征（无则 `none`）。
    pub hazards: Vec<String>,
    /// 摘要。
    pub summary: String,
    /// 经单独核验的符合性声明；默认发现元数据不构成符合性认证。
    pub conforms_to: Vec<String>,
}

impl Default for AccessibilityMetadata {
    fn default() -> Self {
        Self {
            access_modes: vec!["textual".into()],
            access_mode_sufficient: vec!["textual".into()],
            features: vec!["structuralNavigation".into(), "tableOfContents".into()],
            hazards: vec!["none".into()],
            summary: "本电子书为可重排纯文本内容，支持结构化导航与目录跳转。".into(),
            conforms_to: Vec::new(),
        }
    }
}

impl AccessibilityMetadata {
    /// 为一部书构造默认元数据。
    pub fn for_book(title: &str) -> Self {
        Self {
            summary: format!(
                "《{title}》为可重排纯文本电子书，支持结构化导航与目录跳转；不含音频、视频或动态交互内容。"
            ),
            ..Self::default()
        }
    }

    /// 是否包含某项特性。
    pub fn has_feature(&self, f: &str) -> bool {
        self.features.iter().any(|x| x == f)
    }

    /// 渲染为 OPF `<metadata>` 内的 XML 片段。
    pub fn to_opf_meta(&self) -> String {
        let mut out = String::new();
        for mode in &self.access_modes {
            out.push_str(&format!(
                "    <meta property=\"schema:accessMode\">{}</meta>\n",
                escape_html(mode)
            ));
        }
        for mode in &self.access_mode_sufficient {
            out.push_str(&format!(
                "    <meta property=\"schema:accessModeSufficient\">{}</meta>\n",
                escape_html(mode)
            ));
        }
        for f in &self.features {
            out.push_str(&format!(
                "    <meta property=\"schema:accessibilityFeature\">{}</meta>\n",
                escape_html(f)
            ));
        }
        for h in &self.hazards {
            out.push_str(&format!(
                "    <meta property=\"schema:accessibilityHazard\">{}</meta>\n",
                escape_html(h)
            ));
        }
        if !self.summary.trim().is_empty() {
            out.push_str(&format!(
                "    <meta property=\"schema:accessibilitySummary\">{}</meta>\n",
                escape_html(&self.summary)
            ));
        }
        for c in &self.conforms_to {
            out.push_str(&format!(
                "    <meta property=\"dcterms:conformsTo\">{}</meta>\n",
                escape_html(c)
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_discovery_metadata_does_not_claim_conformance() {
        for m in [
            AccessibilityMetadata::default(),
            AccessibilityMetadata::for_book("山海异闻"),
        ] {
            let xml = m.to_opf_meta();
            assert!(xml.contains("schema:accessMode"));
            assert!(xml.contains("schema:accessModeSufficient"));
            assert!(xml.contains("schema:accessibilityFeature"));
            assert!(xml.contains("schema:accessibilityHazard"));
            assert!(xml.contains("schema:accessibilitySummary"));
            assert!(xml.contains("structuralNavigation"));
            assert!(xml.contains("tableOfContents"));
            assert!(!xml.contains("dcterms:conformsTo"));
        }
    }

    #[test]
    fn escapes_summary() {
        let m = AccessibilityMetadata {
            summary: "<b>&".into(),
            ..AccessibilityMetadata::default()
        };
        let xml = m.to_opf_meta();
        assert!(xml.contains("&lt;b&gt;&amp;"));
    }
}
