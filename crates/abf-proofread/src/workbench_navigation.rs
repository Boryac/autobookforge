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

use abf_ir::Span;
use crate::cleaning::{inside_authored_multiline_quote, ProtectionIndex};

#[derive(Debug, Clone, Copy)]
pub enum WorkbenchNavigationMode<'a> {
    Conservative,
    Standard,
    Custom(&'a [&'a str]),
    Deep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchNavigationError {
    Source,
    Scope,
    Protection,
    Rule,
    UnsupportedMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkbenchNavigationProposal {
    pub row: usize,
    pub rule: WorkbenchNavigationRule,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq)]
pub struct WorkbenchNavigationPreview {
    pub proposals: Vec<WorkbenchNavigationProposal>,
    pub limited: bool,
}

/// Inspect complete rows without changing source, approving proposals, or reflowing text.
/// The scope and returned spans address original UTF-8 bytes.
pub fn preview_workbench_navigation(
    source: &str,
    scope: Span,
    mode: WorkbenchNavigationMode<'_>,
    protection: &[&str],
) -> Result<WorkbenchNavigationPreview, WorkbenchNavigationError> {
    use WorkbenchNavigationError as Error;
    let (exact, expanded) = match mode {
        WorkbenchNavigationMode::Conservative => (true, false),
        WorkbenchNavigationMode::Standard => (true, true),
        WorkbenchNavigationMode::Deep => return Err(Error::UnsupportedMode),
        WorkbenchNavigationMode::Custom(rules) => {
            let mut flags = (false, false);
            for &rule in rules {
                let enabled = match rule {
                    "nav-exact" => &mut flags.0,
                    "nav-expanded" => &mut flags.1,
                    _ => return Err(Error::Rule),
                };
                if std::mem::replace(enabled, true) {
                    return Err(Error::Rule);
                }
            }
            flags
        }
    };
    if source.is_empty() || source.len() > 256 * 1024 || source.contains('\0') {
        return Err(Error::Source);
    }
    if protection.len() > 20 || protection.iter().any(|term| {
        term.is_empty() || term.encode_utf16().count() > 120 || term.bytes().any(|b| b.is_ascii_control())
    }) {
        return Err(Error::Protection);
    }
    if scope.is_empty() || scope.len() > 128_000 || scope.slice(source).is_none() {
        return Err(Error::Scope);
    }
    let bom = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let body = &source[bom..];
    let mut start_ok = false;
    let mut end_ok = false;
    for (index, (start, _, end)) in physical_rows(body, bom).enumerate() {
        if index == 10_000 {
            return Err(Error::Source);
        }
        start_ok |= scope.start == start || (start == bom && scope.start == 0);
        end_ok |= scope.end == end;
    }
    if !start_ok || !end_ok {
        return Err(Error::Scope);
    }

    // Existing protection detection expects LF. Map only lone CR, preserving every byte offset.
    let lone_cr = |i: usize| body.as_bytes()[i] == b'\r' && body.as_bytes().get(i + 1) != Some(&b'\n');
    let mut projected = None;
    if (0..body.len()).any(lone_cr) {
        let mut bytes = body.as_bytes().to_vec();
        for (i, byte) in bytes.iter_mut().enumerate() {
            if lone_cr(i) {
                *byte = b'\n';
            }
        }
        projected = Some(String::from_utf8(bytes).expect("ASCII line terminator replacement preserves UTF-8"));
    }
    let protection_view = projected.as_deref().unwrap_or(body);
    let regions = crate::engine::detect_protect_regions(protection_view);
    let protected_regions = ProtectionIndex::new(&regions);
    let mut proposals = Vec::new();
    for (index, (start, body_end, end)) in physical_rows(body, bom).enumerate() {
        if start < scope.start || end > scope.end {
            continue;
        }
        if protected_regions.overlaps(Span::new(start - bom, end - bom)) {
            continue;
        }
        let row = &source[start..body_end];
        if protection.iter().any(|term| row.contains(term)) {
            continue;
        }
        let Some(rule) = classify_workbench_navigation_row(row) else { continue };
        if !match rule { WorkbenchNavigationRule::Exact => exact, WorkbenchNavigationRule::Expanded => expanded } {
            continue;
        }
        // Delimiters may lie outside the selected scope; check exact full-source offsets.
        if inside_authored_multiline_quote(protection_view, Span::new(start - bom, body_end - bom), &protected_regions) {
            continue;
        }
        if proposals.len() == 128 {
            return Ok(WorkbenchNavigationPreview { proposals, limited: true });
        }
        proposals.push(WorkbenchNavigationProposal { row: index + 1, rule, span: Span::new(start, end) });
    }
    Ok(WorkbenchNavigationPreview { proposals, limited: false })
}

fn physical_rows(body: &str, origin: usize) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let bytes = body.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        if i == bytes.len() {
            return None;
        }
        let start = i;
        let body_end = i + bytes[i..].iter().position(|c| matches!(c, b'\n' | b'\r')).unwrap_or(bytes.len() - i);
        i = match bytes.get(body_end..) {
            Some([b'\r', b'\n', ..]) => body_end + 2,
            Some([b'\r' | b'\n', ..]) => body_end + 1,
            _ => body_end,
        };
        Some((origin + start, origin + body_end, origin + i))
    })
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use WorkbenchNavigationMode::*;

    const NAV: &str = "上一章 | 目录 | 下一章";
    const ALT: &str = "【上一章】 【目录】 【下一章】";

    fn preview(s: &str, mode: WorkbenchNavigationMode<'_>, protection: &[&str]) -> Result<WorkbenchNavigationPreview, WorkbenchNavigationError> {
        preview_workbench_navigation(s, Span::new(0, s.len()), mode, protection)
    }

    #[test]
    fn original_byte_spans_modes_and_scope() {
        let source = format!("\u{feff}{NAV}\r\n\"{NAV}\" is the sign that the author describes.\n{ALT}\r\nordinary\r📚");
        let result = preview(&source, Standard, &[]).unwrap();
        assert_eq!(result.proposals, [
            WorkbenchNavigationProposal { row: 1, rule: WorkbenchNavigationRule::Exact, span: Span::new(3, 35) },
            WorkbenchNavigationProposal { row: 3, rule: WorkbenchNavigationRule::Expanded, span: Span::new(107, 153) },
        ]);
        assert_eq!(result.proposals[0].span.slice(&source), Some(format!("{NAV}\r\n").as_str()));
        assert_eq!(preview(&source, Conservative, &[]).unwrap().proposals, result.proposals[..1]);
        assert_eq!(preview(&source, Custom(&["nav-expanded"]), &[]).unwrap().proposals, result.proposals[1..]);
        assert_eq!(preview_workbench_navigation(&source, Span::new(107, 153), Standard, &[]).unwrap().proposals, result.proposals[1..]);
        for scope in [Span::new(107, 152), Span::new(1, 35), Span::new(35, source.len()-1), Span::empty(35)] {
            assert_eq!(preview_workbench_navigation(&source, scope, Standard, &[]), Err(WorkbenchNavigationError::Scope));
        }
        assert_eq!(preview(&source, Deep, &[]), Err(WorkbenchNavigationError::UnsupportedMode));
        for rules in [&["ascii-reflow"][..], &["nav-exact", "nav-exact"], &["unknown"]] {
            assert_eq!(preview(&source, Custom(rules), &[]), Err(WorkbenchNavigationError::Rule));
        }
        assert!(preview(&source, Custom(&[]), &[]).unwrap().proposals.is_empty());
    }

    #[test]
    fn full_source_protections_survive_bom_and_lone_cr_projection() {
        let fence = "\u{feff}~~~text\r";
        let protected_line = format!("{NAV}\r");
        let source = format!("{fence}{protected_line}~~~\r\\[\r{NAV}\r\\]\rA | B\r--- | ---\r{NAV}\r\r{ALT}");
        let inside = Span::new(fence.len(), fence.len() + protected_line.len());
        assert!(preview_workbench_navigation(&source, inside, Standard, &[]).unwrap().proposals.is_empty());
        let proposals = preview(&source, Standard, &[]).unwrap().proposals;
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].span.slice(&source), Some(ALT));
        assert!(preview(&format!("~~~\r{NAV}"), Standard, &[]).unwrap().proposals.is_empty());
        assert!(preview(&source, Standard, &["目录"]).unwrap().proposals.is_empty());
        let english = "previous chapter | table of contents | next chapter";
        assert_eq!(preview(english, Standard, &["NEXT"]).unwrap().proposals.len(), 1);
        assert!(preview(english, Standard, &["next"]).unwrap().proposals.is_empty());
    }

    #[test]
    fn authored_multiline_quotes_protect_canonical_navigation_even_outside_scope() {
        let start_quote = "\u{feff}Author reads \u{201c}the page aloud:\r\n\r";
        let quoted_exact = format!("{NAV}\r\n");
        let quoted_expanded = format!("{ALT}\r");
        let quote_tail = "End of quotation.\u{201d}\r\r\n~~~text\r\n\u{300c}Unmatched inside code\r\n~~~\r\n\r\n";
        let outside_exact = format!("{NAV}\r\n");
        let source = format!("{start_quote}{quoted_exact}\r{quoted_expanded}{quote_tail}{outside_exact}{ALT}");
        for (start, size) in [
            (start_quote.len(), quoted_exact.len()),
            (start_quote.len() + quoted_exact.len() + 1, quoted_expanded.len()),
        ] {
            let scope = Span::new(start, start + size);
            assert!(preview_workbench_navigation(&source, scope, Standard, &[]).unwrap().proposals.is_empty(),
                "the full source outside this quote-row scope carries the delimiters");
        }
        let review = preview(&source, Standard, &[]).unwrap();
        assert!(!review.limited);
        let exact_start = source.rfind(NAV).unwrap();
        let expanded_start = source.rfind(ALT).unwrap();
        assert_eq!(review.proposals.iter().map(|proposal| (proposal.rule, proposal.span)).collect::<Vec<_>>(), [
            (WorkbenchNavigationRule::Exact, Span::new(exact_start, exact_start + outside_exact.len())),
            (WorkbenchNavigationRule::Expanded, Span::new(expanded_start, source.len())),
        ]);
        assert_eq!(review.proposals[0].span.slice(&source), Some(outside_exact.as_str()));
        assert_eq!(review.proposals[1].span.slice(&source), Some(ALT));
    }

    #[test]
    fn bounds_report_only_actual_overflow() {
        let row = format!("{NAV}\n");
        let exactly = preview(&row.repeat(128), Standard, &[]).unwrap();
        assert_eq!(exactly.proposals.len(), 128);
        assert!(!exactly.limited);
        let over = preview(&row.repeat(129), Standard, &[]).unwrap();
        assert_eq!(over.proposals, exactly.proposals);
        assert!(over.limited);
        assert_eq!(preview(&"\n".repeat(10_001), Standard, &[]), Err(WorkbenchNavigationError::Source));
        assert_eq!(preview("abc\0", Standard, &[]), Err(WorkbenchNavigationError::Source));
        assert_eq!(preview(NAV, Standard, &[""]), Err(WorkbenchNavigationError::Protection));
        assert_eq!(preview(NAV, Standard, &["\u{7f}"]), Err(WorkbenchNavigationError::Protection));
        assert_eq!(preview(NAV, Standard, &[&"📚".repeat(61)]), Err(WorkbenchNavigationError::Protection));
    }
}
