//! 编码探测与解码（基于 encoding_rs）。

use encoding_rs::{BIG5, GB18030, UTF_16BE, UTF_16LE, UTF_8};

/// 编码探测结果。
#[derive(Debug, Clone, PartialEq)]
pub struct EncodingGuess {
    /// encoding_rs 规范名（小写，如 "utf-8"、"gb18030"、"big5"、"utf-16le"）。
    pub label: &'static str,
    /// 是否带 BOM。
    pub had_bom: bool,
    /// 置信度 0.0..=1.0。
    pub confidence: f32,
}

/// 判断是否为 CJK 相关字符（用于候选编码打分）。
fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4DBF}' |   // CJK 扩展 A
        '\u{4E00}'..='\u{9FFF}' |   // CJK 基本区
        '\u{F900}'..='\u{FAFF}' |   // CJK 兼容
        '\u{3000}'..='\u{303F}' |   // CJK 标点
        '\u{FF00}'..='\u{FFEF}'     // 全角字符
    )
}

/// 对解码结果打分：CJK 占比越高越好，替换字符（U+FFFD）越多越差。
fn score(decoded: &str) -> f64 {
    let total = decoded.chars().count().max(1) as f64;
    let mut cjk = 0f64;
    let mut bad = 0f64;
    for c in decoded.chars() {
        if c == '\u{FFFD}' {
            bad += 1.0;
        } else if is_cjk(c) {
            cjk += 1.0;
        }
    }
    cjk / total - 2.0 * bad / total
}

/// 探测字节串编码。
///
/// 顺序：BOM → 合法 UTF-8 → GB18030 / Big5 打分择优。
pub fn detect_encoding(bytes: &[u8]) -> EncodingGuess {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return EncodingGuess {
            label: "utf-8",
            had_bom: true,
            confidence: 1.0,
        };
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return EncodingGuess {
            label: "utf-16le",
            had_bom: true,
            confidence: 1.0,
        };
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return EncodingGuess {
            label: "utf-16be",
            had_bom: true,
            confidence: 1.0,
        };
    }
    if bytes.is_empty() {
        return EncodingGuess {
            label: "utf-8",
            had_bom: false,
            confidence: 1.0,
        };
    }
    if std::str::from_utf8(bytes).is_ok() {
        return EncodingGuess {
            label: "utf-8",
            had_bom: false,
            confidence: 1.0,
        };
    }

    let mut best = (GB18030.name(), f64::NEG_INFINITY);
    for enc in [GB18030, BIG5] {
        let (cow, _, _) = enc.decode(bytes);
        let sc = score(&cow);
        if sc > best.1 {
            best = (enc.name(), sc);
        }
    }
    // 分数映射到 0.5..0.95 的置信区间。
    let confidence = (0.5 + (best.1.max(0.0) * 0.45)) as f32;
    EncodingGuess {
        label: best.0,
        had_bom: false,
        confidence: confidence.min(0.95),
    }
}

fn encoding_for(label: &str) -> &'static encoding_rs::Encoding {
    match label {
        "utf-16le" => UTF_16LE,
        "utf-16be" => UTF_16BE,
        "big5" => BIG5,
        "gb18030" => GB18030,
        _ => UTF_8,
    }
}

/// 解码字节串为 UTF-8 文本，返回（文本, 探测结果）。
pub fn decode(bytes: &[u8]) -> (String, EncodingGuess) {
    let guess = detect_encoding(bytes);
    let enc = encoding_for(guess.label);
    let (cow, _, _) = enc.decode(bytes);
    // 去除可能残留的 BOM 字符。
    let text = cow.trim_start_matches('\u{FEFF}').to_string();
    (text, guess)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_plain_utf8() {
        let g = detect_encoding("第一章 正文".as_bytes());
        assert_eq!(g.label, "utf-8");
        assert!(!g.had_bom);
    }

    #[test]
    fn detects_utf8_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("你好".as_bytes());
        let g = detect_encoding(&bytes);
        assert_eq!(g.label, "utf-8");
        assert!(g.had_bom);
        let (text, _) = decode(&bytes);
        assert_eq!(text, "你好");
    }

    #[test]
    fn detects_gbk_family() {
        // 用 GB18030 编码中文，探测应识别为 GB18030 且能正确解码。
        let (encoded, _, _) = GB18030.encode("这是一段中文正文内容，用于编码探测测试。");
        let g = detect_encoding(&encoded);
        assert!(
            g.label == "gb18030" || g.label == "big5",
            "unexpected label={} conf={}",
            g.label,
            g.confidence
        );
        let (text, _) = decode(&encoded);
        assert_eq!(text, "这是一段中文正文内容，用于编码探测测试。");
    }

    #[test]
    fn empty_is_utf8() {
        assert_eq!(detect_encoding(&[]).label, "utf-8");
    }
}
