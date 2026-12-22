//! L2 离线词典 / 统计：内置成语/错别字词典、专有名词一致性、高频冗余（叠字 / 叠词 /
//! 叠标点）检测。纯离线、零网络。

use std::collections::{BTreeMap, HashSet};

use abf_ir::Span;
use crate::cleaning::{reserve, L1CapacityError, ProposalBudget};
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

enum CanonicalMatch<'a> {
    None,
    Hold,
    Unique(&'a str),
}

fn canonical_match<'a>(window: &[(usize, char)], terms: &[&'a str]) -> CanonicalMatch<'a> {
    let mut unique = None;
    for &term in terms {
        // Equal Unicode-scalar lengths make edit distance one exactly one substitution.
        let differences = window.iter().zip(term.chars())
            .filter(|(source, canonical)| source.1 != *canonical)
            .take(2).count();
        match differences {
            0 => return CanonicalMatch::Hold,
            1 if unique.is_some() => return CanonicalMatch::Hold,
            1 => unique = Some(term),
            _ => {}
        }
    }
    unique.map_or(CanonicalMatch::None, CanonicalMatch::Unique)
}

fn canonical_candidates<'a>(
    chars: &[(usize, char)],
    terms: &'a [String],
    mut available: impl FnMut(Span) -> bool,
) -> Vec<(Span, &'a str)> {
    type ByLength<'a> = BTreeMap<usize, Vec<&'a str>>;
    let mut groups: BTreeMap<char, ByLength<'a>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for term in terms.iter().map(String::as_str) {
        if !seen.insert(term) {
            continue;
        }
        let mut scalars = term.chars();
        if let Some(first) = scalars.next() {
            let length = scalars.count() + 1;
            if (2..=chars.len()).contains(&length) {
                groups.entry(first).or_default().entry(length).or_default().push(term);
            }
        }
    }

    let mut proposals = Vec::new();
    let mut holds: Vec<Span> = Vec::new();
    for (i, &(start, first)) in chars.iter().enumerate() {
        let Some(lengths) = groups.get(&first) else { continue };
        for (&length, group) in lengths {
            let Some(window) = chars.get(i..i + length) else { break };
            let &(last, ch) = &window[length - 1];
            let span = Span::new(start, last + ch.len_utf8());
            match canonical_match(window, group) {
                CanonicalMatch::Hold => {
                    // Same-window exact/ambiguous terms also protect longer/shorter overlaps.
                    if let Some(last) = holds.last_mut().filter(|last| last.end >= span.start) {
                        last.end = last.end.max(span.end);
                    } else {
                        holds.push(span);
                    }
                }
                CanonicalMatch::Unique(term) if available(span) => proposals.push((span, term)),
                _ => {}
            }
        }
    }
    proposals.retain(|(span, _)| {
        let next = holds.partition_point(|held| held.end <= span.start);
        !holds.get(next).is_some_and(|held| held.overlaps(span))
    });
    proposals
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
    scan_review_tagged(text, regions, taken, terms, next_id, None)
        .expect("unbounded L2 scan cannot reach capacity")
}

pub(crate) fn run_with_budget(
    text: &str, regions: &[Span], taken: &[Span], terms: &[String], next_id: &mut u32,
    budget: &mut ProposalBudget,
) -> Result<Vec<ProofPatch>, L1CapacityError> {
    scan_review_tagged(text, regions, taken, terms, next_id, Some(budget))
        .map(|patches| patches.into_iter().map(|(_, patch)| patch).collect())
}

fn scan_review_tagged(
    text: &str, regions: &[Span], taken: &[Span], terms: &[String], next_id: &mut u32,
    mut budget: Option<&mut ProposalBudget>,
) -> Result<Vec<(Option<OfflineReviewRule>, ProofPatch)>, L1CapacityError> {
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
            const REASON: &str = "成语/固定搭配错字";
            reserve(&mut budget, wrong.len(), right.len(), REASON.len())?;
            patches.push((Some(OfflineReviewRule::IdiomTypo), ProofPatch::review(
                *next_id,
                span,
                wrong,
                right,
                ProofLevel::L2,
                REASON,
                0.99,
            )));
            *next_id += 1;
            claimed.push(span);
        }
    }

    // 2) Canonical terms: exact authored alternatives and competing edits stay untouched.
    if !terms.is_empty() {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let candidates = canonical_candidates(&chars, terms, |span| free(span, &claimed));
        let mut i = 0;
        while let Some(&(span, term)) = candidates.get(i) {
            let mut next = i + 1;
            let mut end = span.end;
            // Source-ordered connected overlaps are competing suggestions, not priority by input order.
            while let Some(&(other, _)) = candidates.get(next).filter(|(other, _)| other.start < end) {
                end = end.max(other.end);
                next += 1;
            }
            if next == i + 1 {
                const REASON: &str = "专有名词一致性（疑似笔误）";
                reserve(&mut budget, span.end - span.start, term.len(), REASON.len())?;
                patches.push((None, ProofPatch::review(
                    *next_id, span, &text[span.start..span.end], term,
                    ProofLevel::L2, REASON, 0.8,
                )));
                *next_id += 1;
                claimed.push(span);
            }
            i = next;
        }
    }

    // 3) 高频冗余：叠字 / 叠词 / 叠标点。
    // Repetition needs one previous scalar and at most four current scalars.
    let mut chars = text.char_indices();
    let mut window: [Option<(usize, char)>; 4] = std::array::from_fn(|_| chars.next());
    let mut previous = None;
    while let Some((b, c)) = window[0] {
        let end = b + c.len_utf8();
        let span = Span::new(b, end);

        // 叠标点 / 叠字：与前一字符相同且属禁用集合。
        if previous == Some(c) && (is_dup_punct(c) || NO_DOUBLE.contains(&c)) && free(span, &claimed) {
            let reason = if is_dup_punct(c) {
                "重复标点"
            } else {
                "叠字笔误"
            };
            reserve(&mut budget, c.len_utf8(), 0, reason.len())?;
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

        // 叠词：四字窗口形如 ABAB（且均为汉字）。
        if let [Some(_), Some((_, second)), Some((third_start, third)), Some((fourth_start, fourth))] = window {
            if c == third && second == fourth && is_han(c) && is_han(second) {
                let span = Span::new(third_start, fourth_start + fourth.len_utf8());
                if free(span, &claimed) {
                    const REASON: &str = "叠词笔误（ABAB）";
                    reserve(&mut budget, span.end - span.start, 0, REASON.len())?;
                    patches.push((Some(OfflineReviewRule::RepeatedWord), ProofPatch::strip(
                        *next_id,
                        span,
                        text[span.start..span.end].to_string(),
                        ProofLevel::L2,
                        REASON,
                    )));
                    *next_id += 1;
                    claimed.push(span);
                    // Keep the scalar immediately preceding the next scan position.
                    previous = Some(fourth);
                    window = std::array::from_fn(|_| chars.next());
                    continue;
                }
            }
        }
        previous = Some(c);
        window.rotate_left(1);
        window[3] = chars.next();
    }

    Ok(patches)
}

fn is_han(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}')
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn conflicting_canonical_targets_hold_and_declared_alternates_are_never_rewritten() {
        let text = "陆汇恩见了陆慧恩，陆惠恩也到了。陆慧思随后报到。";
        let at = text.find("陆慧思").unwrap();
        for terms in [
            vec!["陆慧恩".into(), "陆惠恩".into()],
            vec!["陆惠恩".into(), "陆慧恩".into(), "陆慧恩".into()],
        ] {
            let mut id = 1;
            let patches = run(text, &[], &[], &terms, &mut id);
            assert_eq!(patches.len(), 1, "{patches:?}");
            assert_eq!(patches[0].span, Span::new(at, at + "陆慧思".len()));
            assert_eq!(patches[0].original, "陆慧思");
            assert_eq!(patches[0].replacement.as_deref(), Some("陆慧恩"));
            assert_eq!(patches[0].status, crate::PatchStatus::Proposed);
        }
    }

    #[test]
    fn long_neutral_fixture_keeps_exact_pins_and_an_unambiguous_unprotected_term() {
        let mut text = "山谷有轻风。\r\n".repeat(8_000);
        let protected = Span::new(text.len(), text.len() + "陆慧思".len());
        text.push_str("陆慧思记录了第一行。\r\n");
        let taken = Span::new(text.len(), text.len() + "陆慧思".len());
        text.push_str("陆慧思记录了第二行。\r\n");
        let available = Span::new(text.len(), text.len() + "陆慧思".len());
        text.push_str("陆慧思记录了第三行。");
        let terms = ["陆慧恩", "陆惠恩", "陆慧恩", "沈梦庭"].map(str::to_owned);
        let start = std::time::Instant::now();
        let patches = run(&text, &[protected], &[taken], &terms, &mut 0);
        eprintln!("native canonical fixture: {} bytes, {:?}, {} proposals", text.len(), start.elapsed(), patches.len());
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].span, available);
        assert_eq!(patches[0].replacement.as_deref(), Some("陆慧恩"));
        assert_eq!(available.slice(&text), Some("陆慧思"));
    }


    #[test]
    fn shorter_correction_cannot_cross_a_longer_exact_canonical_name() {
        let text = "欧阳锋爵来访。";
        let terms = ["欧阳峰", "欧阳锋爵"].map(str::to_owned);
        let patches = run(text, &[], &[], &terms, &mut 0);
        assert!(patches.is_empty(), "{patches:?}");
    }

    #[test]
    fn overlapping_different_length_corrections_are_held_in_either_input_order() {
        let text = "陆慧思远来访。";
        for terms in [
            ["陆慧恩", "陆慧思近"].map(str::to_owned),
            ["陆慧思近", "陆慧恩"].map(str::to_owned),
        ] {
            assert!(run(text, &[], &[], &terms, &mut 0).is_empty());
        }
    }

    #[test]
    fn fixes_idiom_typo() {
        let mut id = 0;
        let text = "他迫不急待地出发了。";
        let patches = run(text, &[], &[], &[], &mut id);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].replacement.as_deref(), Some("迫不及待"));
    }

    #[test]
    fn repeated_rules_keep_exact_spans_ids_and_skip_after_claimed_abab() {
        use crate::{PatchKind, PatchStatus};

        let text = "🌊甲的甲的的，，A";
        let observe = |regions: &[Span], taken: &[Span]| {
            let mut next_id = 40;
            let rows = run_review_tagged(text, regions, taken, &[], &mut next_id);
            let exact: Vec<_> = rows.into_iter().map(|(rule, patch)| {
                assert_eq!(patch.kind, PatchKind::Strip);
                assert_eq!(patch.level, ProofLevel::L2);
                assert_eq!(patch.status, PatchStatus::Proposed);
                assert!(patch.replacement.is_none());
                assert_eq!(patch.span.slice(text), Some(patch.original.as_str()));
                (rule.unwrap(), patch.id, patch.span, patch.original)
            }).collect();
            (exact, next_id)
        };
        use OfflineReviewRule::{RepeatedCharacter, RepeatedPunctuation, RepeatedWord};
        assert_eq!(observe(&[], &[]), (vec![
            (RepeatedWord, 40, Span::new(10, 16), "甲的".to_owned()),
            (RepeatedCharacter, 41, Span::new(16, 19), "的".to_owned()),
            (RepeatedPunctuation, 42, Span::new(22, 25), "，".to_owned()),
        ], 43));
        assert_eq!(observe(&[Span::new(10, 13)], &[Span::new(22, 25)]), (vec![
            (RepeatedCharacter, 40, Span::new(16, 19), "的".to_owned()),
        ], 41));
    }

    #[test]
    fn repeated_rules_keep_short_and_exact_eof_matches() {
        use OfflineReviewRule::{RepeatedPunctuation, RepeatedWord};
        for (text, expected) in [
            ("", None),
            ("，", None),
            ("，，", Some((RepeatedPunctuation, Span::new(3, 6)))),
            ("甲的甲的", Some((RepeatedWord, Span::new(6, 12)))),
        ] {
            let mut next_id = 9;
            let rows = run_review_tagged(text, &[], &[], &[], &mut next_id);
            assert_eq!(rows.len(), usize::from(expected.is_some()), "{text:?}");
            assert_eq!(rows.first().map(|(rule, patch)| (rule.unwrap(), patch.span)), expected);
            assert_eq!(next_id, 9 + u32::from(expected.is_some()));
        }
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
