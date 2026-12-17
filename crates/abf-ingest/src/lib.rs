//! # abf-ingest —— TXT 载入与编码探测
//!
//! **M1 骨架**：仅定义编码探测接口契约，实际探测逻辑（BOM 嗅探 + 多级 fallback，
//! 基于 [`encoding_rs`]）由后续 ingest 引擎 worker 实现。
//!
//! 后续 worker 应：实现 [`detect_encoding`] 与 [`decode`]，并把结果送入
//! `abf-ir` 的 [`abf_ir::AuthorSource`]。

use thiserror::Error;

/// 编码探测结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodingGuess {
    /// encoding_rs 规范名（如 "UTF-8"、"GBK"、"GB18030"、"Big5"、"UTF-16LE"）。
    pub label: &'static str,
    /// 是否带 BOM。
    pub had_bom: bool,
}

/// ingest 阶段错误。
#[derive(Debug, Error)]
pub enum IngestError {
    /// 编码无法识别。
    #[error("无法识别文本编码")]
    UnknownEncoding,
    /// 解码失败。
    #[error("解码失败: {0}")]
    Decode(String),
    /// IO 错误。
    #[error("读取失败: {0}")]
    Io(#[from] std::io::Error),
}

/// 编码探测（占位）。
///
/// M1 返回 `None`，后续实现基于 [`encoding_rs`] 的探测逻辑。
pub fn detect_encoding(_bytes: &[u8]) -> Option<EncodingGuess> {
    None
}

/// 将字节解码为 UTF-8 文本（占位）。
///
/// M1 直接以 UTF-8 宽松解码，避免 panic；真实实现须先调用 [`detect_encoding`]。
pub fn decode(bytes: &[u8]) -> Result<String, IngestError> {
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_utf8_skeleton() {
        let text = "第一章 正文";
        assert_eq!(decode(text.as_bytes()).unwrap(), text);
    }

    #[test]
    fn detect_is_stub() {
        assert!(detect_encoding(b"anything").is_none());
    }
}
