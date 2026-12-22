//! # abf-ingest —— TXT / Markdown 摄取、编码探测、结构重建与 EPUB 方言归一化
//!
//! 统一入口 [`ingest`]：
//! - `.txt` / `.text` / `.md` / `.markdown`：编码探测 → 解码 → 行级启发式结构重建；
//! - `.epub`：ZIP 解包 → OPF 解析 → XHTML 语义块抽取（剥离多看 / Kindle / Calibre
//!   私有标签与呈现包装）。
//!
//! 输出统一为 [`abf_ir::Book`]。

pub mod bilingual;
pub mod encoding;
pub mod epub;
pub mod structure;

pub use bilingual::pair_bilingual;
pub use encoding::{decode, detect_encoding, EncodingGuess, StrictEncoding};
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

pub fn ingest_with_heading_policy(
    path: impl AsRef<Path>,
    policy: HeadingPolicy,
) -> Result<IngestedBook, IngestError> {
    ingest_with_decoding(path.as_ref(), policy, TextDecoding::Legacy, None)
}

/// Normalize caller-owned captured bytes using the same legacy rules as [`ingest`].
/// The original name only supplies format and title; it is never opened.
/// Any limit on captured input bytes is the caller's responsibility.
pub fn ingest_captured_bytes(original_name: &Path, bytes: &[u8]) -> Result<IngestedBook, IngestError> {
    ingest_with_decoding(original_name, HeadingPolicy::Legacy, TextDecoding::Legacy, Some(bytes))
}

/// Import a TXT/Markdown file without guessing a legacy codec or replacing bad bytes.
/// If no codec is selected, only BOM-declared Unicode or BOM-less UTF-8 is accepted.
/// Book source spans are UTF-8 byte offsets into the decoded text, not into the
/// input charset's byte stream and not including the consumed BOM.
pub fn ingest_with_strict_encoding(
    path: impl AsRef<Path>,
    policy: HeadingPolicy,
    selected: Option<StrictEncoding>,
) -> Result<IngestedBook, IngestError> {
    ingest_with_decoding(path.as_ref(), policy, TextDecoding::Strict(selected), None)
}

enum TextDecoding {
    Legacy,
    Strict(Option<StrictEncoding>),
}

fn ingest_with_decoding(
    p: &Path,
    policy: HeadingPolicy,
    decoding: TextDecoding,
    captured: Option<&[u8]>,
) -> Result<IngestedBook, IngestError> {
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
        "txt" | "text" | "md" | "markdown" => {
            let owned;
            let bytes = if let Some(bytes) = captured {
                bytes
            } else {
                owned = std::fs::read(p)?;
                &owned
            };
            let (text, guess) = match decoding {
                TextDecoding::Legacy => encoding::decode(bytes),
                TextDecoding::Strict(selected) => encoding::decode_strict(bytes, selected)
                    .map_err(|error| IngestError::Decode(error.to_string()))?,
            };
            let (book, stats) = structure::reconstruct_with_heading_policy(
                &text,
                abf_ir::BookMeta {
                    title: stem,
                    ..Default::default()
                },
                policy,
            )?;
            Ok(IngestedBook {
                book,
                encoding: Some(guess),
                source: if matches!(ext.as_str(), "txt" | "text") {
                    SourceKind::Txt
                } else {
                    SourceKind::Markdown
                },
                stats,
            })
        }
        "epub" if matches!(decoding, TextDecoding::Strict(_)) => Err(IngestError::Decode(
            "Strict text encoding is only available for TXT and Markdown.".to_string(),
        )),
        "epub" => {
            let book = match captured {
                Some(bytes) => epub::normalize_epub_bytes(bytes, p)?,
                None => epub::normalize_epub(p)?,
            };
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

    // Run within the guarded TEMP root. Remove test bytes even on panic.
    struct ScratchInput(std::path::PathBuf);

    impl ScratchInput {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let path =
                std::env::temp_dir().join(format!("abf_strict_{}_{}", std::process::id(), name));
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap();
            let input = Self(path);
            file.write_all(bytes).unwrap();
            input
        }
    }

    impl Drop for ScratchInput {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn captured_input_normalizes_bound_bytes_without_reopening_name() {
        let original = b"\xEF\xBB\xBF# Exact chapter\n\nCaptured paragraph.\n";
        let input = ScratchInput::new("capture.MD", original);
        let expected = ingest(&input.0).unwrap();
        let captured = std::fs::read(&input.0).unwrap();
        std::fs::write(&input.0, b"# Different chapter\n\nReplacement.\n").unwrap();
        let actual = ingest_captured_bytes(&input.0, &captured).unwrap();
        assert_eq!(actual.source, SourceKind::Markdown);
        assert_eq!(actual.book, expected.book);
        assert_eq!(actual.encoding.unwrap().label, expected.encoding.unwrap().label);
        assert_ne!(actual.book, ingest(&input.0).unwrap().book);
        assert!(matches!(
            ingest_captured_bytes(Path::new("not-a-file.epub"), &captured),
            Err(IngestError::Epub(_))
        ));
    }

    #[test]
    fn signed_strict_markdown_keeps_atx_hierarchy_and_decoded_source_spans() {
        use abf_ir::BlockKind;

        let text = "# 第一章\r\n\r\n正文𠮷e\u{0301}。\r\n\r\n## 作者小节\r\n\r\n第二段。\r\n";
        let raw: Vec<_> = format!("\u{FEFF}{text}")
            .chars()
            .flat_map(|character| (character as u32).to_le_bytes())
            .collect();
        let input = ScratchInput::new("authored-markdown.MD", &raw);
        let result =
            ingest_with_strict_encoding(&input.0, HeadingPolicy::MarkdownAtxHierarchy, None)
                .expect("signed strict Markdown should reconstruct a book");
        assert_eq!(result.source, SourceKind::Markdown);
        assert_eq!(result.encoding.unwrap().label, "utf-32le");
        let [chapter] = result.book.chapters.as_slice() else {
            panic!("expected exactly one chapter");
        };
        assert_eq!(chapter.title, "第一章");
        let [heading, body, section, following] = chapter.blocks.as_slice() else {
            panic!("chapter should retain its H1, authored body, H2 and following paragraph");
        };
        assert_eq!(heading.kind, BlockKind::Heading { level: 1 });
        assert_eq!(section.kind, BlockKind::Heading { level: 2 });
        assert_eq!(body.text, "正文𠮷e\u{0301}。");
        for (block, exact) in
            chapter
                .blocks
                .iter()
                .zip(["# 第一章", "正文𠮷e\u{0301}。", "## 作者小节", "第二段。"])
        {
            let span = block.span.unwrap();
            assert_eq!(&text[span.start..span.end], exact);
        }
        assert_eq!(following.text, "第二段。");
        assert_eq!(std::fs::read(&input.0).unwrap(), raw);
    }

    #[test]
    fn strict_txt_requires_explicit_legacy_codec_and_rejects_malformed_bom() {
        let raw = b"\xA4\x40\xA4\xA4\xA4\x54\xA4\x57\xA4\x55";
        let input = ScratchInput::new("big5.txt", raw);
        assert!(matches!(
            ingest_with_strict_encoding(&input.0, HeadingPolicy::Legacy, None),
            Err(IngestError::Decode(_))
        ));
        let explicit = ingest_with_strict_encoding(
            &input.0,
            HeadingPolicy::Legacy,
            Some(StrictEncoding::Big5),
        )
        .unwrap();
        let legacy = ingest(&input.0).unwrap();
        assert_eq!(explicit.source, SourceKind::Txt);
        assert_eq!(explicit.encoding.unwrap().label, "big5");
        assert_eq!(explicit.book, legacy.book);
        assert_eq!(explicit.book.chapters[0].blocks[0].text, "一中三上下");

        let signed = ScratchInput::new("invalid-signature.txt", b"\xEF\xBB\xBF\xFF");
        assert!(matches!(
            ingest_with_strict_encoding(&signed.0, HeadingPolicy::Legacy, None),
            Err(IngestError::Decode(_))
        ));
        assert_eq!(
            ingest(&signed.0).unwrap().book.chapters[0].blocks[0].text,
            "\u{FFFD}"
        );
        assert!(matches!(
            ingest_with_strict_encoding(&signed.0, HeadingPolicy::MarkdownAtxHierarchy, None),
            Err(IngestError::MarkdownHierarchyRequiresMarkdown)
        ));
        let epub = ScratchInput::new("not-text.epub", b"not read as plain text");
        assert!(matches!(
            ingest_with_strict_encoding(&epub.0, HeadingPolicy::Legacy, Some(StrictEncoding::Utf8)),
            Err(IngestError::Decode(_))
        ));
    }
}

pub mod tmx;
