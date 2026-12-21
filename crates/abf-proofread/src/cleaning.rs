//! L1 确定性清洗：NFC 归一化、隐形/零宽字符与多余控制符清理、Mojibake 反向修复。
//!
//! 纯规则、可复现、零 AI。所有改动以 [`ProofPatch`] 形式给出，不直接写回原文。

use abf_ir::Span;
use unicode_normalization::UnicodeNormalization;

use crate::offline_review::OfflineReviewRule;
use crate::patch::{ProofLevel, ProofPatch};
use crate::util::{inside_any, overlaps_any};

/// L1 扫描全文，产出确定性清洗补丁。
///
/// `regions` 为受保护区（诗歌 / 代码 / ASCII 表等），区内不做任何改动。
pub fn run(text: &str, regions: &[Span], next_id: &mut u32) -> Vec<ProofPatch> {
    run_review_tagged(text, regions, next_id).into_iter().map(|(_, patch)| patch).collect()
}

pub(crate) fn run_review_tagged(
    text: &str, regions: &[Span], next_id: &mut u32,
) -> Vec<(Option<OfflineReviewRule>, ProofPatch)> {
    let mut patches = Vec::new();
    let mut offset = 0usize;
    for chunk in text.split_inclusive('\n') {
        // 分离行内容（去掉行尾换行符）。
        let content = chunk.trim_end_matches(['\n', '\r']);
        let content_start = offset;
        let content_end = content_start + content.len();
        offset += chunk.len();

        if content.is_empty() {
            continue;
        }
        // 整行落在受保护区 → 跳过。
        if inside_any(content_start, content_end, regions) {
            continue;
        }

        // A whole-line replacement also changes any embedded protected bytes.
        if !overlaps_any(Span::new(content_start, content_end), regions) {
            // 1) Mojibake 整行反向修复（优先级最高：先还原再谈其它）。
            if let Some(fixed) = repair_mojibake(content) {
                if fixed != content {
                    patches.push((Some(OfflineReviewRule::MojibakeCandidate), ProofPatch::review(
                        *next_id,
                        Span::new(content_start, content_end),
                        content,
                        fixed,
                        ProofLevel::L1,
                        "Mojibake 反向修复（UTF-8 误按 Latin-1/Windows-1252 解码）",
                        0.95,
                    )));
                    *next_id += 1;
                }
                continue;
            }

            // 2) NFC 归一化（整行）：合并分解序列（如 e + U+0301 → é）。
            //    仅当整行 NFC 结果与原文不同才产出整行替换补丁。
            let nfc_line: String = content.nfc().collect();
            if nfc_line != content {
                patches.push((None, ProofPatch::review(
                    *next_id,
                    Span::new(content_start, content_end),
                    content,
                    nfc_line,
                    ProofLevel::L1,
                    "Unicode NFC 归一化",
                    1.0,
                )));
                *next_id += 1;
                continue;
            }
        }

        // 3) 逐字符：隐形 / 零宽 / 控制符剥离。
        for (rel, ch) in content.char_indices() {
            let abs = content_start + rel;
            let end = abs + ch.len_utf8();
            let span = Span::new(abs, end);
            if overlaps_any(span, regions) {
                continue;
            }
            if is_invisible(ch) {
                patches.push((Some(OfflineReviewRule::InvisibleControlCandidate), ProofPatch::strip(
                    *next_id,
                    span,
                    ch.to_string(),
                    ProofLevel::L1,
                    format!("剥离隐形/零宽控制字符 U+{:04X}", ch as u32),
                )));
                *next_id += 1;
            }
        }
    }
    patches
}

/// 隐形 / 零宽 / 控制字符判定。
pub(crate) fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{200B}'..='\u{200F}' // 零宽空格..从右至左标记
            | '\u{202A}'..='\u{202E}' // 双向嵌入/覆盖
            | '\u{2060}'..='\u{2064}' // 词连接符等
            | '\u{2066}'..='\u{2069}' // 方向隔离
            | '\u{FEFF}' // BOM / 零宽不断行空格
            | '\u{00AD}' // 软连字符
            | '\u{180E}' // 蒙古文元音分隔符
    ) || (ch.is_control() && ch != '\t')
}

/// 尝试把一整行 Mojibake 还原为 UTF-8。
///
/// 典型成因：UTF-8 字节流被误按 Windows-1252 / Latin-1 解码。逆向：把码位还原为字节，
/// 再按 UTF-8 解码；只有当解码成功且结果含 CJK 时才算命中。
pub(crate) fn repair_mojibake(line: &str) -> Option<String> {
    if line.chars().count() < 2 {
        return None;
    }
    let mut bytes = Vec::with_capacity(line.len());
    let mut has_high = false;
    for ch in line.chars() {
        let b = char_to_cp1252_byte(ch)?;
        if b >= 0x80 {
            has_high = true;
        }
        bytes.push(b);
    }
    if !has_high {
        return None;
    }
    // 必须全部字符都落在“可疑区间”，否则可能误伤正常拉丁文。
    let all_suspect = line.chars().all(is_suspect_mojibake_char);
    if !all_suspect {
        return None;
    }
    let decoded = String::from_utf8(bytes).ok()?;
    if decoded.chars().any(is_cjk) && !line.chars().any(is_cjk) {
        Some(decoded)
    } else {
        None
    }
}

fn is_cjk(ch: char) -> bool {
    matches!(ch,
        '\u{4E00}'..='\u{9FFF}'   // CJK 统一表意
        | '\u{3400}'..='\u{4DBF}' // 扩展 A
        | '\u{3000}'..='\u{303F}' // CJK 标点
        | '\u{FF00}'..='\u{FFEF}' // 全角
    )
}

/// 可疑 Mojibake 字符：Latin-1 补充 / 扩展，以及 Windows-1252 的 0x80-0x9F 特殊符号。
fn is_suspect_mojibake_char(ch: char) -> bool {
    let u = ch as u32;
    (0x00A0..=0x024F).contains(&u)
        || char_to_cp1252_byte(ch).is_some_and(|b| (0x80..=0x9F).contains(&b))
}

/// Windows-1252 / Latin-1 码位 → 字节（逆向解码用）。ASCII 与 Latin-1 直接映射；
/// 0x80-0x9F 用 Windows-1252 的可见符号回映射。
pub(crate) fn char_to_cp1252_byte(ch: char) -> Option<u8> {
    let u = ch as u32;
    if u <= 0xFF {
        return Some(u as u8);
    }
    let b = match ch {
        '\u{20AC}' => 0x80, // €
        '\u{201A}' => 0x82, // ‚
        '\u{0192}' => 0x83, // ƒ
        '\u{201E}' => 0x84, // „
        '\u{2026}' => 0x85, // …
        '\u{2020}' => 0x86, // †
        '\u{2021}' => 0x87, // ‡
        '\u{02C6}' => 0x88, // ˆ
        '\u{2030}' => 0x89, // ‰
        '\u{0160}' => 0x8A, // Š
        '\u{2039}' => 0x8B, // ‹
        '\u{0152}' => 0x8C, // Œ
        '\u{017D}' => 0x8E, // Ž
        '\u{2018}' => 0x91, // ‘
        '\u{2019}' => 0x92, // ’
        '\u{201C}' => 0x93, // “
        '\u{201D}' => 0x94, // ”
        '\u{2022}' => 0x95, // •
        '\u{2013}' => 0x96, // –
        '\u{2014}' => 0x97, // —
        '\u{02DC}' => 0x98, // ˜
        '\u{2122}' => 0x99, // ™
        '\u{0161}' => 0x9A, // š
        '\u{203A}' => 0x9B, // ›
        '\u{0153}' => 0x9C, // œ
        '\u{017E}' => 0x9E, // ž
        '\u{0178}' => 0x9F, // Ÿ
        _ => return None,
    };
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> u32 {
        0
    }

    #[test]
    fn strips_zero_width() {
        let mut id = ids();
        let text = "正常\u{200B}文本";
        let patches = run(text, &[], &mut id);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].kind, crate::patch::PatchKind::Strip);
        assert_eq!(patches[0].span, Span::new("正常".len(), "正常".len() + 3));
    }

    #[test]
    fn repairs_mojibake() {
        // "中文" 的 UTF-8 字节被按 Windows-1252 解码后的样子。
        let mojibake = "\u{00E4}\u{00B8}\u{00AD}\u{00E6}\u{2013}\u{2021}";
        let fixed = repair_mojibake(mojibake);
        assert_eq!(fixed.as_deref(), Some("中文"));
    }

    #[test]
    fn nfc_normalizes_decomposed() {
        let mut id = ids();
        // "é" 分解形式 e + 组合重音符 U+0301。
        let text = "e\u{0301}";
        let patches = run(text, &[], &mut id);
        assert!(!patches.is_empty(), "应至少产生 NFC 补丁");
    }

    #[test]
    fn whole_line_repairs_never_cross_literal_protection() {
        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let literal = "\x60e\u{0301}\x60";
        let line = format!("{literal} 迫不急待\u{200B}。");
        let source = AuthorSource::new(line.as_str());
        let report = ProofreadEngine::run(&source, &ProofreadConfig::default(), None, None);
        assert_eq!(report.patches.len(), 2);
        let typo = line.find("迫不急待").unwrap();
        let hidden = line.find('\u{200B}').unwrap();
        assert!(report.patches.iter().any(|p| p.level == ProofLevel::L2
            && p.span == Span::new(typo, hidden)));
        assert!(report.patches.iter().any(|p| p.level == ProofLevel::L1
            && p.span == Span::new(hidden, hidden + 3)));
        assert!(report.patches.iter().all(|p| p.span.start >= literal.len()));
        assert_eq!(source.as_str().as_bytes(), line.as_bytes());

        let mojibake = "\u{00E4}\u{00B8}\u{00AD}\u{00E6}\u{2013}\u{2021}";
        let fixed = run(mojibake, &[], &mut 0);
        assert_eq!(fixed[0].replacement.as_deref(), Some("中文"));
        let partial = run(mojibake, &[Span::new(0, 2)], &mut 0);
        assert!(partial.iter().all(|p| p.span.start >= 2 && p.replacement.is_none()));
        let plain = run("e\u{0301}", &[], &mut 0);
        assert_eq!(plain[0].replacement.as_deref(), Some("é"));
    }


    #[test]
    fn protected_region_untouched() {
        let mut id = ids();
        let text = "正文\u{200B}内容";
        let regions = [Span::new(0, text.len())];
        let patches = run(text, &regions, &mut id);
        assert!(patches.is_empty());
    }
}
