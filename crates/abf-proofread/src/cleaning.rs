//! L1 确定性清洗：NFC 归一化、隐形/零宽字符与多余控制符清理、Mojibake 反向修复。
//!
//! 纯规则、可复现、零 AI。所有改动以 [`ProofPatch`] 形式给出，不直接写回原文。

use abf_ir::Span;
use unicode_normalization::{is_nfc, UnicodeNormalization};

use crate::offline_review::OfflineReviewRule;
use crate::patch::{ProofLevel, ProofPatch};
use crate::util::{inside_any, overlaps_any};

/// L1 扫描全文，产出确定性清洗补丁。
///
/// `regions` 为受保护区（诗歌 / 代码 / ASCII 表等），区内不做任何改动。
pub fn run(text: &str, regions: &[Span], next_id: &mut u32) -> Vec<ProofPatch> {
    run_review_tagged(text, regions, next_id).into_iter().map(|(_, patch)| patch).collect()
}

/// Limits for a caller that explicitly requests bounded L1 proposals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum L1CapacityError {
    Count,
    PayloadBytes,
}

/// Scan with explicit limits on emitted proposals and their UTF-8 payloads.
/// A refusal returns no partial list. Unbounded callers retain their existing behavior.
pub fn run_with_capacity(
    text: &str, regions: &[Span], next_id: &mut u32, max_count: usize, max_payload_bytes: usize,
) -> Result<Vec<ProofPatch>, L1CapacityError> {
    let mut budget = ProposalBudget::new(max_count, max_payload_bytes);
    run_with_budget(text, regions, next_id, &mut budget)
}

pub(crate) fn run_with_budget(
    text: &str, regions: &[Span], next_id: &mut u32, budget: &mut ProposalBudget,
) -> Result<Vec<ProofPatch>, L1CapacityError> {
    scan_review_tagged(text, regions, next_id, Some(budget))
        .map(|patches| patches.into_iter().map(|(_, patch)| patch).collect())
}

pub(crate) struct ProposalBudget {
    count: usize,
    bytes: usize,
}

impl ProposalBudget {
    pub(crate) fn new(count: usize, bytes: usize) -> Self {
        Self { count, bytes }
    }
}

pub(crate) fn reserve(
    budget: &mut Option<&mut ProposalBudget>, original: usize, replacement: usize, reason: usize,
) -> Result<(), L1CapacityError> {
    let Some(budget) = budget else { return Ok(()); };
    if budget.count == 0 {
        return Err(L1CapacityError::Count);
    }
    let remaining = budget.bytes.checked_sub(original)
        .and_then(|bytes| bytes.checked_sub(replacement))
        .and_then(|bytes| bytes.checked_sub(reason))
        .ok_or(L1CapacityError::PayloadBytes)?;
    budget.count -= 1;
    budget.bytes = remaining;
    Ok(())
}

pub(crate) fn run_review_tagged(
    text: &str, regions: &[Span], next_id: &mut u32,
) -> Vec<(Option<OfflineReviewRule>, ProofPatch)> {
    scan_review_tagged(text, regions, next_id, None).expect("unbounded L1 scan cannot reach capacity")
}

// Immutable protection ranges are queried for every physical line, even when
// nothing can be emitted. A prefix maximum retains the existing existential
// predicates exactly, including nested, empty and reversed caller spans.
pub(crate) struct ProtectionIndex<'a> {
    regions: &'a [Span],
    prefix: Vec<Span>,
}

impl<'a> ProtectionIndex<'a> {
    pub(crate) fn new(regions: &'a [Span]) -> Self {
        const LINEAR_LIMIT: usize = 32;
        if regions.len() <= LINEAR_LIMIT {
            return Self { regions, prefix: Vec::new() };
        }
        let mut prefix = regions.to_vec();
        if !prefix.is_sorted_by_key(|span| span.start) {
            prefix.sort_unstable_by_key(|span| span.start);
        }
        let mut max_end = 0;
        for span in &mut prefix {
            max_end = max_end.max(span.end);
            span.end = max_end;
        }
        Self { regions, prefix }
    }

    fn contains(&self, start: usize, end: usize) -> bool {
        if self.prefix.is_empty() {
            return inside_any(start, end, self.regions);
        }
        let count = self.prefix.partition_point(|span| span.start <= start);
        count != 0 && self.prefix[count - 1].end >= end
    }

    pub(crate) fn overlaps(&self, query: Span) -> bool {
        if self.prefix.is_empty() {
            return overlaps_any(query, self.regions);
        }
        let count = self.prefix.partition_point(|span| span.start < query.end);
        count != 0 && self.prefix[count - 1].end > query.start
    }
}

fn scan_review_tagged(
    text: &str, regions: &[Span], next_id: &mut u32, mut budget: Option<&mut ProposalBudget>,
) -> Result<Vec<(Option<OfflineReviewRule>, ProofPatch)>, L1CapacityError> {
    let mut patches = Vec::new();
    let protection = ProtectionIndex::new(regions);
    let mut offset = 0usize;
    let mut lines = text.split_inclusive('\n').peekable();
    let mut preceding_blank = true;
    while let Some(chunk) = lines.next() {
        // 分离行内容（去掉行尾换行符）。
        let content = chunk.trim_end_matches(['\n', '\r']);
        let content_start = offset;
        let content_end = content_start + content.len();
        offset += chunk.len();
        let isolated = preceding_blank && lines.peek().map_or(true, |next| next.trim().is_empty());
        preceding_blank = content.trim().is_empty();

        if content.is_empty() || contains_http_literal(content) {
            continue;
        }
        // 整行落在受保护区 → 跳过。
        if protection.contains(content_start, content_end) {
            continue;
        }

        // Whole-line proposals claim every byte they replace. Do not normalize
        // substrings around protected spans; composition may cross their edges
        // (Unicode UAX #15, section 1.4).
        let line_span = Span::new(content_start, content_end);
        if !protection.overlaps(line_span) {
            // Isolated copied UI is a review proposal, never an automatic strip.
            if isolated {
                if let Some(reason) = copied_web_line(content)
                    .filter(|_| !inside_authored_multiline_quote(text, line_span, &protection))
                {
                    reserve(&mut budget, content.len(), 0, reason.len())?;
                    patches.push((None, ProofPatch::review(
                        *next_id,
                        line_span,
                        content,
                        "",
                        ProofLevel::L1,
                        reason,
                        0.9,
                    )));
                    *next_id += 1;
                    continue;
                }
            }

            if let Some(decoded_len) = mojibake_decoded_len(content) {
                const REASON: &str = "Mojibake 反向修复（UTF-8 误按 Latin-1/Windows-1252 解码）";
                reserve(&mut budget, content.len(), decoded_len, REASON.len())?;
                patches.push((Some(OfflineReviewRule::MojibakeCandidate), ProofPatch::review(
                    *next_id,
                    line_span,
                    content,
                    materialize_mojibake(content, decoded_len),
                    ProofLevel::L1,
                    REASON,
                    0.95,
                )));
                *next_id += 1;
                continue;
            }

            // Despite their name, some compatibility Han ideographs have
            // canonical mappings. Preserve lines containing those authored glyphs.
            if !is_nfc(content)
                && !content.chars().any(|character| {
                    matches!(character,
                        '\u{F900}'..='\u{FAFF}' | '\u{2F800}'..='\u{2FA1F}'
                    )
                })
            {
                const REASON: &str = "Unicode NFC 归一化";
                if budget.is_some() {
                    let bytes = content.nfc().try_fold(0usize, |len, scalar| len.checked_add(scalar.len_utf8()))
                        .ok_or(L1CapacityError::PayloadBytes)?;
                    reserve(&mut budget, content.len(), bytes, REASON.len())?;
                }
                patches.push((None, ProofPatch::review(
                    *next_id,
                    line_span,
                    content,
                    content.nfc().collect::<String>(),
                    ProofLevel::L1,
                    REASON,
                    1.0,
                )));
                *next_id += 1;
                continue;
            }
        }

        // 3) 逐字符：隐形 / 零宽 / 控制符剥离。
        for (rel, ch) in content.char_indices() {
            // Ordinary prose cannot emit a Strip; avoid a protected-region
            // scan for each non-candidate scalar.
            if !is_invisible(ch) {
                continue;
            }
            let abs = content_start + rel;
            let span = Span::new(abs, abs + ch.len_utf8());
            if protection.overlaps(span) {
                continue;
            }
            const REASON_PREFIX: &str = "剥离隐形/零宽控制字符 U+";
            let scalar = ch as u32;
            let hex_width = if scalar <= 0xffff { 4 } else if scalar <= 0xfffff { 5 } else { 6 };
            reserve(&mut budget, ch.len_utf8(), 0, REASON_PREFIX.len() + hex_width)?;
            patches.push((Some(OfflineReviewRule::InvisibleControlCandidate), ProofPatch::strip(
                *next_id,
                span,
                ch.to_string(),
                ProofLevel::L1,
                format!("{REASON_PREFIX}{scalar:04X}"),
            )));
            *next_id += 1;
        }
    }
    Ok(patches)
}

pub(crate) fn contains_http_literal(line: &str) -> bool {
    // Identify only an explicit scheme; do not parse, normalize, fetch, or
    // send the URL anywhere. Keep the entire physical line as authored.
    line.match_indices("://").any(|(separator, _)| {
        let bytes = line.as_bytes();
        if !line[separator + 3..]
            .chars()
            .next()
            .is_some_and(|ch| !ch.is_whitespace() && !ch.is_control())
        {
            return false;
        }
        [b"https".as_slice(), b"http".as_slice()]
            .into_iter()
            .any(|scheme| {
                separator.checked_sub(scheme.len()).is_some_and(|start| {
                    bytes[start..separator].eq_ignore_ascii_case(scheme)
                        && (start == 0
                            || !(bytes[start - 1].is_ascii_alphanumeric()
                                || matches!(bytes[start - 1], b'+' | b'-' | b'.')))
                })
            })
    })
}

fn exact_page_continuation(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("本章未完") else {
        return false;
    };
    let rest = rest.trim_start();
    let rest = rest
        .strip_prefix([',', '，', '!', '！'])
        .unwrap_or(rest)
        .trim_start();
    let rest = rest.strip_prefix('请').unwrap_or(rest);
    rest.strip_prefix("点击下一页继续阅读")
        .is_some_and(|suffix| matches!(suffix, "" | "。" | "!" | "！"))
}


pub(crate) fn inside_authored_multiline_quote(text: &str, candidate: Span, protection: &ProtectionIndex<'_>) -> bool {
    // Only consulted for an already exact copied control. Bound the extra work
    // and require an observed directional pair on either side of the row.
    const NEARBY_BYTES: usize = 4 * 1024;
    const NEARBY_LINES: usize = 12;
    let mut lo = candidate.start.saturating_sub(NEARBY_BYTES);
    let mut hi = candidate.end.saturating_add(NEARBY_BYTES).min(text.len());
    while !text.is_char_boundary(lo) {
        lo += 1;
    }
    while !text.is_char_boundary(hi) {
        hi -= 1;
    }
    if let Some((relative, _)) = text[lo..candidate.start].rmatch_indices('\n').nth(NEARBY_LINES) {
        lo += relative + 1;
    }
    if let Some((relative, _)) = text[candidate.end..hi].match_indices('\n').nth(NEARBY_LINES) {
        hi = candidate.end + relative;
    }

    let mut pairs = [(0, '\0'); 8];
    let mut depth = 0;
    for (relative, mark) in text[lo..hi].char_indices() {
        let at = lo + relative;
        let closer = match mark {
            '“' => '”',
            '「' => '」',
            '『' => '』',
            '”' | '」' | '』' => {
                if depth == 0 {
                    continue;
                }
                let (start, expected) = pairs[depth - 1];
                depth -= 1;
                if mark != expected {
                    depth = 0;
                } else if start < candidate.start && at >= candidate.end
                    && !protection.overlaps(Span::new(start, at + mark.len_utf8()))
                {
                    return true;
                }
                continue;
            }
            _ => continue,
        };
        if depth == pairs.len() {
            return false;
        }
        pairs[depth] = (at, closer);
        depth += 1;
    }
    false
}

fn copied_web_line(line: &str) -> Option<&'static str> {
    // Avoid preformatted/code-indented lines and keep open-ended prose, HTML,
    // citation material, and legitimate links outside the deliberate vocabulary.
    if line.len() > 192 || line.starts_with('\t') || line.starts_with("    ") {
        return None;
    }
    let line = line.trim();
    if exact_page_continuation(line) {
        return Some("疑似导入网页的继续阅读提示，建议人工核对后删除");
    }
    let mut controls = line.split(['|', '｜']).map(str::trim);
    if let (Some(previous), Some(index), Some(next), None) = (
        controls.next(),
        controls.next(),
        controls.next(),
        controls.next(),
    ) {
        if matches!(
            (previous, next),
            ("上一章", "下一章") | ("上一页", "下一页")
        ) && matches!(index, "目录" | "返回目录" | "返回书目")
        {
            return Some("疑似导入网页的整行导航，建议人工核对后删除");
        }
    }
    let promotion = ["【广告】", "[广告]", "【推广】", "[推广]"]
        .into_iter()
        .find_map(|label| line.strip_prefix(label))?
        .trim();
    let promotion = promotion.trim_end_matches(['。', '！', '!']).trim_end();
    if [
        "下载本站APP",
        "请下载本站APP",
        "关注本站公众号",
        "请关注本站公众号",
        "加入本站书友群",
    ]
    .into_iter()
    .any(|command| command.eq_ignore_ascii_case(promotion))
    {
        return Some("疑似导入网页的独立推广行，建议人工核对后删除");
    }
    None
}

/// 隐形 / 零宽 / 控制字符判定。
pub(crate) fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{200B}' // 零宽空格；保留 U+200C/U+200D 的文字与字形连接语义
            | '\u{200E}'..='\u{200F}' // 现有双向标记复核策略不变
            | '\u{202A}'..='\u{202E}' // 双向嵌入/覆盖
            | '\u{2060}' // 词连接符等
            | '\u{2066}'..='\u{2069}' // 方向隔离
            | '\u{FEFF}' // BOM / 零宽不断行空格
            | '\u{00AD}' // 软连字符
            // Keep U+2061..U+2064 math operators and the Mongolian
            // U+180E vowel separator: their absence can change meaning.
    ) || (ch.is_control() && ch != '\t')
}

/// 尝试把一整行 Mojibake 还原为 UTF-8。
///
/// 典型成因：UTF-8 字节流被误按 Windows-1252 / Latin-1 解码。逆向：把码位还原为字节，
/// 再按 UTF-8 解码；只有当解码成功且结果含 CJK 时才算命中。
fn mojibake_decoded_len(line: &str) -> Option<usize> {
    let mut chars = line.chars().peekable();
    let mut decoded_len = 0;
    let mut has_cjk = false;
    // Split at UTF-8 non-continuation bytes; the standard validator rejects
    // invalid leads, truncated scalars, overlong encodings, and surrogates.
    while let Some(first) = chars.next() {
        let mut bytes = [0; 4];
        bytes[0] = mojibake_byte(first)?;
        let mut len = 1;
        while let Some(byte) = chars.peek().copied().and_then(mojibake_byte)
            .filter(|byte| byte & 0b1100_0000 == 0b1000_0000)
        {
            *bytes.get_mut(len)? = byte;
            chars.next();
            len += 1;
        }
        let scalar = std::str::from_utf8(&bytes[..len]).ok()?;
        has_cjk |= scalar.chars().any(is_cjk);
        decoded_len += len;
    }
    // A CJK decode both implies high bytes and differs from its source.
    (has_cjk && !line.chars().any(is_cjk)).then_some(decoded_len)
}

fn mojibake_byte(ch: char) -> Option<u8> {
    is_suspect_mojibake_char(ch).then(|| char_to_cp1252_byte(ch)).flatten()
}

fn materialize_mojibake(line: &str, decoded_len: usize) -> String {
    let mut bytes = Vec::with_capacity(decoded_len);
    bytes.extend(line.chars().map(|ch| mojibake_byte(ch).expect("validated mojibake byte")));
    String::from_utf8(bytes).expect("validated mojibake UTF-8")
}

#[cfg(test)]
fn repair_mojibake(line: &str) -> Option<String> {
    mojibake_decoded_len(line).map(|len| materialize_mojibake(line, len))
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

    #[test]
    fn isolated_exact_page_continuation_is_proposed_and_never_preapplied() {
        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        for prompt in [
            "本章未完，点击下一页继续阅读",
            "本章未完 ! 请点击下一页继续阅读！",
            "本章未完点击下一页继续阅读。",
        ] {
            let text = format!("前章。\r\n\r\n{prompt}\r\n\r\n留在下一段。");
            let source = AuthorSource::new(text.as_str());
            let report = ProofreadEngine::run(
                &source,
                &ProofreadConfig {
                    levels: vec![ProofLevel::L1],
                    ..Default::default()
                },
                None,
                None,
            );
            assert_eq!(report.patches.len(), 1, "{prompt}");
            let patch = &report.patches[0];
            let start = text.find(prompt).unwrap();
            assert_eq!(patch.span, Span::new(start, start + prompt.len()));
            assert_eq!(patch.original, prompt);
            assert_eq!(patch.kind, crate::PatchKind::Review);
            assert_eq!(patch.status, crate::PatchStatus::Proposed);
            assert_eq!(report.to_overlay().apply(&source).unwrap(), text);
        }
    }

    #[test]
    fn quoted_literal_protected_and_nonisolated_continuation_is_not_a_candidate() {
        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let prompt = "本章未完，点击下一页继续阅读";
        for text in [
            format!("“{prompt}”"),
            format!("他说：\r\n{prompt}\r\n那是原书台词。"),
            format!("    {prompt}"),
            format!("{prompt}你同意吗？"),
            format!("> {prompt}"),
            format!("~~~\r\n\r\n{prompt}\r\n\r\n~~~"),
        ] {
            let source = AuthorSource::new(text.as_str());
            let report = ProofreadEngine::run(
                &source,
                &ProofreadConfig {
                    levels: vec![ProofLevel::L1],
                    ..Default::default()
                },
                None,
                None,
            );
            assert!(report.patches.is_empty(), "{text}");
        }
        let region = Span::new("本章".len(), "本章未".len());
        assert!(run(prompt, &[region], &mut ids()).is_empty());
    }

    #[test]
    fn preserves_exact_multilingual_http_literals_but_neighboring_prose_stays_eligible() {
        use crate::{ProofreadConfig, ProofreadEngine, ReviewConsole};
        use abf_ir::AuthorSource;

        let literal =
            "她抄录了 [札记](HTTPS://例子.测试/目录/cafe\u{0301}\u{200B}) 并留下署名A\u{0301}。";
        let bare = "http://example.invalid/শব্দ\u{200B}";
        let text = format!("{literal}\r\n\r\n{bare}\r\n\r\n正文e\u{0301}。\r\n");
        let source = AuthorSource::new(text.as_str());
        let report = ProofreadEngine::run(
            &source,
            &ProofreadConfig {
                levels: vec![ProofLevel::L1],
                ..Default::default()
            },
            None,
            None,
        );
        assert_eq!(report.patches.len(), 1);
        assert_eq!(report.patches[0].original, "正文e\u{0301}。");
        let mut console = ReviewConsole::new(source, report.patches);
        assert_eq!(console.effective_text().unwrap(), text);
        console.accept_all();
        assert_eq!(
            console.effective_text().unwrap(),
            format!("{literal}\r\n\r\n{bare}\r\n\r\n正文é。\r\n")
        );
        assert_eq!(console.source_text(), text);
    }


    #[test]
    fn matched_multiline_author_quotes_hold_copied_ui_but_not_the_real_scaffold_outside() {
        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let prompt = "本章未完，点击下一页继续阅读";
        let nav = "上一页｜返回目录｜下一页";
        let link = "原文资料：https://例子.测试/目录/cafe\u{0301}";
        let raw = format!(
            "她逐字念出：“先看「页脚」这一段。\r\n\r\n{prompt}\r\n\r\n{nav}\r\n\r\n{link}\r\n”她合上资料。\r\n\r\n{prompt}\r\n\r\n正文结束。"
        );
        let source = AuthorSource::new(raw.as_str());
        let report = ProofreadEngine::run(
            &source,
            &ProofreadConfig { levels: vec![ProofLevel::L1], ..Default::default() },
            None, None,
        );
        assert_eq!(report.patches.len(), 1, "{:?}", report.patches);
        let at = raw.rfind(prompt).unwrap();
        assert_eq!(report.patches[0].span, Span::new(at, at + prompt.len()));
        assert_eq!(report.patches[0].status, crate::PatchStatus::Proposed);
        assert_eq!(report.to_overlay().apply(&source).unwrap(), raw);
    }

    #[test]
    fn unmatched_separate_or_code_quote_delimiters_do_not_hold_an_unrelated_candidate() {
        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let ad = "【广告】下载本站APP！";
        for raw in [
            format!("她写了未闭合的『引文。\n\n{ad}\n\n承接正文。"),
            format!("引文“旧记录。\n\n{ad}\n\n异种的结束」"),
            format!("她说：“上一段。”\n\n{ad}\n\n「这是另一段。」"),
            format!("~~~text\n“仅供技术演示\n~~~\n\n{ad}\n\n正文的末尾。”"),
        ] {
            let source = AuthorSource::new(raw.as_str());
            let report = ProofreadEngine::run(
                &source,
                &ProofreadConfig { levels: vec![ProofLevel::L1], ..Default::default() },
                None, None,
            );
            assert_eq!(report.patches.len(), 1, "{raw}");
            assert_eq!(report.patches[0].original, ad);
        }
    }

    fn ids() -> u32 {
        0
    }


    #[test]
    fn preserves_join_controls_in_authored_script_and_emoji_but_proposes_plain_zwsp() {
        use crate::{PatchStatus, ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let raw = "می\u{200C}روم 👩\u{200D}🔬 正常\u{200B}文本\r\n";
        let source = AuthorSource::new(raw);
        let config = ProofreadConfig {
            levels: vec![ProofLevel::L1],
            ..Default::default()
        };
        let mut report = ProofreadEngine::run(&source, &config, None, None);
        assert_eq!(report.patches.len(), 1);
        let plain_zwsp = raw.find('\u{200B}').unwrap();
        let patch = &mut report.patches[0];
        assert_eq!(patch.span, Span::new(plain_zwsp, plain_zwsp + '\u{200B}'.len_utf8()));
        assert_eq!(patch.original, "\u{200B}");
        patch.status = PatchStatus::Accepted;
        assert_eq!(report.to_overlay().apply(&source).unwrap(), raw.replace('\u{200B}', ""));
        assert_eq!(source.as_str(), raw);
    }

    #[test]
    fn preserves_invisible_math_operators_and_mongolian_vowel_separator() {
        use crate::{PatchStatus, ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        // Unicode Core Specification §13.4 Figure 13-10: both qana spellings
        // have different lexical meanings; removing MVS is not whitespace cleanup.
        let raw = concat!(
            "f\u{2061}(x), x\u{2062}y, a_(i\u{2063}j), 3\u{2064}½。\r\n",
            "\u{182C}\u{1820}\u{1828}\u{180E}\u{1820} / \u{182C}\u{1820}\u{1828}\u{1820}。\r\n",
            "正常\u{200B}文本。\r\n",
        );
        let source = AuthorSource::new(raw);
        let config = ProofreadConfig { levels: vec![ProofLevel::L1], ..Default::default() };
        let mut report = ProofreadEngine::run(&source, &config, None, None);
        assert_eq!(report.patches.len(), 1);
        let zwsp = raw.find('\u{200B}').unwrap();
        let patch = &mut report.patches[0];
        assert_eq!(patch.span, Span::new(zwsp, zwsp + '\u{200B}'.len_utf8()));
        assert_eq!(patch.original, "\u{200B}");
        patch.status = PatchStatus::Accepted;
        assert_eq!(report.to_overlay().apply(&source).unwrap(), raw.replace('\u{200B}', ""));
        assert_eq!(source.as_str(), raw);
    }
    #[test]
    fn bounded_l1_rejects_before_the_next_owned_proposal_and_never_returns_partial_rows() {
        let normal = format!("Safe line {}.", "\u{200b}".repeat(4096));
        let mut legacy_id = 1;
        let expected = run(&normal, &[], &mut legacy_id);
        assert_eq!(expected.len(), 4096);
        let exact_bytes: usize = expected.iter().map(|patch| {
            patch.original.len() + patch.replacement.as_ref().map_or(0, String::len) + patch.reason.len()
        }).sum();
        let mut bounded_id = 1;
        assert_eq!(run_with_capacity(&normal, &[], &mut bounded_id, 4096, exact_bytes), Ok(expected));
        assert_eq!(bounded_id, legacy_id);

        let larger = format!("{normal}\u{200b}");
        let mut overflow_id = 1;
        assert!(matches!(run_with_capacity(&larger, &[], &mut overflow_id, 4096, usize::MAX), Err(L1CapacityError::Count)),
            "candidate 4097 must be refused");
        assert_eq!(overflow_id, 4097);

        let single = "A\u{200b}B";
        let mut single_id = 1;
        let ordinary = run(single, &[], &mut single_id);
        let cost = ordinary[0].original.len() + ordinary[0].reason.len();
        let mut byte_id = 1;
        assert_eq!(run_with_capacity(single, &[], &mut byte_id, 1, cost - 1), Err(L1CapacityError::PayloadBytes));
        assert_eq!(byte_id, 1);

        let fence = format!("```txt\n{larger}\n```\n");
        let protected = crate::engine::detect_protect_regions(&fence);
        let mut protected_id = 1;
        assert_eq!(run_with_capacity(&fence, &protected, &mut protected_id, 0, 0), Ok(vec![]));
        assert_eq!(protected_id, 1);
    }

    #[test]
    fn protection_index_matches_legacy_predicates_at_all_small_endpoints() {
        let seed = [
            Span::new(28, 29), Span::new(12, 5), Span::new(20, 20),
            Span::new(2, 15), Span::new(2, 8), Span::new(13, 14),
            Span::new(8, 12), Span::new(23, 25),
        ];
        let large: Vec<_> = (0..11).flat_map(|_| seed).collect();
        for regions in [&[][..], &seed[..], &large[..]] {
            let index = ProtectionIndex::new(regions);
            for start in 0..=32 {
                for end in 0..=32 {
                    let query = Span::new(start, end);
                    assert_eq!(index.overlaps(query), overlaps_any(query, regions), "{query:?}");
                    assert_eq!(index.contains(start, end), inside_any(start, end, regions), "{query:?}");
                }
            }
        }
    }

    #[test]
    fn indexed_l1_keeps_unsorted_protected_rows_and_exact_visible_proposals() {
        let mut raw = String::new();
        let mut expected_rows = 0;
        for _ in 0..512 {
            raw.push_str("Ordinary prose.\r\n");
            raw.push_str("Code: \x60e\u{0301}\u{200b}\x60.\r\n");
            expected_rows += 1;
        }
        let ad = "\u{3010}\u{5e7f}\u{544a}\u{3011}\u{4e0b}\u{8f7d}\u{672c}\u{7ad9}APP\u{ff01}";
        raw.push_str(&format!(
            "\r\n\u{201c}Author quote.\r\n\r\n{ad}\r\n\r\nEnd quote.\u{201d}\r\n\r\n{ad}\r\n\r\nPlain e\u{0301}.\r\nPlain A\u{200b}B.\r\n"
        ));
        let mut regions = crate::engine::detect_protect_regions(&raw);
        assert_eq!(regions.len(), expected_rows);
        regions.reverse(); // Public callers are not required to supply sorted protection.
        let mut id = 100;
        let patches = run_with_capacity(&raw, &regions, &mut id, 3, 4096).unwrap();
        assert_eq!(id, 103);
        let expected = [ad, "Plain e\u{0301}.", "\u{200b}"];
        assert_eq!(patches.len(), expected.len());
        for (patch, original) in patches.iter().zip(expected) {
            let at = raw.rfind(original).unwrap();
            assert_eq!(patch.span, Span::new(at, at + original.len()));
            assert_eq!(patch.original, original);
        }
        assert_eq!(patches[1].replacement.as_deref(), Some("Plain \u{00e9}."));
        assert_eq!(patches[2].kind, crate::PatchKind::Strip);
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
    fn mojibake_preserves_exact_capacity_and_rejects_late_invalid_utf8() {
        let valid = "ä½ å¥½".repeat(4096);
        let original = run(&valid, &[], &mut 1);
        assert_eq!(original.len(), 1);
        let patch = &original[0];
        let decoded = "你好".repeat(4096);
        assert_eq!(patch.replacement.as_deref(), Some(decoded.as_str()));
        assert_eq!(patch.span, Span::new(0, valid.len()));
        let cost = patch.original.len() + decoded.len() + patch.reason.len();
        assert_eq!(run_with_capacity(&valid, &[], &mut 1, 1, cost), Ok(original));
        assert_eq!(
            run_with_capacity(&valid, &[], &mut 1, 1, cost - 1),
            Err(L1CapacityError::PayloadBytes),
        );

        // A suspicious prefix must not allocate/emit a repair merely because
        // one earlier scalar could be recovered; the entire line must decode.
        for invalid_tail in ["Â", "ÿ", "A"] {
            let invalid = format!("{valid}{invalid_tail}");
            assert_eq!(repair_mojibake(&invalid), None);
            assert_eq!(run_with_capacity(&invalid, &[], &mut 1, 0, 0), Ok(vec![]));
        }

        assert_eq!(repair_mojibake("éclair"), None);
        assert_eq!(repair_mojibake("æµ‹è¯•").as_deref(), Some("测试"));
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

    #[test]
    fn copied_web_controls_require_review_and_preserve_heading_and_crlf_boundaries() {
        let nav = "上一章 | 返回目录 | 下一章";
        let promotion = "【广告】下载本站App！";
        let source = format!(
            "第一章\r\n\r\n{nav}\r\n\r\n正文。\r\n\r\n{promotion}\r\n\r\n第二章\r\n下一段。"
        );
        let mut id = ids();
        let patches = run(&source, &[], &mut id);
        assert_eq!(patches.len(), 2);
        assert_eq!(patches[0].original, nav);
        assert_eq!(patches[1].original, promotion);
        let mut updated = source.clone();
        for patch in patches.iter().rev() {
            assert_eq!(patch.kind, crate::patch::PatchKind::Review);
            assert_eq!(patch.status, crate::patch::PatchStatus::Proposed);
            assert_eq!(patch.replacement.as_deref(), Some(""));
            assert_eq!(&source[patch.span.start..patch.span.end], patch.original);
            updated.replace_range(patch.span.start..patch.span.end, "");
        }
        assert_eq!(updated, source.replace(nav, "").replace(promotion, ""));
        assert!(updated.starts_with("第一章\r\n"));
        assert!(updated.ends_with("第二章\r\n下一段。"));
    }

    #[test]
    fn preserves_quoted_and_contextual_controls_code_citations_and_links() {
        let source = concat!(
            "他说：\n上一章 | 目录 | 下一章\n那是书中的台词。\n\n",
            "“上一页 | 返回目录 | 下一页”\n\n",
            "> 【广告】下载本站APP\n\n",
            "    【广告】下载本站APP\n\n",
            "| 上一章 | 目录 | 下一章 |\n\n",
            "上一章 | 目录 | 下一页\n\n",
            "【广告】案例见[参考资料](https://example.invalid/reference)。\n\n",
            "[上一章](previous.xhtml) | [返回目录](toc.xhtml) | [下一章](next.xhtml)\n\n",
            "https://example.invalid/reference\n\n",
            "点击这里查阅完整引文。\n\n",
            "【广告】下载本站APP：https://example.invalid/reference\n\n",
            "章末讨论：请关注本站公众号。"
        );
        assert!(run(source, &[], &mut ids()).is_empty());
    }

    #[test]
    fn skip_any_partial_protection_and_match_explicit_page_controls_at_eof() {
        let source = "上一页｜目录｜下一页";
        let regions = [Span::new("上".len(), "上一".len())];
        assert!(run(source, &regions, &mut ids()).is_empty());
        let patches = run(source, &[], &mut ids());
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].span, Span::new(0, source.len()));
    }

    #[test]
    fn partial_protection_blocks_whole_line_nfc_without_disabling_safe_edits() {
        use crate::{ProofreadConfig, ProofreadEngine, ReviewConsole};
        use abf_ir::AuthorSource;

        let text = "前e\u{0301}后\u{200B}\r\n另一行e\u{0301}。\r\n";
        let mark = "前e".len();
        let region = Span::new(mark, mark + '\u{0301}'.len_utf8());
        let cfg = ProofreadConfig {
            levels: vec![ProofLevel::L1],
            protect_regions: vec![region],
            ..Default::default()
        };
        let source = AuthorSource::new(text);
        let report = ProofreadEngine::run(&source, &cfg, None, None);
        assert_eq!(report.patches.len(), 2);
        assert!(report
            .patches
            .iter()
            .all(|patch| !patch.span.overlaps(&region)));
        let mut console = ReviewConsole::new(source, report.patches);
        assert_eq!(console.effective_text().unwrap(), text);
        console.accept_all();
        assert_eq!(
            console.effective_text().unwrap(),
            "前e\u{0301}后\r\n另一行é。\r\n"
        );
        assert_eq!(console.source_text(), text);
    }

    #[test]
    fn partial_protection_blocks_whole_line_mojibake_repair() {
        let text = "\u{00E4}\u{00BD}\u{00A0}\u{00E5}\u{00A5}\u{00BD}";
        assert_eq!(repair_mojibake(text).as_deref(), Some("你好"));
        let protected = Span::new(0, '\u{00E4}'.len_utf8());
        assert!(run(text, &[protected], &mut ids()).is_empty());
        assert_eq!(run(text, &[], &mut ids()).len(), 1);
    }

    #[test]
    fn nfc_does_not_unify_authored_compatibility_ideographs() {
        for glyph in ['\u{F900}', '\u{2F800}'] {
            let exact = format!("{glyph}e\u{0301}");
            assert_ne!(exact.nfc().collect::<String>(), exact);
            assert!(run(&exact, &[], &mut ids()).is_empty());
        }
        assert!(run("Ａﬁ", &[], &mut ids()).is_empty());
    }

    #[test]
    fn large_l1_preserves_exact_findings_and_protections() {
        use std::time::Instant;

        use crate::{ProofreadConfig, ProofreadEngine};
        use abf_ir::AuthorSource;

        let mut text = String::new();
        let mut protect_regions = Vec::new();
        let line = "雨".repeat(10_000);
        for index in 0..200 {
            if index < 128 {
                protect_regions.push(Span::new(text.len(), text.len() + '雨'.len_utf8()));
            }
            text.push_str(&line);
            text.push('\n');
        }

        text.push('\n');
        let navigation = "上一章 | 返回目录 | 下一章";
        for index in 0..2_000 {
            if index % 10 == 0 {
                protect_regions.push(Span::new(text.len(), text.len() + '上'.len_utf8()));
            }
            text.push_str(navigation);
            text.push_str("\n\n");
        }
        let zero = '\u{200B}';
        let protected_start = text.len() + '甲'.len_utf8();
        protect_regions.push(Span::new(
            protected_start,
            protected_start + zero.len_utf8(),
        ));
        text.push_str("甲\u{200B}乙\n丁\u{200B}戊\n");

        let source = AuthorSource::new(text);
        let cfg = ProofreadConfig {
            levels: vec![ProofLevel::L1],
            protect_regions,
            ..Default::default()
        };
        let started = Instant::now();
        let report = ProofreadEngine::run(&source, &cfg, None, None);
        let elapsed = started.elapsed();
        eprintln!(
            "L1 debug native: {} UTF-8 bytes, {} protected ranges, {} proposals, {} ms",
            source.len(),
            cfg.protect_regions.len(),
            report.stats.total,
            elapsed.as_millis()
        );

        assert_eq!(report.stats.scanned_bytes, source.len());
        assert_eq!(report.stats.by_level, [1_801, 0, 0, 0]);
        assert_eq!(report.patches.len(), 1_801);
        for patch in &report.patches[..1_800] {
            assert_eq!(patch.kind, crate::patch::PatchKind::Review);
            assert_eq!(patch.original, navigation);
            assert_eq!(source.slice(patch.span), Some(navigation));
        }
        let strip = report.patches.last().unwrap();
        assert_eq!(strip.kind, crate::patch::PatchKind::Strip);
        assert_eq!(strip.original, zero.to_string());
        let expected_strip = source.as_str().rfind(zero).unwrap();
        assert_eq!(
            strip.span,
            Span::new(expected_strip, expected_strip + zero.len_utf8())
        );
        assert!(report.patches.iter().all(|patch| {
            patch.status == crate::patch::PatchStatus::Proposed
                && !overlaps_any(patch.span, &cfg.protect_regions)
        }));
        assert!(report.to_overlay().is_empty());
    }
}
