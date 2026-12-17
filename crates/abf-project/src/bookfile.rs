//! Bookfile.toml schema、解析与校验。

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    /// 章节清单（可空）。
    #[serde(default)]
    pub chapters: Vec<ChapterEntry>,
}

/// `[book]` 段：书籍元信息。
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
}

fn default_font_size() -> u16 {
    16
}

impl Default for StyleSection {
    fn default() -> Self {
        Self {
            preset: StylePreset::default(),
            base_font_size: default_font_size(),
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
                errors.push(ValidationError::new("book.language", "语言标识不可为空（留空请删除该字段）"));
            }
        }
        if self.style.base_font_size == 0 {
            errors.push(ValidationError::new(
                "style.base_font_size",
                "基准字号必须大于 0",
            ));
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
