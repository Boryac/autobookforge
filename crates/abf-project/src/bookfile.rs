//! Bookfile.toml schema、解析与校验。

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use abf_layout::{Category, TemplateDef};

use crate::ProjectError;

/// 默认工程文件名。
pub const DEFAULT_BOOKFILE: &str = "Bookfile.toml";

/// Bookfile 根结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookfile {
    /// 书籍元信息（必填段）。
    pub book: BookSection,
    /// 排版样式（可选段，缺省使用默认值）。
    #[serde(default)]
    pub style: StyleSection,
    /// 资源引用（可选段）。
    #[serde(default)]
    pub assets: AssetsSection,
    /// 布局设置（可选段）。
    #[serde(default)]
    pub layout: LayoutSection,
    /// 视觉 / 封面设置（可选段）。
    #[serde(default)]
    pub visual: VisualSection,
    /// 导出设置（可选段）。
    #[serde(default)]
    pub export: ExportSection,
    /// 精校设置（可选段）。
    #[serde(default)]
    pub proofread: ProofreadSection,
    /// 章节清单（可空）。
    #[serde(default)]
    pub chapters: Vec<ChapterEntry>,
}

/// `[book]` 段：书籍元信息。扩展字段为可选，写入 EPUB OPF 并驱动版权页生成。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookSection {
    /// 书名（必填，不可为空）。
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// 副标题。
    #[serde(default)]
    pub subtitle: Option<String>,
    /// 出版社。
    #[serde(default)]
    pub publisher: Option<String>,
    /// ISBN（原样写入 dc:identifier，不校验校验位）。
    #[serde(default)]
    pub isbn: Option<String>,
    /// 出版日期（如 2026-01）。
    #[serde(default)]
    pub publish_date: Option<String>,
    /// 版权声明。
    #[serde(default)]
    pub rights: Option<String>,
    /// 主题分类（dc:subject）。
    #[serde(default)]
    pub subject: Option<String>,
    /// 丛书名（EPUB belongs-to-collection）。
    #[serde(default)]
    pub series_name: Option<String>,
    /// 丛书序号。
    #[serde(default)]
    pub series_index: Option<String>,
}

/// 排版预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StylePreset {
    /// 简约。
    #[default]
    Simple,
    /// 文艺。
    Literary,
    /// 商务。
    Business,
    /// 古籍。
    Classic,
}

/// `[style]` 段：排版样式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleSection {
    /// 排版预设。
    #[serde(default)]
    pub preset: StylePreset,
    /// 基准字号（pt），必须大于 0。
    #[serde(default = "default_font_size")]
    pub base_font_size: u16,
    /// 内容品类（叠加品类模板包：令牌覆盖与专属块样式），默认 `novel`。
    #[serde(default)]
    pub category: Category,
    /// 精排模板 id（PRD §4 的 40 套模板之一，如 `penguin-minimal`、`textbook-exercises`）；
    /// 缺省时使用品类默认模板包。模板优先于 `category`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// 是否生成扉页；缺省沿用品类模板的默认值（诗集 / 童书为开）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_page: Option<bool>,
}

fn default_font_size() -> u16 {
    16
}

impl Default for StyleSection {
    fn default() -> Self {
        Self {
            preset: StylePreset::default(),
            base_font_size: default_font_size(),
            category: Category::default(),
            template: None,
            title_page: None,
        }
    }
}

/// `[assets]` 段：资源引用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AssetsSection {
    /// 封面图相对路径。
    #[serde(default)]
    pub cover: Option<String>,
    /// 字体文件相对路径列表。
    #[serde(default)]
    pub fonts: Vec<String>,
    /// BibTeX 文献库相对路径（存在时替换正文 `[@key]` 引用并在书末生成参考文献章）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bibliography: Option<String>,
}

/// `[layout]` 段：布局设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LayoutSection {
    /// 竖排。
    #[serde(default)]
    pub vertical: bool,
    /// 启用注音（ruby）。
    #[serde(default = "default_true")]
    pub enable_ruby: bool,
    /// 启用双语对照。
    #[serde(default)]
    pub enable_bilingual: bool,
}

fn default_true() -> bool {
    true
}

/// `[visual]` 段：视觉 / 封面 / 美术指导设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualSection {
    #[serde(default = "default_cover_w")]
    pub width: u32,
    #[serde(default = "default_cover_h")]
    pub height: u32,
    /// 配色索引（0..=5）。
    #[serde(default)]
    pub palette: usize,
    /// 纹样：geo / shanshui / rough。
    #[serde(default = "default_pattern")]
    pub pattern: String,
    /// 美术指导题材提示（如「仙侠 / 言情 / 悬疑」），驱动 Visual Style Sheet。
    #[serde(default)]
    pub art_direction: Option<String>,
    /// 视觉成本档位：L0 / L1 / L2。
    #[serde(default = "default_cost_tier")]
    pub cost_tier: String,
    /// 是否商用（商用强制排除 CC BY-NC 资产）。
    #[serde(default)]
    pub commercial: bool,
    /// 是否允许 CC BY-NC 资产（商用语境下恒被忽略）。
    #[serde(default)]
    pub allow_noncommercial: bool,
    /// 是否随构建输出全套视觉外壳资产（卷首 / 章头 / 分隔 / 尾花）。
    #[serde(default = "default_true")]
    pub emit_artwork: bool,
}

fn default_cover_w() -> u32 {
    1600
}
fn default_cover_h() -> u32 {
    2560
}
fn default_pattern() -> String {
    "geo".to_string()
}
fn default_cost_tier() -> String {
    "L0".to_string()
}

impl Default for VisualSection {
    fn default() -> Self {
        Self {
            width: default_cover_w(),
            height: default_cover_h(),
            palette: 0,
            pattern: default_pattern(),
            art_direction: None,
            cost_tier: default_cost_tier(),
            commercial: false,
            allow_noncommercial: false,
            emit_artwork: true,
        }
    }
}

/// `[export]` 段：导出设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSection {
    /// 导出格式清单：epub / pdf。
    #[serde(default = "default_formats")]
    pub formats: Vec<String>,
    /// 是否注入排印 CSS 约束。
    #[serde(default = "default_true")]
    pub inject_typography: bool,
    /// 是否生成标准版权页（EPUB 正文末尾）。
    #[serde(default)]
    pub colophon: bool,
    /// 发行渠道预设：kdp / apple-books / wechat-read / jd-read / dangdang / publisher。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// 试读样章：仅导出前 N 章并追加试读尾页（`None` = 完整导出）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_chapters: Option<usize>,
}

fn default_formats() -> Vec<String> {
    vec!["epub".to_string()]
}

impl Default for ExportSection {
    fn default() -> Self {
        Self {
            formats: default_formats(),
            inject_typography: true,
            colophon: false,
            channel: None,
            sample_chapters: None,
        }
    }
}

/// `[[chapters]]` 数组元素：一个章节来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterEntry {
    /// 章节源文件（相对路径，必填非空）。
    pub source: String,
    /// 章节标题（可选，缺省可由 ingest 推导）。
    #[serde(default)]
    pub title: Option<String>,
}

/// `[proofread]` 段：四层漏斗精校设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofreadSection {
    /// 启用的层级：L1 / L2 / L3 / L4（默认 L1+L2）。
    #[serde(default = "default_proofread_levels")]
    pub levels: Vec<String>,
    /// 专有名词表。
    #[serde(default)]
    pub terms: Vec<String>,
    /// 受保护区类型：poetry / code / ascii_table。
    #[serde(default)]
    pub protect_regions: Vec<String>,
    /// 是否启用 L4 云端分级路由（默认关闭，按需触发）。
    #[serde(default)]
    pub l4: bool,
}

fn default_proofread_levels() -> Vec<String> {
    vec!["L1".to_string(), "L2".to_string()]
}

impl Default for ProofreadSection {
    fn default() -> Self {
        Self {
            levels: default_proofread_levels(),
            terms: Vec::new(),
            protect_regions: Vec::new(),
            l4: false,
        }
    }
}

/// 单条校验错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// 出错字段路径，如 `book.title`、`chapters[0].source`。
    pub field: String,
    /// 错误说明。
    pub message: String,
}

impl ValidationError {
    fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

impl Bookfile {
    /// 从 TOML 字符串解析（不做语义校验，仅做结构解析）。
    pub fn parse(input: &str) -> Result<Self, ProjectError> {
        let bookfile: Bookfile = toml::from_str(input)?;
        Ok(bookfile)
    }

    /// 从文件读取并解析。
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let text = std::fs::read_to_string(path)?;
        Self::parse(&text)
    }

    /// 语义校验；返回全部错误（空 `Ok` 表示通过）。
    pub fn validate(&self) -> Result<(), Vec<ValidationError>> {
        let mut errors = Vec::new();

        if self.book.title.trim().is_empty() {
            errors.push(ValidationError::new("book.title", "书名不可为空"));
        }
        if let Some(lang) = &self.book.language {
            if lang.trim().is_empty() {
                errors.push(ValidationError::new(
                    "book.language",
                    "语言标识不可为空（留空请删除该字段）",
                ));
            }
        }
        if self.style.base_font_size == 0 {
            errors.push(ValidationError::new(
                "style.base_font_size",
                "基准字号必须大于 0",
            ));
        }
        if let Some(tpl) = &self.style.template {
            if TemplateDef::parse(tpl).is_none() {
                errors.push(ValidationError::new(
                    "style.template",
                    format!("未知精排模板: {tpl}（可用 `abf templates` 查看内置模板）"),
                ));
            }
        }
        for (i, ch) in self.chapters.iter().enumerate() {
            if ch.source.trim().is_empty() {
                errors.push(ValidationError::new(
                    format!("chapters[{i}].source"),
                    "章节来源不可为空",
                ));
            }
        }

        // 重复章节来源检测。
        let mut seen = std::collections::HashSet::new();
        for (i, ch) in self.chapters.iter().enumerate() {
            let src = ch.source.trim();
            if !src.is_empty() && !seen.insert(src.to_string()) {
                errors.push(ValidationError::new(
                    format!("chapters[{i}].source"),
                    format!("章节来源重复: {src}"),
                ));
            }
        }

        // 视觉设置校验。
        if self.visual.width == 0 || self.visual.height == 0 {
            errors.push(ValidationError::new("visual", "封面宽高必须大于 0"));
        }
        if !["geo", "shanshui", "rough"].contains(&self.visual.pattern.as_str()) {
            errors.push(ValidationError::new(
                "visual.pattern",
                "纹样必须是 geo / shanshui / rough",
            ));
        }
        if !["l0", "l1", "l2"].contains(&self.visual.cost_tier.to_ascii_lowercase().as_str()) {
            errors.push(ValidationError::new(
                "visual.cost_tier",
                "成本档位必须是 L0 / L1 / L2",
            ));
        }

        // 导出设置校验。
        if self.export.formats.is_empty() {
            errors.push(ValidationError::new(
                "export.formats",
                "至少指定一种导出格式",
            ));
        }
        for (i, f) in self.export.formats.iter().enumerate() {
            let fl = f.to_ascii_lowercase();
            if fl != "epub" && fl != "pdf" {
                errors.push(ValidationError::new(
                    format!("export.formats[{i}]"),
                    format!("不支持的导出格式: {f}"),
                ));
            }
        }
        if let Some(ch) = &self.export.channel {
            const KNOWN: &[&str] = &["kdp", "apple-books", "wechat-read", "jd-read", "dangdang", "publisher"];
            if !KNOWN.contains(&ch.trim().to_ascii_lowercase().as_str()) {
                errors.push(ValidationError::new(
                    "export.channel",
                    format!("未知发行渠道: {ch}（可选 {}）", KNOWN.join(" / ")),
                ));
            }
        }
        if let Some(n) = self.export.sample_chapters {
            if n == 0 {
                errors.push(ValidationError::new(
                    "export.sample_chapters",
                    "试读样章章数必须大于 0（完整导出请删除该字段）",
                ));
            }
        }

        // 精校设置校验。
        for (i, lv) in self.proofread.levels.iter().enumerate() {
            if !["L1", "L2", "L3", "L4"].contains(&lv.to_ascii_uppercase().as_str()) {
                errors.push(ValidationError::new(
                    format!("proofread.levels[{i}]"),
                    format!("未知精校层级: {lv}（应为 L1/L2/L3/L4）"),
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// 解析 + 校验，一步到位。
    pub fn parse_validated(input: &str) -> Result<Self, ProjectError> {
        let bookfile = Self::parse(input)?;
        bookfile.validate().map_err(aggregate_validation)?;
        Ok(bookfile)
    }

    /// 从文件读取 + 解析 + 校验。
    pub fn load_validated(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let bookfile = Self::load(path)?;
        bookfile.validate().map_err(aggregate_validation)?;
        Ok(bookfile)
    }

    /// 解析章节来源为绝对 / 相对路径（以 Bookfile 所在目录为基准）。
    pub fn resolve_chapter_path(base_dir: impl AsRef<Path>, entry: &ChapterEntry) -> PathBuf {
        base_dir.as_ref().join(entry.source.trim())
    }
}

fn aggregate_validation(errors: Vec<ValidationError>) -> ProjectError {
    let joined = errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    ProjectError::Validation(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_example_bookfile_parses() {
        // 防止示例文件与 schema 漂移：随编译嵌入仓库根的 Bookfile.example.toml。
        let example = include_str!("../../../Bookfile.example.toml");
        let bf = Bookfile::parse(example).expect("仓库示例应能被当前 schema 解析");
        bf.validate().map_err(|e| panic!("示例校验失败: {e:?}")).unwrap();
        assert_eq!(bf.style.category, Category::Novel);
        assert_eq!(bf.chapters.len(), 2);
    }

    #[test]
    fn style_category_is_optional_and_typed() {
        let minimal = Bookfile::parse(MINIMAL).unwrap();
        assert_eq!(minimal.style.category, Category::Novel);
        assert_eq!(minimal.style.title_page, None);

        // 与 preset 一致：Bookfile 里的品类为小写标识。
        let poetry = Bookfile::parse(
            "[book]\ntitle = \"x\"\n\n[style]\ncategory = \"poetry\"\ntitle_page = false\n",
        )
        .unwrap();
        assert_eq!(poetry.style.category, Category::Poetry);
        assert_eq!(poetry.style.title_page, Some(false));

        // 未知品类在解析阶段即报错，不会静默回退。
        let err = Bookfile::parse("[book]\ntitle = \"x\"\n\n[style]\ncategory = \"comic\"\n")
            .expect_err("未知品类应报错");
        assert!(err.to_string().contains("comic"));
    }

    #[test]
    fn style_template_is_validated() {
        let ok = Bookfile::parse(
            "[book]\ntitle = \"x\"\n\n[style]\npreset = \"simple\"\ntemplate = \"penguin-minimal\"\n",
        )
        .unwrap();
        assert_eq!(ok.style.template.as_deref(), Some("penguin-minimal"));
        assert!(ok.validate().is_ok());

        let bad = Bookfile::parse(
            "[book]\ntitle = \"x\"\n\n[style]\npreset = \"simple\"\ntemplate = \"no-such\"\n",
        )
        .unwrap();
        let errors = bad.validate().expect_err("未知模板应校验失败");
        assert!(errors.iter().any(|e| e.field == "style.template"));
    }

    const MINIMAL: &str = r#"
[book]
title = "测试书"
"#;

    const FULL: &str = r#"
[book]
title = "测试书"
author = "某作者"
language = "zh-CN"
description = "简介"

[style]
preset = "literary"
base_font_size = 18

[assets]
cover = "assets/cover.png"
fonts = ["assets/fonts/A.ttf"]

[[chapters]]
source = "txt/ch01.txt"
title = "第一章"

[[chapters]]
source = "txt/ch02.txt"
"#;

    #[test]
    fn parse_minimal_with_defaults() {
        let bf = Bookfile::parse(MINIMAL).expect("应解析");
        assert_eq!(bf.book.title, "测试书");
        assert!(bf.book.author.is_none());
        assert_eq!(bf.style.preset, StylePreset::Simple);
        assert_eq!(bf.style.base_font_size, 16);
        assert!(bf.assets.cover.is_none());
        assert!(bf.chapters.is_empty());
        assert!(bf.validate().is_ok());
    }

    #[test]
    fn parse_full() {
        let bf = Bookfile::parse(FULL).expect("应解析");
        assert_eq!(bf.book.author.as_deref(), Some("某作者"));
        assert_eq!(bf.book.language.as_deref(), Some("zh-CN"));
        assert_eq!(bf.style.preset, StylePreset::Literary);
        assert_eq!(bf.style.base_font_size, 18);
        assert_eq!(bf.assets.cover.as_deref(), Some("assets/cover.png"));
        assert_eq!(bf.assets.fonts.len(), 1);
        assert_eq!(bf.chapters.len(), 2);
        assert_eq!(bf.chapters[0].title.as_deref(), Some("第一章"));
        assert!(bf.validate().is_ok());
    }

    #[test]
    fn full_with_new_sections() {
        let toml = r#"
[book]
title = "含新段"
[layout]
vertical = true
enable_bilingual = true
[visual]
width = 1200
height = 1800
palette = 2
pattern = "shanshui"
[export]
formats = ["epub", "pdf"]
inject_typography = true
"#;
        let bf = Bookfile::parse(toml).expect("应解析");
        assert!(bf.layout.vertical);
        assert!(bf.layout.enable_ruby); // 默认 true
        assert!(bf.layout.enable_bilingual);
        assert_eq!(bf.visual.width, 1200);
        assert_eq!(bf.visual.pattern, "shanshui");
        assert_eq!(bf.export.formats, vec!["epub", "pdf"]);
        assert!(bf.validate().is_ok());
    }

    #[test]
    fn defaults_for_optional_sections() {
        let bf = Bookfile::parse("[book]\ntitle=\"x\"\n").unwrap();
        assert_eq!(bf.visual.width, 1600);
        assert_eq!(bf.visual.height, 2560);
        assert_eq!(bf.visual.pattern, "geo");
        assert_eq!(bf.export.formats, vec!["epub".to_string()]);
        assert!(bf.export.inject_typography);
        assert!(!bf.layout.vertical);
    }

    #[test]
    fn invalid_export_format_fails() {
        let bf = Bookfile::parse("[book]\ntitle=\"x\"\n[export]\nformats=[\"docx\"]\n").unwrap();
        let errs = bf.validate().expect_err("应报错");
        assert!(errs.iter().any(|e| e.field.starts_with("export.formats")));
    }

    #[test]
    fn invalid_pattern_fails() {
        let bf = Bookfile::parse("[book]\ntitle=\"x\"\n[visual]\npattern=\"plasma\"\n").unwrap();
        let errs = bf.validate().expect_err("应报错");
        assert!(errs.iter().any(|e| e.field == "visual.pattern"));
    }

    #[test]
    fn empty_title_fails_validation() {
        let bf = Bookfile::parse("[book]\ntitle = \"   \"\n").expect("结构可解析");
        let errs = bf.validate().expect_err("应为校验错误");
        assert!(errs.iter().any(|e| e.field == "book.title"));
    }

    #[test]
    fn zero_font_size_fails_validation() {
        let bf = Bookfile::parse("[book]\ntitle = \"x\"\n[style]\nbase_font_size = 0\n")
            .expect("结构可解析");
        let errs = bf.validate().expect_err("应为校验错误");
        assert!(errs.iter().any(|e| e.field == "style.base_font_size"));
    }

    #[test]
    fn invalid_preset_fails_parse() {
        let res = Bookfile::parse("[book]\ntitle = \"x\"\n[style]\npreset = \"unknown\"\n");
        assert!(matches!(res, Err(ProjectError::Parse(_))));
    }

    #[test]
    fn missing_title_fails_parse() {
        let res = Bookfile::parse("[book]\nauthor = \"x\"\n");
        assert!(matches!(res, Err(ProjectError::Parse(_))));
    }

    #[test]
    fn empty_chapter_source_fails_validation() {
        let bf = Bookfile::parse("[book]\ntitle = \"x\"\n[[chapters]]\nsource = \"  \"\n")
            .expect("结构可解析");
        let errs = bf.validate().expect_err("应为校验错误");
        assert!(errs.iter().any(|e| e.field == "chapters[0].source"));
    }

    #[test]
    fn duplicate_chapter_source_fails_validation() {
        let toml = r#"
[book]
title = "x"
[[chapters]]
source = "a.txt"
[[chapters]]
source = "a.txt"
"#;
        let bf = Bookfile::parse(toml).expect("结构可解析");
        let errs = bf.validate().expect_err("应为校验错误");
        assert!(errs.iter().any(|e| e.message.contains("重复")));
    }

    #[test]
    fn parse_validated_happy_path() {
        let bf = Bookfile::parse_validated(FULL).expect("应通过");
        assert_eq!(bf.chapters.len(), 2);
    }

    #[test]
    fn parse_validated_rejects_empty_title() {
        let res = Bookfile::parse_validated("[book]\ntitle = \"\"\n");
        assert!(matches!(res, Err(ProjectError::Validation(_))));
    }

    #[test]
    fn resolve_chapter_path_joins_base_dir() {
        let entry = ChapterEntry {
            source: "txt/ch01.txt".to_string(),
            title: None,
        };
        let p = Bookfile::resolve_chapter_path(Path::new("book"), &entry);
        assert_eq!(p, PathBuf::from("book").join("txt/ch01.txt"));
    }
}
