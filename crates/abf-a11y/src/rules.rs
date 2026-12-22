//! 无障碍规则引擎：对一部书（可选其 EPUB 产物）逐条判定 WCAG 2.1 / EPUB A11y 1.1 / EAA。

use serde::{Deserialize, Serialize};

use abf_ir::Book;
use abf_layout::DesignTokens;

use crate::contrast::contrast_ratio;
use crate::probe::{book_heading_levels, EpubProbe};
use crate::standard::{ConformanceLevel, Standard};

/// 单条规则的判定状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleStatus {
    /// 通过。
    Pass,
    /// 不通过（阻断）。
    Fail,
    /// 警告（不阻断）。
    Warning,
    /// 需人工确认（无法自动判定）。
    Manual,
}

impl RuleStatus {
    /// 展示名。
    pub fn as_str(&self) -> &'static str {
        match self {
            RuleStatus::Pass => "pass",
            RuleStatus::Fail => "fail",
            RuleStatus::Warning => "warning",
            RuleStatus::Manual => "manual",
        }
    }
}

/// 一条规则判定结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// 稳定规则 id。
    pub rule_id: String,
    /// 对应标准条款（人类可读）。
    pub criterion: String,
    /// 适用标准。
    pub standards: Vec<Standard>,
    /// 目标等级。
    pub level: ConformanceLevel,
    /// 判定状态。
    pub status: RuleStatus,
    /// 说明。
    pub message: String,
    /// 证据（数值 / 计数 / 缺失项）。
    pub evidence: String,
    /// 定位。
    pub location: String,
}

/// 规则引擎输入。
#[derive(Debug, Clone)]
pub struct A11yInput {
    /// 书。
    pub book: Book,
    /// 设计令牌（用于对比度）。
    pub tokens: DesignTokens,
    /// 可选 EPUB 探针。
    pub epub: Option<EpubProbe>,
    /// 目标符合性等级。
    pub target: ConformanceLevel,
}

impl A11yInput {
    /// 由书 + 样式预设构造（自动采样对比度令牌）。
    pub fn new(book: Book, style_preset: &str) -> Self {
        Self {
            book,
            tokens: DesignTokens::from_preset(style_preset),
            epub: None,
            target: ConformanceLevel::AA,
        }
    }

    /// 附带 EPUB 探针。
    pub fn with_epub(mut self, epub: EpubProbe) -> Self {
        self.epub = Some(epub);
        self
    }

    /// 设置目标等级。
    pub fn with_target(mut self, target: ConformanceLevel) -> Self {
        self.target = target;
        self
    }
}

#[allow(clippy::too_many_arguments)]
fn mk(
    rule_id: &str,
    criterion: &str,
    standards: &[Standard],
    level: ConformanceLevel,
    status: RuleStatus,
    message: impl Into<String>,
    evidence: impl Into<String>,
    location: impl Into<String>,
) -> Finding {
    Finding {
        rule_id: rule_id.into(),
        criterion: criterion.into(),
        standards: standards.to_vec(),
        level,
        status,
        message: message.into(),
        evidence: evidence.into(),
        location: location.into(),
    }
}

/// 判定标题层级是否出现跳跃。
fn heading_has_skip(levels: &[u8]) -> Option<(u8, u8)> {
    let mut prev = 0u8;
    for &l in levels {
        if prev != 0 && l > prev + 1 {
            return Some((prev, l));
        }
        prev = l;
    }
    None
}

/// 运行全部规则。
pub fn evaluate(input: &A11yInput) -> Vec<Finding> {
    let level = input.target;
    let mut out = Vec::new();

    // WCAG 1.4.3 对比度：真实计算。
    let (fg, bg) = (&input.tokens.color_text, &input.tokens.color_bg);
    let ratio = contrast_ratio(fg, bg);
    match ratio {
        Some(r) if r >= 4.5 => out.push(mk(
            "contrast-minimum",
            "WCAG 1.4.3 Contrast (Minimum)",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Pass,
            "正文前景与背景对比度达到 AA 阈值 4.5:1",
            format!("{fg} on {bg} = {r:.2}:1"),
            "tokens.color_text/color_bg",
        )),
        Some(r) => out.push(mk(
            "contrast-minimum",
            "WCAG 1.4.3 Contrast (Minimum)",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Fail,
            "正文对比度低于 AA 阈值 4.5:1",
            format!("{fg} on {bg} = {r:.2}:1 < 4.5:1"),
            "tokens.color_text/color_bg",
        )),
        None => out.push(mk(
            "contrast-minimum",
            "WCAG 1.4.3 Contrast (Minimum)",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Manual,
            "令牌颜色非十六进制，无法自动计算对比度",
            format!("{fg} / {bg}"),
            "tokens.color_text/color_bg",
        )),
    }

    // WCAG 1.3.1 标题层级。
    let levels = match &input.epub {
        Some(p) if !p.heading_levels.is_empty() => p.heading_levels.clone(),
        _ => book_heading_levels(&input.book),
    };
    match heading_has_skip(&levels) {
        Some((a, b)) => out.push(mk(
            "heading-order",
            "WCAG 1.3.1 Info and Relationships",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Fail,
            "标题层级出现跳跃，破坏信息结构",
            format!("{a} → {b}"),
            "book headings",
        )),
        None if levels.is_empty() => out.push(mk(
            "heading-order",
            "WCAG 1.3.1 Info and Relationships",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Warning,
            "未检测到标题，结构性导航可能不足",
            "no headings",
            "book headings",
        )),
        None => out.push(mk(
            "heading-order",
            "WCAG 1.3.1 Info and Relationships",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Pass,
            "标题层级连续，无跳跃",
            format!("{} headings", levels.len()),
            "book headings",
        )),
    }

    // WCAG 1.1.1 非文本内容。
    match &input.epub {
        Some(p) if p.images_without_alt == 0 => out.push(mk(
            "non-text-content",
            "WCAG 1.1.1 Non-text Content",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Pass,
            "所有图片均提供替代文本",
            format!("{} images, 0 missing alt", p.image_count),
            "EPUB images",
        )),
        Some(p) => out.push(mk(
            "non-text-content",
            "WCAG 1.1.1 Non-text Content",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Fail,
            "存在缺少 alt 的图片",
            format!("{} images, {} missing alt", p.image_count, p.images_without_alt),
            "EPUB images",
        )),
        None => out.push(mk(
            "non-text-content",
            "WCAG 1.1.1 Non-text Content",
            &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
            level,
            RuleStatus::Manual,
            "未提供 EPUB 产物，无法核验图片替代文本",
            "no epub",
            "EPUB images",
        )),
    }

    // WCAG 2.4.2 页面标题。
    let titles_ok = match &input.epub {
        Some(p) => p.all_titles_present,
        None => input.book.chapters.iter().all(|c| !c.title.trim().is_empty()),
    };
    out.push(mk(
        "page-titled",
        "WCAG 2.4.2 Page Titled",
        &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
        level,
        if titles_ok { RuleStatus::Pass } else { RuleStatus::Fail },
        if titles_ok { "各章节均有标题" } else { "存在缺少 <title> 的章节文档" },
        format!("chapters={}", input.book.chapters.len()),
        "EPUB xhtml <title>",
    ));

    // WCAG 3.1.1 页面语言。
    let book_lang_ok = input
        .book
        .meta
        .language
        .as_deref()
        .map(|l| !l.trim().is_empty())
        .unwrap_or(false);
    let epub_lang_ok = input
        .epub
        .as_ref()
        .map(|p| p.language.as_deref().map(|l| !l.trim().is_empty()).unwrap_or(false))
        .unwrap_or(true);
    let lang_ok = book_lang_ok && epub_lang_ok;
    out.push(mk(
        "language-of-page",
        "WCAG 3.1.1 Language of Page",
        &[Standard::Wcag21, Standard::Eaa, Standard::EpubA11y11],
        level,
        if lang_ok { RuleStatus::Pass } else { RuleStatus::Fail },
        if lang_ok { "已声明页面语言" } else { "缺少页面语言（dc:language / meta.language）" },
        format!(
            "book={:?} epub={:?}",
            input.book.meta.language,
            input.epub.as_ref().and_then(|p| p.language.clone())
        ),
        "OPF dc:language",
    ));

    // EPUB A11y 1.1 阅读顺序 / 导航。
    match &input.epub {
        Some(p) => {
            let ok = p.spine_len == input.book.chapters.len() && p.nav_present;
            out.push(mk(
                "reading-order-nav",
                "EPUB A11y 1.1 Reading Order & Navigation",
                &[Standard::EpubA11y11, Standard::Eaa, Standard::Wcag21],
                level,
                if ok { RuleStatus::Pass } else { RuleStatus::Fail },
                if ok { "spine 顺序完整且含 Navigation Document" } else { "spine 与章节数不一致或缺少导航文档" },
                format!(
                    "spine={} chapters={} nav={}",
                    p.spine_len,
                    input.book.chapters.len(),
                    p.nav_present
                ),
                "OPF spine / nav.xhtml",
            ));
        }
        None => out.push(mk(
            "reading-order-nav",
            "EPUB A11y 1.1 Reading Order & Navigation",
            &[Standard::EpubA11y11, Standard::Eaa, Standard::Wcag21],
            level,
            RuleStatus::Manual,
            "未提供 EPUB 产物，无法核验阅读顺序与导航",
            "no epub",
            "OPF spine / nav.xhtml",
        )),
    }

    // EPUB A11y 1.1 发现元数据。
    match &input.epub {
        Some(p) if p.missing_meta.is_empty() => out.push(mk(
            "discovery-metadata",
            "EPUB A11y 1.1 Discovery Metadata",
            &[Standard::EpubA11y11, Standard::Eaa],
            level,
            RuleStatus::Pass,
            "已找到此探针检查的 schema.org 发现元数据；不验证符合性声明",
            p.accessibility_meta.join(", "),
            "OPF metadata",
        )),
        Some(p) => out.push(mk(
            "discovery-metadata",
            "EPUB A11y 1.1 Discovery Metadata",
            &[Standard::EpubA11y11, Standard::Eaa],
            level,
            RuleStatus::Fail,
            "缺少此探针检查的 EPUB Accessibility 发现元数据",
            format!("missing: {}", p.missing_meta.join(", ")),
            "OPF metadata",
        )),
        None => out.push(mk(
            "discovery-metadata",
            "EPUB A11y 1.1 Discovery Metadata",
            &[Standard::EpubA11y11, Standard::Eaa],
            level,
            RuleStatus::Manual,
            "未提供 EPUB 产物，无法核验发现元数据",
            "no epub",
            "OPF metadata",
        )),
    }

    // WCAG 3.1.2 局部语言（无法自动判定）。
    out.push(mk(
        "language-of-parts",
        "WCAG 3.1.2 Language of Parts",
        &[Standard::Wcag21],
        level,
        RuleStatus::Manual,
        "多语言片段语言标注需人工抽检",
        "n/a",
        "content",
    ));

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn book() -> Book {
        let mut b = Book::new(BookMeta {
            title: "测试书".into(),
            author: Some("甲".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![Block::heading(1, "第一章"), Block::paragraph("正文。")];
        b.push(ch);
        b
    }

    #[test]
    fn simple_preset_passes_contrast() {
        let input = A11yInput::new(book(), "simple");
        let findings = evaluate(&input);
        let c = findings.iter().find(|f| f.rule_id == "contrast-minimum").unwrap();
        assert_eq!(c.status, RuleStatus::Pass);
    }

    #[test]
    fn heading_skip_detected() {
        let mut b = book();
        b.chapters[0].blocks = vec![
            Block::heading(1, "A"),
            Block::heading(3, "C"),
        ];
        let findings = evaluate(&A11yInput::new(b, "simple"));
        let h = findings.iter().find(|f| f.rule_id == "heading-order").unwrap();
        assert_eq!(h.status, RuleStatus::Fail);
    }

    #[test]
    fn missing_language_fails() {
        let mut b = book();
        b.meta.language = None;
        let findings = evaluate(&A11yInput::new(b, "simple"));
        let l = findings.iter().find(|f| f.rule_id == "language-of-page").unwrap();
        assert_eq!(l.status, RuleStatus::Fail);
    }
}
