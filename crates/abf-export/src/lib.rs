//! # abf-export —— EPUB 3.3（Reflowable）与 PDF 导出
//!
//! - [`EpubExporter`]：合法 EPUB 3 容器（mimetype 首条 Stored、container.xml、
//!   OPF 3.0、Navigation Document、章节 XHTML、样式与封面）。
//! - [`PdfExporter`]：生成 Typst 源并优先用 `typst` 编译；无 typst 时回退
//!   Chrome / Edge headless 打印同一份 Reflowable HTML。
//!
//! EPUB 与 PDF 共用 [`abf_layout::StyleCompiler`] 产出的、受白名单约束的 CSS，
//! 其中注入 `orphans` / `widows` / `break-inside` / `line-break` 等排印约束
//! （Reflowable 软约束，不做硬分页）。

pub mod a11y;
pub mod channel;
pub mod colophon;
pub mod epub;
pub mod html;
pub mod pdf;
pub mod review;

pub use a11y::{accessibility_report, contrast_ratio, render_a11y_markdown, A11yCheck, A11yReport, ContrastPair};
pub use channel::{check_channel, summarize as summarize_channel, Channel, ChannelIssue, IssueSeverity};
pub use colophon::render_colophon;
pub use epub::{EpubExporter, EpubReport};
pub use html::{
    block_to_html, block_to_html_in, escape_html, render_chapters, render_print_html,
    render_print_html_with, render_title_page, substitute_noterefs, title_page_fragment, RenderedDoc,
};
pub use pdf::{detect_engine, render_typst, EngineProbe, PdfEngine, PdfExporter, PdfReport};
pub use review::{render_review_package, ReviewNote};

use thiserror::Error;

/// 导出错误。
#[derive(Debug, Error)]
pub enum ExportError {
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    /// ZIP 容器错误。
    #[error("ZIP 错误: {0}")]
    Zip(String),
    /// 样式错误。
    #[error("样式错误: {0}")]
    Layout(String),
    /// 无可用 PDF 引擎。
    #[error("无可用 PDF 引擎（typst / chrome / edge 均未找到）")]
    NoPdfEngine,
    /// 外部进程失败。
    #[error("外部进程失败: {0}")]
    Process(String),
}

impl From<zip::result::ZipError> for ExportError {
    fn from(e: zip::result::ZipError) -> Self {
        ExportError::Zip(e.to_string())
    }
}

/// 导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Epub,
    Pdf,
}

impl ExportFormat {
    /// 文件扩展名。
    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::Epub => "epub",
            ExportFormat::Pdf => "pdf",
        }
    }
}

/// 导出器接口。
pub trait Exporter {
    /// 导出格式。
    fn format(&self) -> ExportFormat;
}
