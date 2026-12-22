//! Closed navigation grammar for one exact Workbench physical row body.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchNavigationRule {
    Exact,
    Expanded,
}

/// Classify only a complete row body. This does not edit a manuscript.
/// Callers own BOM, row terminators, context protections, and author review.
pub fn classify_workbench_navigation_row(body: &str) -> Option<WorkbenchNavigationRule> {
    if body.starts_with([' ', '\t']) || body.ends_with([' ', '\t']) {
        return None;
    }

    if let Some(controls) = triple(body.split('|').map(trim_horizontal)) {
        if controls == ["上一章", "目录", "下一章"]
            || controls
                .into_iter()
                .zip(["previous chapter", "table of contents", "next chapter"])
                .all(|(actual, expected)| english_control_eq(actual, expected))
        {
            return Some(WorkbenchNavigationRule::Exact);
        }
    }

    let brackets = triple(body.split([' ', '\t']).filter(|word| !word.is_empty()));
    if matches!(brackets, Some(["【上一章】", "【目录】", "【下一章】"] | ["[上一章]", "[目录]", "[下一章]"]))
        || triple(body.split(['|', '｜', '→']).map(trim_horizontal)) == Some(["上一页", "返回目录", "下一页"])
    {
        return Some(WorkbenchNavigationRule::Expanded);
    }

    None
}

fn trim_horizontal(part: &str) -> &str {
    part.trim_matches([' ', '\t'])
}

fn triple<'a>(mut parts: impl Iterator<Item = &'a str>) -> Option<[&'a str; 3]> {
    let controls = [parts.next()?, parts.next()?, parts.next()?];
    parts.next().is_none().then_some(controls)
}

fn english_control_eq(actual: &str, expected: &str) -> bool {
    // The browser policy uses Unicode simple case folding. Long s is the
    // only non-ASCII character that folds onto any letter in these literals.
    actual
        .chars()
        .map(|ch| if ch == 'ſ' { 's' } else { ch.to_ascii_lowercase() })
        .eq(expected.chars())
}

#[cfg(test)]
mod tests {
    use super::{classify_workbench_navigation_row as classify, WorkbenchNavigationRule::*};

    #[test]
    fn classifies_exact_navigation_in_workbench_order() {
        for row in [
            "上一章|目录|下一章",
            "上一章 \t|\t目录\t |下一章",
            "PREVIOUS CHAPTER | TABLE OF CONTENTS | NEXT CHAPTER",
            "previouſ chapter | table of contentſ | next chapter",
        ] {
            assert_eq!(classify(row), Some(Exact), "{row:?}");
        }
    }

    #[test]
    fn classifies_expanded_navigation_without_relaxing_exact_rule() {
        for row in [
            "【上一章】 【目录】 【下一章】",
            "[上一章]\t [目录] \t[下一章]",
            "上一页|返回目录|下一页",
            "上一页\t→ 返回目录 ｜\t下一页",
        ] {
            assert_eq!(classify(row), Some(Expanded), "{row:?}");
        }
    }

    #[test]
    fn holds_noncanonical_or_contextual_rows() {
        for row in [
            "", "上一章 | 目录 | 下一章\n", "上一章 | 目录 | 下一章\r\n",
            "上一章 | 目录 | 下一章\u{2028}", "\u{feff}上一章|目录|下一章",
            " 上一章|目录|下一章", "上一章|目录|下一章\t",
            "上一章\u{a0}|目录|下一章", "上一章|\u{3000}目录|下一章",
            "上一章｜目录｜下一章", "上一章|返回目录|下一章",
            "目录|上一章|下一章", "上一章|目录|目录|下一章", "返回目录",
            "【上一章】 [目录] 【下一章】", "【上一章】【目录】【下一章】",
            "【上一章】\u{a0}【目录】 【下一章】", "[上一章] [目录] [下一章] ",
            "上一页→目录→下一页", "上一页→返回目录→下一章", "上一页→返回目录→下一页→",
            "她指着上一章|目录|下一章说。", "“上一章|目录|下一章”",
            "previous chapter | table\tof contents | next chapter",
            "prevıous chapter | table of contents | next chapter",
        ] {
            assert_eq!(classify(row), None, "{row:?}");
        }
    }
}
