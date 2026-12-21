//! # abf-ingest —— TXT / Markdown 摄取、编码探测、结构重建与 EPUB 方言归一化
//!
//! 统一入口 [`ingest`]：
//! - `.txt` / `.text` / `.md` / `.markdown`：编码探测 → 解码 → 行级启发式结构重建；
//! - `.epub`：ZIP 解包 → OPF 解析 → XHTML 语义块抽取（剥离多看 / Kindle / Calibre
//!   私有标签与呈现包装）。
//!
//! 输出统一为 [`abf_ir::Book`]。

pub mod encoding;
pub mod epub;
pub mod structure;

pub use encoding::{decode, detect_encoding, EncodingGuess};
pub use structure::{HeadingPolicy, MarkdownHierarchyError, StructureStats};

use std::path::Path;

use abf_ir::Book;
use thiserror::Error;

/// 摄取错误。
#[derive(Debug, Error)]
pub enum IngestError {
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    /// 不支持的文件类型。
    #[error("不支持的文件类型: .{0}")]
    Unsupported(String),
    /// EPUB 处理失败。
    #[error("EPUB 处理失败: {0}")]
    Epub(String),
    /// 解码失败。
    #[error("解码失败: {0}")]
    Decode(String),
    #[error(transparent)]
    MarkdownHierarchy(#[from] MarkdownHierarchyError),
    #[error("Markdown ATX hierarchy is available only for .md or .markdown input")]
    MarkdownHierarchyRequiresMarkdown,
}

/// 源文件类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Txt,
    Markdown,
    Epub,
}

/// 摄取结果。
#[derive(Debug, Clone)]
pub struct IngestedBook {
    /// 归一化后的 Book IR。
    pub book: Book,
    /// 编码探测结果（EPUB 为 `None`）。
    pub encoding: Option<EncodingGuess>,
    /// 源类型。
    pub source: SourceKind,
    /// 结构重建统计（EPUB 为默认值）。
    pub stats: StructureStats,
}

/// 摄取入口：按扩展名分派。
pub fn ingest(path: impl AsRef<Path>) -> Result<IngestedBook, IngestError> {
    ingest_with_heading_policy(path, HeadingPolicy::Legacy)
}

pub fn ingest_with_heading_policy(path: impl AsRef<Path>, policy: HeadingPolicy) -> Result<IngestedBook, IngestError> {
    let p = path.as_ref();
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未命名")
        .to_string();

    if policy == HeadingPolicy::MarkdownAtxHierarchy && !matches!(ext.as_str(), "md" | "markdown") {
        return Err(IngestError::MarkdownHierarchyRequiresMarkdown);
    }
    match ext.as_str() {
        "txt" | "text" => {
            let bytes = std::fs::read(p)?;
            let (text, guess) = encoding::decode(&bytes);
            let (book, stats) = structure::reconstruct(&text, &stem);
            Ok(IngestedBook {
                book,
                encoding: Some(guess),
                source: SourceKind::Txt,
                stats,
            })
        }
        "md" | "markdown" => {
            let bytes = std::fs::read(p)?;
            let (text, guess) = encoding::decode(&bytes);
            let (book, stats) = structure::reconstruct_with_heading_policy(&text,
                abf_ir::BookMeta { title: stem, ..Default::default() }, policy)?;
            Ok(IngestedBook {
                book,
                encoding: Some(guess),
                source: SourceKind::Markdown,
                stats,
            })
        }
        "epub" => {
            let book = epub::normalize_epub(p)?;
            Ok(IngestedBook {
                book,
                encoding: None,
                source: SourceKind::Epub,
                stats: StructureStats::default(),
            })
        }
        other => Err(IngestError::Unsupported(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn ingest_txt_end_to_end() {
        let mut p = std::env::temp_dir();
        p.push(format!("abf_ingest_{}.txt", std::process::id()));
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all("第一章 开始\n正文一。\n第二章 继续\n正文二。\n".as_bytes())
            .unwrap();
        drop(f);

        let out = ingest(&p).expect("应摄取成功");
        assert_eq!(out.source, SourceKind::Txt);
        assert_eq!(out.encoding.as_ref().unwrap().label, "utf-8");
        assert_eq!(out.book.chapters.len(), 2);
        assert_eq!(out.stats.paragraphs, 2);

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn ingest_unsupported() {
        let mut p = std::env::temp_dir();
        p.push(format!("abf_ingest_{}.docx", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        assert!(matches!(ingest(&p), Err(IngestError::Unsupported(_))));
        let _ = std::fs::remove_file(&p);
    }
}
