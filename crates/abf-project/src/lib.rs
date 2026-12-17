//! # abf-project —— AutoBookForge 工程规范
//!
//! 定义 [`Bookfile.toml`](bookfile) 的工程 schema：书籍元信息、排版样式、
//! 资源引用（封面 / 字体）与章节清单，并提供解析（[`Bookfile::parse`] /
//! [`Bookfile::load`]）与校验（[`Bookfile::validate`]）。
//!
//! > 状态：M1 Phase 1。schema 与校验已实现并有单元测试覆盖。后续引擎 worker
//! > 依此结构读取工程配置，不应改变字段语义。

pub mod bookfile;

pub use bookfile::{
    AssetsSection, BookSection, Bookfile, ChapterEntry, StylePreset, StyleSection, ValidationError,
};

use thiserror::Error;

/// 工程配置错误。
#[derive(Debug, Error)]
pub enum ProjectError {
    /// 文件读写失败。
    #[error("读取 Bookfile 失败: {0}")]
    Io(#[from] std::io::Error),
    /// TOML 解析失败。
    #[error("Bookfile TOML 解析失败: {0}")]
    Parse(#[from] toml::de::Error),
    /// 校验失败（聚合多条错误信息）。
    #[error("Bookfile 校验失败: {0}")]
    Validation(String),
}
