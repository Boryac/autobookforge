//! # abf-export —— EPUB / MOBI / AZW3 导出
//!
//! **M1 骨架**：定义导出接口契约。具体打包（EPUB3 结构、Calibre 调用等）由
//! 后续 export 引擎 worker 实现。

use std::path::Path;

use abf_ir::Book;

/// 导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Epub,
    Mobi,
    Azw3,
}

impl ExportFormat {
    /// 默认文件扩展名。
    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::Epub => "epub",
            ExportFormat::Mobi => "mobi",
            ExportFormat::Azw3 => "azw3",
        }
    }
}

/// 导出器接口。
pub trait Exporter {
    /// 导出格式。
    fn format(&self) -> ExportFormat;
    /// 将 Book IR 导出到目录，返回产物路径。
    fn export(&self, book: &Book, out_dir: &Path) -> std::io::Result<std::path::PathBuf>;
}
