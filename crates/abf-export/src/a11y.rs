//! 无障碍合规报告（EAA / WCAG 2.1）：确定性规则引擎 + 对比度计算 + 可归档 Markdown。
//!
//! 检查范围：文档语言、书名、标题层级、章节结构、对比度（正文 / 弱化文字 / 强调色
//! 对底色）、字号与行距、目录导航。产物为 [`A11yReport`]，可渲染为归档 Markdown。

use abf_ir::{BlockKind, Book};
use abf_layout::DesignTokens;
use serde::{Deserialize, Serialize};

/// 单组配色的对比度结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastPair {
    /// 配色用途（正文 / 弱化文字 / 强调色）。
    pub label: String,
    pub fg: String,
    pub bg: String,
    /// WCAG 对比度（1.0–21.0）。
    pub ratio: f32,
    /// 达标级别：AAA / AA / AA Large / Fail。
    pub level: String,
}

/// 单条无障碍检查结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yCheck {
    pub id: String,
    pub label: String,
    /// pass / warn / fail。
    pub status: String,
    pub detail: String,
}

/// 无障碍合规报告。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yReport {
    /// 合规标准名。
    pub standard: String,
    pub checks: Vec<A11yCheck>,
    pub contrast: Vec<ContrastPair>,
    pub passed: usize,
    pub warnings: usize,
    pub failures: usize,
    /// 自动规则无阻断项；不是法律或人工合规认证（warn 仍需复核）。
    pub compliant: bool,
}

/// 解析 `#rgb` / `#rrggbb` 为 (r, g, b)。
fn parse_hex(color: &str) -> Option<(u8, u8, u8)> {
    let h = color.trim();
    let h = h.strip_prefix('#').unwrap_or(h);
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let expand = |c: char| -> Option<u8> { c.to_digit(16).map(|v| (v * 17) as u8) };
    match h.len() {
        3 => {
            let mut it = h.chars();
            Some((expand(it.next()?)?, expand(it.next()?)?, expand(it.next()?)?))
        }
        6 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

/// WCAG 相对亮度。
fn luminance(rgb: (u8, u8, u8)) -> f32 {
    let ch = |v: u8| -> f32 {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(rgb.0) + 0.7152 * ch(rgb.1) + 0.0722 * ch(rgb.2)
}

/// 两个十六进制颜色的 WCAG 对比度；任一颜色无法解析时返回 `None`。
pub fn contrast_ratio(fg: &str, bg: &str) -> Option<f32> {
    let a = luminance(parse_hex(fg)?);
    let b = luminance(parse_hex(bg)?);
    let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
    Some((hi + 0.05) / (lo + 0.05))
}

fn level_of(ratio: f32) -> &'static str {
    if ratio >= 7.0 {
        "AAA"
    } else if ratio >= 4.5 {
        "AA"
    } else if ratio >= 3.0 {
        "AA Large"
    } else {
        "Fail"
    }
}

fn check(id: &str, label: &str, status: &str, detail: impl Into<String>) -> A11yCheck {
    A11yCheck {
        id: id.into(),
        label: label.into(),
        status: status.into(),
        detail: detail.into(),
    }
}

/// 生成无障碍合规报告。
pub fn accessibility_report(book: &Book, tokens: &DesignTokens, lang: &str) -> A11yReport {
    let mut checks = Vec::new();

    if !lang.trim().is_empty() {
        checks.push(check("doc.lang", "文档语言", "pass", format!("已声明语言 {lang}")));
    } else {
        checks.push(check("doc.lang", "文档语言", "fail", "未声明文档语言（html/@lang）"));
    }

    if !book.meta.title.trim().is_empty() {
        checks.push(check("doc.title", "书名 / 文档标题", "pass", format!("《{}》", book.meta.title)));
    } else {
        checks.push(check("doc.title", "书名 / 文档标题", "fail", "缺少书名，阅读器无法正确播报文档标题"));
    }

    if book.chapters.is_empty() {
        checks.push(check("structure.chapters", "章节结构", "fail", "书稿没有章节"));
    } else {
        checks.push(check(
            "structure.chapters",
            "章节结构",
            "pass",
            format!("{} 章 / {} 块", book.chapters.len(), book.total_blocks()),
        ));
    }

    // 标题层级：不跳级（首次出现允许 h1/h2），且至少有一个标题。
    let mut prev_level: u8 = 0;
    let mut bad_jump: Option<(u8, u8)> = None;
    let mut headings = 0usize;
    for ch in &book.chapters {
        for b in &ch.blocks {
            if let BlockKind::Heading { level } = b.kind {
                headings += 1;
                if prev_level > 0 && level > prev_level.saturating_add(1) {
                    bad_jump = Some((prev_level, level));
                }
                prev_level = level;
            }
        }
    }
    if headings == 0 {
        checks.push(check("structure.headings", "标题层级", "warn", "未检测到标题块"));
    } else if let Some((from, to)) = bad_jump {
        checks.push(check(
            "structure.headings",
            "标题层级",
            "warn",
            format!("标题层级存在跳级（h{from} → h{to}）"),
        ));
    } else {
        checks.push(check("structure.headings", "标题层级", "pass", format!("{headings} 个标题，层级连续")));
    }

    checks.push(check(
        "navigation.toc",
        "导航目录",
        if book.chapters.is_empty() { "fail" } else { "warn" },
        if book.chapters.is_empty() {
            "无正文可加入导航目录"
        } else {
            "仅检查了原稿结构；请核验实际 EPUB 的目录与跳转目标。"
        },
    ));
    checks.push(check(
        "navigation.landmarks",
        "阅读地标",
        if book.chapters.is_empty() { "fail" } else { "warn" },
        if book.chapters.is_empty() {
            "没有正文起点"
        } else {
            "仅检查了原稿结构；请核验实际 EPUB 的阅读地标及其目标。"
        },
    ));
    checks.push(check(
        "structure.reading_order",
        "阅读顺序",
        if book.chapters.is_empty() { "fail" } else { "warn" },
        "导出器保留书稿章节与段落顺序；请用辅助技术核对最终阅读顺序",
    ));
    checks.push(check(
        "media.images",
        "图片替代文本",
        "warn",
        "Book IR 不含图片节点；封面和外部图像的替代文本需对最终出版物人工验收",
    ));

    // 字号与行距。
    if tokens.base_font_size >= 12 && tokens.line_height >= 1.5 {
        checks.push(check(
            "type.readability",
            "字号与行距",
            "pass",
            format!("基准字号 {}px / 行高 {}，满足可读性建议", tokens.base_font_size, tokens.line_height),
        ));
    } else {
        checks.push(check(
            "type.readability",
            "字号与行距",
            "warn",
            format!(
                "基准字号 {}px / 行高 {}，建议 ≥12px 且行高 ≥1.5",
                tokens.base_font_size, tokens.line_height
            ),
        ));
    }

    // 对比度：正文 / 弱化文字 / 强调色 对底色。
    let mut contrast = Vec::new();
    for (label, fg, required) in [
        ("正文", &tokens.color_text, 4.5f32),
        ("弱化文字", &tokens.color_muted, 4.5),
        ("强调色", &tokens.color_accent, 4.5),
    ] {
        if let Some(ratio) = contrast_ratio(fg, &tokens.color_bg) {
            contrast.push(ContrastPair {
                label: label.into(),
                fg: fg.clone(),
                bg: tokens.color_bg.clone(),
                ratio,
                level: level_of(ratio).into(),
            });
            let id = match label {
                "正文" => "color.text",
                "弱化文字" => "color.muted",
                _ => "color.accent",
            };
            let status = if ratio >= required {
                "pass"
            } else {
                "fail"
            };
            checks.push(check(
                id,
                &format!("对比度 · {label}"),
                status,
                format!("{fg} 对 {} 的对比度为 {ratio:.2}:1（要求 ≥{required}）", tokens.color_bg),
            ));
        } else {
            checks.push(check(
                "color.parse",
                &format!("对比度 · {label}"),
                "fail",
                format!("颜色值 {fg} / {} 无法解析为十六进制，不能确认达标", tokens.color_bg),
            ));
        }
    }

    let passed = checks.iter().filter(|c| c.status == "pass").count();
    let warnings = checks.iter().filter(|c| c.status == "warn").count();
    let failures = checks.iter().filter(|c| c.status == "fail").count();
    A11yReport {
        standard: "EAA (EU 2019/882) / WCAG 2.1 AA".into(),
        checks,
        contrast,
        passed,
        warnings,
        failures,
        compliant: failures == 0,
    }
}

/// 渲染为可归档的 Markdown 合规声明。
pub fn render_a11y_markdown(book_title: &str, report: &A11yReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# 无障碍合规报告 · {book_title}\n\n"));
    out.push_str(&format!("- 标准：{}\n", report.standard));
    out.push_str(&format!(
        "- 结论：{}\n",
        if report.compliant {
            "自动检查无阻断项（仍需人工验收）"
        } else {
            "未通过（存在阻断项）"
        }
    ));
    out.push_str(&format!(
        "- 统计：{} 通过 / {} 改进项 / {} 阻断项\n\n",
        report.passed, report.warnings, report.failures
    ));
    out.push_str("## 检查项\n\n| 编号 | 检查项 | 状态 | 说明 |\n| --- | --- | --- | --- |\n");
    for c in &report.checks {
        let status = match c.status.as_str() {
            "pass" => "通过",
            "warn" => "改进",
            _ => "阻断",
        };
        out.push_str(&format!("| `{}` | {} | {} | {} |\n", c.id, c.label, status, c.detail));
    }
    if !report.contrast.is_empty() {
        out.push_str("\n## 配色对比度（WCAG 2.1）\n\n| 用途 | 前景 | 背景 | 对比度 | 级别 |\n| --- | --- | --- | --- | --- |\n");
        for p in &report.contrast {
            out.push_str(&format!(
                "| {} | `{}` | `{}` | {:.2}:1 | {} |\n",
                p.label, p.fg, p.bg, p.ratio, p.level
            ));
        }
    }
    out.push_str("\n> 本报告仅涵盖自动规则，不证明符合 EAA 或 WCAG 的全部要求。发布前须对最终产物进行人工及辅助技术验收。\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    fn sample() -> Book {
        let mut b = Book::new(BookMeta {
            title: "无障碍测试".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("c0", "第一章");
        ch.push(abf_ir::Block::heading(2, "第一章"));
        ch.push(abf_ir::Block::paragraph("正文。"));
        b.push(ch);
        b
    }

    #[test]
    fn contrast_ratio_matches_wcag_baselines() {
        assert!((contrast_ratio("#000000", "#FFFFFF").unwrap() - 21.0).abs() < 0.05);
        assert!((contrast_ratio("#FFFFFF", "#FFFFFF").unwrap() - 1.0).abs() < 0.01);
        // #767676 on white 约 4.54 → AA
        let r = contrast_ratio("#767676", "#ffffff").unwrap();
        assert!((4.5..7.0).contains(&r));
        assert_eq!(level_of(r), "AA");
        assert!(contrast_ratio("rgb(0,0,0)", "#fff").is_none());
        assert_eq!(parse_hex("#abc"), Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(contrast_ratio("f０ab", "#fff"), None);
        assert_eq!(contrast_ratio("##abc", "#fff"), None);
    }

    #[test]
    fn report_for_aa_tokens_has_no_automated_blockers() {
        let book = sample();
        let mut tokens = DesignTokens::from_preset("simple");
        tokens.color_muted = "#767676".into();
        let report = accessibility_report(&book, &tokens, "zh-CN");
        assert_eq!(report.failures, 0, "检查项：{:?}", report.checks);
        assert!(report.compliant);
        assert!(report.contrast.iter().any(|p| p.label == "正文"));
        let md = render_a11y_markdown(&book.meta.title, &report);
        assert!(md.contains("无障碍合规报告"));
        assert!(md.contains("WCAG 2.1"));
        assert!(md.contains("color.text"));
    }

    #[test]
    fn ordinary_text_below_aa_blocks_and_placeholder_checks_are_not_passes() {
        let mut tokens = DesignTokens::from_preset("simple");
        tokens.color_text = "#777777".into();
        let report = accessibility_report(&sample(), &tokens, "zh-CN");
        assert!(report.checks.iter().any(|c| c.id == "color.text" && c.status == "fail"));
        assert!(report.checks.iter().any(|c| c.id == "media.images" && c.status == "warn"));
        assert!(!report.compliant);
        assert!(render_a11y_markdown("样书", &report).contains("不证明符合 EAA"));
    }

    #[test]
    fn source_only_report_does_not_pass_uninspected_artifact_navigation() {
        let book = sample();
        let mut tokens = DesignTokens::from_preset("simple");
        tokens.color_muted = "#767676".into();
        let report = accessibility_report(&book, &tokens, "zh-CN");
        let md = render_a11y_markdown(&book.meta.title, &report);

        for id in ["navigation.toc", "navigation.landmarks"] {
            let row = report.checks.iter().find(|check| check.id == id).unwrap();
            assert_eq!(row.status, "warn");
            assert!(row.detail.contains("EPUB"));
            assert!(md.lines().any(|line| line.contains(id) && line.contains("改进")));
        }
        assert_eq!(report.warnings, report.checks.iter().filter(|c| c.status == "warn").count());
        assert_eq!(report.failures, 0);
        assert!(report.compliant);
    }

    #[test]
    fn empty_book_has_no_navigation_or_landmarks() {
        let report = accessibility_report(&Book::default(), &DesignTokens::from_preset("simple"), "zh-CN");
        assert!(report.checks.iter().any(|c| c.id == "navigation.toc" && c.status == "fail"));
        assert!(report.checks.iter().any(|c| c.id == "navigation.landmarks" && c.status == "fail"));
    }

    #[test]
    fn missing_language_and_low_contrast_are_flagged() {
        let mut book = sample();
        book.meta.language = None;
        let mut tokens = DesignTokens::from_preset("simple");
        tokens.color_text = "#DDDDDD".into();
        tokens.color_bg = "#FFFFFF".into();
        let report = accessibility_report(&book, &tokens, "zh-CN");
        // language 字段缺失但传入 lang 时仍以显式 lang 为准 → 这里改传空串模拟缺失。
        assert!(report.checks.iter().any(|c| c.id == "doc.lang"));
        let report2 = accessibility_report(&book, &tokens, "");
        assert!(report2.checks.iter().any(|c| c.id == "doc.lang" && c.status == "fail"));
        assert!(report2.checks.iter().any(|c| c.id == "color.text" && c.status == "fail"));
        assert!(!report2.compliant);
    }
}
