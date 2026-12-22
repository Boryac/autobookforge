//! L2 离线词典 / 统计：内置成语/错别字词典、专有名词一致性、高频冗余（叠字 / 叠词 /
//! 叠标点）检测。纯离线、零网络。

use abf_ir::Span;

use crate::firewall::levenshtein;
use crate::offline_review::OfflineReviewRule;
use crate::patch::{ProofLevel, ProofPatch};
use crate::util::overlaps_any;

/// 内置成语/固定搭配错字表（错误 → 正确）。仅收录几乎无歧义的条目。
const IDIOMS: &[(&str, &str)] = &[
    ("迫不急待", "迫不及待"),
    ("按耐不住", "按捺不住"),
    ("谈笑风声", "谈笑风生"),
    ("一如继往", "一如既往"),
    ("再接再励", "再接再厉"),
    ("不容质疑", "不容置疑"),
    ("变本加利", "变本加厉"),
    ("既使如此", "即使如此"),
    ("不径而走", "不胫而走"),
    ("再所不惜", "在所不惜"),
    ("一股作气", "一鼓作气"),
    ("甘败下风", "甘拜下风"),
    ("川流不息", "川流不息"),
    ("走头无路", "走投无路"),
    ("一愁莫展", "一筹莫展"),
    ("名列前矛", "名列前茅"),
    ("自抱自弃", "自暴自弃"),
    ("金榜提名", "金榜题名"),
];

/// 不允许连续重复的常见单字（"的的"、"了了" 等几乎必为笔误）。
const NO_DOUBLE: &[char] = &[
    '的', '了', '是', '和', '与', '在', '就', '都', '很', '也', '又', '而', '并', '及', '或',
];

/// 重复标点（"。。"、"，，" 等）。
fn is_dup_punct(ch: char) -> bool {
    matches!(
        ch,
        '。' | '，'
            | '、'
            | '；'
            | '：'
            | '！'
            | '？'
            | '“'
            | '”'
            | '‘'
            | '’'
            | '.'
            | ','
            | '!'
            | '?'
    )
}

/// L2 扫描，产出词典 / 统计类补丁。
///
/// * `taken`：已被上游层占用的区间（避免重叠）；
/// * `regions`：受保护区；
/// * `terms`：专有名词表（用于一致性检测，可为空）。
pub fn run(
    text: &str,
    regions: &[Span],
    taken: &[Span],
    terms: &[String],
    next_id: &mut u32,
) -> Vec<ProofPatch> {
    run_review_tagged(text, regions, taken, terms, next_id)
        .into_iter().map(|(_, patch)| patch).collect()
}

pub(crate) fn run_review_tagged(
    text: &str, regions: &[Span], taken: &[Span], terms: &[String], next_id: &mut u32,
) -> Vec<(Option<OfflineReviewRule>, ProofPatch)> {
    let mut patches = Vec::new();
    let mut claimed: Vec<Span> = Vec::new();

    let free = |span: Span, claimed: &[Span]| -> bool {
        !overlaps_any(span, regions) && !overlaps_any(span, taken) && !overlaps_any(span, claimed)
    };

    // 1) 成语 / 固定搭配错字。
    for &(wrong, right) in IDIOMS {
        for (start, matched) in text.match_indices(wrong) {
            let span = Span::new(start, start + matched.len());
            if !free(span, &claimed) {
                continue;
            }
            patches.push((Some(OfflineReviewRule::IdiomTypo), ProofPatch::review(
                *next_id,
                span,
                wrong,
                right,
                ProofLevel::L2,
                "成语/固定搭配错字",
                0.99,
            )));
            *next_id += 1;
            claimed.push(span);
        }
    }

    // 2) 专有名词一致性：与规范名仅差 1 个编辑距离的近似写法。
    if !terms.is_empty() {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        for term in terms {
            let tchars: Vec<char> = term.chars().collect();
            let tl = tchars.len();
            if tl < 2 || chars.len() < tl {
                continue;
            }
            for i in 0..=(chars.len() - tl) {
                let window: Vec<char> = chars[i..i + tl].iter().map(|&(_, c)| c).collect();
                if window == tchars {
                    continue;
                }
                let last = chars[i + tl - 1];
                let span = Span::new(chars[i].0, last.0 + last.1.len_utf8());
                if !free(span, &claimed) {
                    continue;
                }
                // 仅在“近似且首字相同”时提示，降低误报。
                if window[0] == tchars[0]
                    && levenshtein(&window.iter().collect::<String>(), term) == 1
                {
                    patches.push((None, ProofPatch::review(
                        *next_id,
                        span,
                        text[span.start..span.end].to_string(),
                        term.clone(),
                        ProofLevel::L2,
                        "专有名词一致性（疑似笔误）",
                        0.8,
                    )));
                    *next_id += 1;
                    claimed.push(span);
                }
            }
        }
    }

    // 3) 高频冗余：叠字 / 叠词 / 叠标点。
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let (b, c) = chars[i];
        let end = b + c.len_utf8();
        let span = Span::new(b, end);

        // 叠标点 / 叠字：与前一字符相同且属禁用集合。
        if i > 0 {
            let prev = chars[i - 1].1;
            if prev == c && (is_dup_punct(c) || NO_DOUBLE.contains(&c)) && free(span, &claimed) {
                let reason = if is_dup_punct(c) {
                    "重复标点"
                } else {
                    "叠字笔误"
                };
                patches.push((Some(if is_dup_punct(c) { OfflineReviewRule::RepeatedPunctuation } else { OfflineReviewRule::RepeatedCharacter }), ProofPatch::strip(
                    *next_id,
                    span,
                    c.to_string(),
                    ProofLevel::L2,
                    reason,
                )));
                *next_id += 1;
                claimed.push(span);
            }
        }

        // 叠词：四字窗口形如 ABAB（且均为汉字）。
        if i + 4 <= chars.len()
            && chars[i].1 == chars[i + 2].1
            && chars[i + 1].1 == chars[i + 3].1
            && [chars[i].1, chars[i + 1].1].iter().all(|&x| is_han(x))
        {
            let last = chars[i + 3];
            let span = Span::new(chars[i + 2].0, last.0 + last.1.len_utf8());
            if free(span, &claimed) {
                patches.push((Some(OfflineReviewRule::RepeatedWord), ProofPatch::strip(
                    *next_id,
                    span,
                    text[span.start..span.end].to_string(),
                    ProofLevel::L2,
                    "叠词笔误（ABAB）",
                )));
                *next_id += 1;
                claimed.push(span);
                i += 3;
                i += 1;
                continue;
            }
        }
        i += 1;
    }

    patches
}

fn is_han(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixes_idiom_typo() {
        let mut id = 0;
        let text = "他迫不急待地出发了。";
        let patches = run(text, &[], &[], &[], &mut id);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].replacement.as_deref(), Some("迫不及待"));
    }

    #[test]
    fn strips_double_char_and_punct() {
        let mut id = 0;
        let text = "这是是好的。。";
        let patches = run(text, &[], &[], &[], &mut id);
        // “是是”去掉一个“是”，“。。”去掉一个“。”
        assert_eq!(patches.len(), 2, "patches={patches:?}");
    }

    #[test]
    fn term_consistency() {
        let mut id = 0;
        let text = "孙吾空大闹天宫，孙悟空很厉害。";
        let patches = run(text, &[], &[], &["孙悟空".to_string()], &mut id);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].replacement.as_deref(), Some("孙悟空"));
    }
}
