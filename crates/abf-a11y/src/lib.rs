//! # abf-a11y —— M4 无障碍合规认证套件
//!
//! EPUB Accessibility 1.1 / EAA（EN 301 549）/ WCAG 2.1 AA 规则引擎，输出可归档、
//! 可复现（基于内容指纹而非时间戳）的合规报告（JSON + Markdown）。
//!
//! 规则**真实计算**而非占位：对比度从 [`abf_layout::DesignTokens`] 的颜色实算，
//! 结构项从 [`abf_ir::Book`] 与生成的 EPUB 产物（[`EpubProbe`]）核验。
//!
//! - [`standard`]：标准与符合性等级。
//! - [`contrast`]：WCAG 对比度计算。
//! - [`probe`]：EPUB 产物探针。
//! - [`rules`]：规则引擎。
//! - [`report`]：可归档报告。

pub mod contrast;
pub mod probe;
pub mod report;
pub mod rules;
pub mod standard;

pub use probe::EpubProbe;
pub use report::{A11yReport, StandardVerdict, Summary};
pub use rules::{evaluate, A11yInput, Finding, RuleStatus};
pub use standard::{ConformanceLevel, Standard};

/// 无障碍检测错误。
#[derive(Debug, thiserror::Error)]
pub enum A11yError {
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    /// EPUB 结构错误。
    #[error("EPUB 错误: {0}")]
    Epub(String),
}
