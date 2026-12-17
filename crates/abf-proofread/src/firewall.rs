//! 幻觉防火墙（Hallucination Firewall）。
//!
//! 所有来自“非确定性来源”（L3 模型 / L4 LLM / Editorial Skill）的文本改动，在进入
//! 叠加层之前都必须经过本防火墙：
//!
//! - **HTML 拦截**：出现 `<tag>` 直接拒绝——AI 不得直出 HTML；
//! - **删除保护**：非剥离操作却建议清空原文，拒绝；
//! - **膨胀 / 改写保护**：长度膨胀超阈值或编辑距离过大，判定为“重写原文”而非“精校”，
//!   降级人工；
//! - **语义漂移**：字符二元组 Jaccard 相似度低于阈值，降级人工复核。
//!
//! 判定结果分三档：[`Verdict::Pass`]（可自动采纳）、[`Verdict::Downgrade`]（转人工待审）、
//! [`Verdict::Reject`]（直接丢弃）。

use serde::{Deserialize, Serialize};

/// 防火墙阈值策略。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallPolicy {
    /// 最大编辑距离比（编辑距离 / 最大长度），超过即降级。
    pub max_edit_ratio: f32,
    /// 最短原文长度（字符）——低于该长度不做语义漂移判定。
    pub semantic_min_len: usize,
    /// 最小二元组相似度（低于即降级）。
    pub min_bigram_similarity: f32,
    /// 最大长度膨胀比（建议长度 / 原文长度），超过即拒绝。
    pub max_growth_ratio: f32,
}

impl Default for FirewallPolicy {
    fn default() -> Self {
        Self {
            max_edit_ratio: 0.85,
            semantic_min_len: 4,
            min_bigram_similarity: 0.10,
            max_growth_ratio: 3.0,
        }
    }
}

/// 防火墙判定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// 通过，可自动采纳。
    Pass,
    /// 可疑，降级为人工待审。
    Downgrade(String),
    /// 拒绝，直接丢弃。
    Reject(String),
}

impl Verdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, Verdict::Pass)
    }

    pub fn is_reject(&self) -> bool {
        matches!(self, Verdict::Reject(_))
    }

    /// 人类可读说明。
    pub fn reason(&self) -> Option<&str> {
        match self {
            Verdict::Pass => None,
            Verdict::Downgrade(r) | Verdict::Reject(r) => Some(r),
        }
    }
}

/// 字符级 Levenshtein 编辑距离。
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn bigrams(s: &str) -> std::collections::HashSet<(char, char)> {
    let chars: Vec<char> = s.chars().collect();
    let mut set = std::collections::HashSet::new();
    for w in chars.windows(2) {
        set.insert((w[0], w[1]));
    }
    set
}

/// 字符二元组 Jaccard 相似度（0..=1）。
pub fn bigram_jaccard(a: &str, b: &str) -> f32 {
    let sa = bigrams(a);
    let sb = bigrams(b);
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    let inter = sa.intersection(&sb).count();
    let union = sa.union(&sb).count();
    if union == 0 {
        1.0
    } else {
        inter as f32 / union as f32
    }
}

/// 是否含有 HTML 标签（`<tag ...>` / `</tag>`）。
pub fn contains_html(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // 形如 "<字母" 或 "</字母"。
            let mut j = i + 1;
            if j < bytes.len() && bytes[j] == b'/' {
                j += 1;
            }
            if j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                // 需存在闭合 '>'。
                if let Some(close) = s[i..].find('>') {
                    if close > 0 {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

/// 对一条文本改动执行防火墙判定。
///
/// - `original`：原文片段；
/// - `proposed`：建议文本（剥离操作为空串）；
/// - `is_strip`：是否为剥离操作（剥离允许置空）。
pub fn check(original: &str, proposed: &str, is_strip: bool, policy: &FirewallPolicy) -> Verdict {
    // 1) HTML 红线。
    if contains_html(proposed) {
        return Verdict::Reject("检测到 HTML 标签：AI 不得直出 HTML".into());
    }
    if is_strip {
        return Verdict::Pass;
    }
    // 2) 删除保护。
    if proposed.is_empty() && !original.is_empty() {
        return Verdict::Reject("建议为空：疑似误删原文".into());
    }
    let orig_len = original.chars().count().max(1);
    let prop_len = proposed.chars().count().max(1);
    // 3) 膨胀保护。
    let growth = prop_len as f32 / orig_len as f32;
    if growth > policy.max_growth_ratio {
        return Verdict::Reject(format!(
            "长度膨胀 {growth:.2}× 超阈值 {:.2}×：疑似扩写原文",
            policy.max_growth_ratio
        ));
    }
    // 4) 编辑距离保护。
    let dist = levenshtein(original, proposed);
    let edit_ratio = dist as f32 / orig_len.max(prop_len) as f32;
    if edit_ratio > policy.max_edit_ratio {
        return Verdict::Downgrade(format!(
            "编辑距离比 {edit_ratio:.2} 超阈值 {:.2}：改动过大，转人工",
            policy.max_edit_ratio
        ));
    }
    // 5) 语义漂移保护。
    if orig_len >= policy.semantic_min_len && prop_len >= 2 {
        let sim = bigram_jaccard(original, proposed);
        if sim < policy.min_bigram_similarity {
            return Verdict::Downgrade(format!(
                "二元组相似度 {sim:.2} 低于阈值 {:.2}：语义漂移，转人工",
                policy.min_bigram_similarity
            ));
        }
    }
    Verdict::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_fix_passes() {
        let v = check(
            "他来到了北京",
            "他来到了北京",
            false,
            &FirewallPolicy::default(),
        );
        assert!(v.is_pass());
        let v = check("其它事项", "其他事项", false, &FirewallPolicy::default());
        assert!(v.is_pass(), "v={v:?}");
    }

    #[test]
    fn html_is_rejected() {
        let v = check(
            "正文内容",
            "<p>正文内容</p>",
            false,
            &FirewallPolicy::default(),
        );
        assert!(v.is_reject());
    }

    #[test]
    fn deletion_is_rejected() {
        let v = check("正文内容", "", false, &FirewallPolicy::default());
        assert!(v.is_reject());
    }

    #[test]
    fn whole_rewrite_is_downgraded() {
        // 完全无关的替换 → 语义漂移 / 编辑距离过大，必须降级而非自动采纳。
        let v = check(
            "床前明月光疑是地上霜",
            "今天天气真不错我们出去玩吧",
            false,
            &FirewallPolicy::default(),
        );
        assert!(!v.is_pass(), "v={v:?}");
    }

    #[test]
    fn edit_distance_basics() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("", "abc"), 3);
        assert_eq!(levenshtein("中文", "中文"), 0);
    }
}
