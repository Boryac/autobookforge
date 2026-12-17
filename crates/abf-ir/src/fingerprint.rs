//! 章节级增量缓存指纹（blake3）。
//!
//! 后续 pipeline 可用章节内容指纹判断“是否发生变化”，只重跑受影响章节，
//! 从而实现 M1 的章节级增量缓存。本阶段仅提供稳定的指纹计算入口。

/// 计算字节内容的 blake3 十六进制指纹。
pub fn content_fingerprint(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// 计算文本内容的 blake3 十六进制指纹。
pub fn text_fingerprint(text: &str) -> String {
    content_fingerprint(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_distinct() {
        let a = text_fingerprint("第一章正文");
        let b = text_fingerprint("第一章正文");
        let c = text_fingerprint("第二章正文");
        assert_eq!(a, b, "同内容指纹应稳定");
        assert_ne!(a, c, "不同内容指纹应不同");
        assert_eq!(a.len(), 64, "blake3 hex 为 64 字符");
    }
}
