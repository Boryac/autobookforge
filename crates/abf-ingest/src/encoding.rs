//! 编码探测与解码（基于 encoding_rs）。

use encoding_rs::{BIG5, GB18030, UTF_16BE, UTF_16LE, UTF_8};

/// 编码探测结果。
#[derive(Debug, Clone, PartialEq)]
pub struct EncodingGuess {
    /// Detected or explicitly selected encoding label. Legacy Big5 uses "Big5".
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
        // encoding_rs detection returns "Big5"; strict explicit input uses "big5".
        "Big5" | "big5" => BIG5,
        "gb18030" => GB18030,
        _ => UTF_8,
    }
}

/// 解码字节串为 UTF-8 文本，返回（文本, 探测结果）。
pub fn decode(bytes: &[u8]) -> (String, EncodingGuess) {
    let guess = detect_encoding(bytes);
    let enc = encoding_for(guess.label);
    let (cow, _, _) = enc.decode(bytes);
    // encoding_rs consumes the signature once. Any later U+FEFF is source text.
    (cow.into_owned(), guess)
}

/// Explicit input codecs available to the opt-in lossless text decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrictEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Utf32Le,
    Utf32Be,
    Gb18030,
    Big5,
}

impl StrictEncoding {
    fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Utf32Le => "utf-32le",
            Self::Utf32Be => "utf-32be",
            Self::Gb18030 => "gb18030",
            Self::Big5 => "big5",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StrictDecodeError {
    #[error("No recognized BOM or valid UTF-8; select an explicit input encoding.")]
    EncodingRequired,
    #[error("The selected encoding conflicts with the file signature.")]
    ConflictingBom,
    #[error("Malformed byte sequence for the selected or signed input encoding.")]
    InvalidSequence,
    #[error("Decoded manuscript contains a NUL character.")]
    NulInText,
}

/// Decode a Unicode BOM or unambiguous UTF-8, or use one explicitly selected codec.
/// A recognized BOM is authoritative and consumed exactly once. Never inserts
/// replacement characters, guesses a legacy encoding, or normalizes the text.
/// This is opt-in; the historical [decode] compatibility route remains available.
pub fn decode_strict(
    bytes: &[u8],
    selected: Option<StrictEncoding>,
) -> Result<(String, EncodingGuess), StrictDecodeError> {
    use StrictEncoding::*;
    // Check longer signatures first; UTF-32 LE begins with the UTF-16 LE signature.
    const SIGNATURES: &[(&[u8], StrictEncoding)] = &[
        (&[0xFF, 0xFE, 0, 0], Utf32Le),
        (&[0, 0, 0xFE, 0xFF], Utf32Be),
        (&[0xEF, 0xBB, 0xBF], Utf8),
        (&[0xFF, 0xFE], Utf16Le),
        (&[0xFE, 0xFF], Utf16Be),
    ];
    let signature = SIGNATURES
        .iter()
        .find_map(|(prefix, encoding)| bytes.strip_prefix(*prefix).map(|body| (*encoding, body)));
    let (encoding, body, had_bom) = match (signature, selected) {
        (Some((signed, _)), Some(explicit)) if signed != explicit => {
            return Err(StrictDecodeError::ConflictingBom);
        }
        (Some((signed, body)), _) => (signed, body, true),
        (None, Some(explicit)) => (explicit, bytes, false),
        (None, None) => (Utf8, bytes, false),
    };

    let text = if matches!(encoding, Utf32Le | Utf32Be) {
        let words = body.chunks_exact(4);
        if !words.remainder().is_empty() {
            return Err(StrictDecodeError::InvalidSequence);
        }
        let mut text = String::with_capacity(body.len());
        for word in words {
            let bytes = [word[0], word[1], word[2], word[3]];
            let scalar = if encoding == Utf32Le {
                u32::from_le_bytes(bytes)
            } else {
                u32::from_be_bytes(bytes)
            };
            text.push(char::from_u32(scalar).ok_or(StrictDecodeError::InvalidSequence)?);
        }
        text
    } else {
        // The signature was handled above. Do not re-sniff or remove a second FEFF.
        let failure = if !had_bom && selected.is_none() {
            StrictDecodeError::EncodingRequired
        } else {
            StrictDecodeError::InvalidSequence
        };
        encoding_for(encoding.label())
            .decode_without_bom_handling_and_without_replacement(body)
            .ok_or(failure)?
            .into_owned()
    };

    if text.contains('\0') {
        return Err(StrictDecodeError::NulInText);
    }
    Ok((
        text,
        EncodingGuess {
            label: encoding.label(),
            had_bom,
            confidence: 1.0,
        },
    ))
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

    #[test]
    fn legacy_decoder_removes_only_one_signature_and_preserves_leading_text() {
        let authored = "\u{FEFF}\u{FEFF}第一章\r\n正文";
        let signed = format!("\u{FEFF}{authored}");
        let (utf8, guess) = decode(signed.as_bytes());
        assert_eq!(guess.label, "utf-8");
        assert!(guess.had_bom);
        assert_eq!(utf8, authored);
        for little_endian in [true, false] {
            let encoded: Vec<_> = signed
                .encode_utf16()
                .flat_map(|word| {
                    if little_endian {
                        word.to_le_bytes()
                    } else {
                        word.to_be_bytes()
                    }
                })
                .collect();
            let (text, guess) = decode(&encoded);
            assert!(guess.had_bom);
            assert_eq!(
                guess.label,
                if little_endian {
                    "utf-16le"
                } else {
                    "utf-16be"
                }
            );
            assert_eq!(text, authored);
        }
    }

    #[test]
    fn strict_unicode_accepts_all_supported_boms_without_trimming_authored_text() {
        let authored = "\u{FEFF}第一章\r\ne\u{0301}𠮷\u{FFFD}";
        let signed = format!("\u{FEFF}{authored}");
        for codec in [
            StrictEncoding::Utf8,
            StrictEncoding::Utf16Le,
            StrictEncoding::Utf16Be,
            StrictEncoding::Utf32Le,
            StrictEncoding::Utf32Be,
        ] {
            let bytes: Vec<_> = match codec {
                StrictEncoding::Utf8 => signed.as_bytes().to_vec(),
                StrictEncoding::Utf16Le => {
                    signed.encode_utf16().flat_map(u16::to_le_bytes).collect()
                }
                StrictEncoding::Utf16Be => {
                    signed.encode_utf16().flat_map(u16::to_be_bytes).collect()
                }
                StrictEncoding::Utf32Le => signed
                    .chars()
                    .flat_map(|c| (c as u32).to_le_bytes())
                    .collect(),
                StrictEncoding::Utf32Be => signed
                    .chars()
                    .flat_map(|c| (c as u32).to_be_bytes())
                    .collect(),
                _ => unreachable!(),
            };
            for selection in [None, Some(codec)] {
                let (text, guess) = decode_strict(&bytes, selection).unwrap();
                assert_eq!(text, authored);
                assert_eq!(guess.label, codec.label());
                assert!(guess.had_bom);
            }
        }
        let plain = "ASCII 和中文。\r\n";
        assert_eq!(decode_strict(plain.as_bytes(), None).unwrap().0, plain);
        assert!(!decode_strict(plain.as_bytes(), None).unwrap().1.had_bom);
        assert_eq!(decode_strict(&[], None).unwrap().0, "");
    }

    #[test]
    fn strict_keeps_bom_authoritative_and_refuses_malformed_or_binary_input() {
        use StrictDecodeError::*;
        use StrictEncoding::*;
        assert_eq!(
            decode_strict(&[0xEF, 0xBB, 0xBF, 0xFF], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0xFF, 0xFE, 0x41], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0xFE, 0xFF, 0xD8, 0x00], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0, 0, 0xFE, 0xFF, 0, 0, 0], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0xFF, 0xFE, 0, 0, 0, 0xD8, 0, 0], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0, 0, 0xFE, 0xFF, 0, 0x11, 0, 0], None),
            Err(InvalidSequence)
        );
        assert_eq!(
            decode_strict(&[0xFF, 0xFE, 0, 0], Some(Utf16Le)),
            Err(ConflictingBom)
        );
        assert_eq!(
            decode_strict(&[0xFE, 0xFF, 0, 0x41], Some(Utf8)),
            Err(ConflictingBom)
        );
        assert_eq!(decode_strict(b"A\0B\0", None), Err(NulInText));
        assert_eq!(decode_strict(&[0xFE, 0xFF, 0, 0], None), Err(NulInText));
        assert_eq!(decode_strict(b"A\0B\0", Some(Utf16Le)).unwrap().0, "AB");
    }

    #[test]
    fn strict_legacy_requires_explicit_selection_and_never_guesses_or_replaces() {
        use StrictDecodeError::*;
        for (codec, text, provider) in [
            (StrictEncoding::Big5, "繁體正文", BIG5),
            (StrictEncoding::Gb18030, "简体正文", GB18030),
        ] {
            let (bytes, _, errors) = provider.encode(text);
            assert!(!errors);
            assert_eq!(decode_strict(&bytes, None), Err(EncodingRequired));
            let (decoded, guess) = decode_strict(&bytes, Some(codec)).unwrap();
            assert_eq!(decoded, text);
            assert_eq!(guess.label, codec.label());
            assert!(!guess.had_bom);
            assert_eq!(decode_strict(&[0x81], Some(codec)), Err(InvalidSequence));
        }
    }

    #[test]
    fn legacy_dispatches_the_detected_big5_label_to_big5() {
        // These known Big5 code units are not UTF-8 and favor Big5 over GB18030.
        let raw = b"\xA4\x40\xA4\xA4\xA4\x54\xA4\x57\xA4\x55";
        let authored = "一中三上下";
        assert_eq!(detect_encoding(raw).label, BIG5.name());
        let (text, guess) = decode(raw);
        assert_eq!(guess.label, BIG5.name());
        assert_eq!(text, authored);

        let mut malformed = raw.to_vec();
        malformed.push(0xFF);
        let (text, guess) = decode(&malformed);
        assert_eq!(guess.label, BIG5.name());
        assert_eq!(text, format!("{authored}\u{FFFD}"));
        assert_eq!(
            decode_strict(&malformed, Some(StrictEncoding::Big5)),
            Err(StrictDecodeError::InvalidSequence)
        );
    }
}
