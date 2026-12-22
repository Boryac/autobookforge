//! Fix Bus 执行器：把体检报告中的 `risk=low` 结构化修复建议真正落到 [`Book`] 上。
//!
//! 修复严格按诊断的 `location.node`（`chapter[i].block[j]`）定位到具体块，动作与
//! `checks.rs` 产出的建议一一对应；执行后重新体检即可收敛对应诊断。

use serde::{Deserialize, Serialize};

use crate::center::GateReport;
use crate::diagnostic::{Diagnostic, SuggestedFix};
use abf_ir::{Block, Book};

/// 一键自动修复的执行摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixOutcome {
    /// 成功执行的修复条数。
    pub applied: usize,
    /// 跳过或失败的修复条数。
    pub skipped: usize,
    /// 每条修复的人类可读结果。
    pub details: Vec<String>,
}

/// CJK 语境半角标点 → 全角（与 `checks.rs` 的 `HALFWIDTH_PUNCT` 保持同一集合）。
fn halfwidth_to_fullwidth(c: char) -> Option<char> {
    match c {
        ',' => Some('，'),
        ';' => Some('；'),
        ':' => Some('：'),
        '!' => Some('！'),
        '?' => Some('？'),
        '(' => Some('（'),
        ')' => Some('）'),
        _ => None,
    }
}

/// 解析诊断定位节点 `chapter[i].block[j]`。
fn parse_block_path(node: &str) -> Option<(usize, usize)> {
    let rest = node.strip_prefix("chapter[")?;
    let close = rest.find(']')?;
    let ci: usize = rest[..close].parse().ok()?;
    let rest = rest[close + 1..].strip_prefix(".block[")?;
    let bi: usize = rest.strip_suffix(']')?.parse().ok()?;
    Some((ci, bi))
}

fn normalize_punct_block(block: &mut Block, chars: &[char]) -> usize {
    // 仅处理 CJK 语境（与检查器的判定条件一致，保证修复后诊断收敛）。
    let has_cjk = block.text.chars().any(|c| {
        matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
    });
    if !has_cjk {
        return 0;
    }
    let mut n = 0usize;
    block.text = block
        .text
        .chars()
        .map(|c| {
            let should = chars.is_empty() || chars.contains(&c);
            if should {
                if let Some(full) = halfwidth_to_fullwidth(c) {
                    n += 1;
                    return full;
                }
            }
            c
        })
        .collect();
    n
}

impl FixBusExec {
    /// 执行一条诊断携带的单个修复建议，返回实际替换的字符数。
    pub fn apply(book: &mut Book, diag: &Diagnostic, fix: &SuggestedFix) -> Result<usize, String> {
        if fix.risk != "low" {
            return Err(format!("动作 {} 风险为 {}，不允许自动执行", fix.action, fix.risk));
        }
        let node = diag
            .location
            .node
            .as_deref()
            .ok_or_else(|| format!("诊断 {} 缺少可定位节点", diag.code))?;
        let (ci, bi) =
            parse_block_path(node).ok_or_else(|| format!("无法解析块定位: {node}"))?;
        let block = book
            .chapters
            .get_mut(ci)
            .and_then(|c| c.blocks.get_mut(bi))
            .ok_or_else(|| format!("修复定位越界: {node}"))?;
        match fix.action.as_str() {
            "normalize_punct" => {
                let chars: Vec<char> = fix
                    .params
                    .get("chars")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .filter_map(|s| s.chars().next())
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(normalize_punct_block(block, &chars))
            }
            other => Err(format!("未支持的修复动作: {other}")),
        }
    }

    /// 一键自动修复：执行体检报告中全部 `risk=low` 修复。
    pub fn auto_fix(book: &mut Book, gate: &GateReport) -> FixOutcome {
        let mut out = FixOutcome::default();
        for diag in &gate.diagnostics {
            if !diag.auto_fixable {
                continue;
            }
            for fix in &diag.suggested_fixes {
                if fix.risk != "low" {
                    continue;
                }
                match Self::apply(book, diag, fix) {
                    Ok(n) => {
                        out.applied += 1;
                        out.details.push(format!("{}: {}（替换 {n} 处）", diag.code, fix.action));
                    }
                    Err(e) => {
                        out.skipped += 1;
                        out.details.push(format!("{}: 跳过（{e}）", diag.code));
                    }
                }
            }
        }
        out
    }
}

/// Fix Bus 执行器（与 [`crate::FixBus`] 的规划职责分离：一个出清单，一个落修改）。
pub struct FixBusExec;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PreflightCenter, PreflightOptions};
    use abf_ir::{Block, BookMeta, Chapter};

    fn book_with(texts: &[&str]) -> Book {
        let mut ch = Chapter::new("c1", "第一章");
        for t in texts {
            ch.push(Block::paragraph(*t));
        }
        let mut book = Book::new(BookMeta {
            title: "书名".into(),
            ..Default::default()
        });
        book.push(ch);
        book
    }

    #[test]
    fn normalize_punct_fixes_flagged_block() {
        let mut book = book_with(&["中文,带半角:测试!"]);
        let gate = PreflightCenter::run(&book, &PreflightOptions::default());
        assert!(gate.summary.auto_fixable >= 1);

        let outcome = FixBusExec::auto_fix(&mut book, &gate);
        assert_eq!(outcome.applied, gate.summary.auto_fixable);
        assert_eq!(book.chapters[0].blocks[0].text, "中文，带半角：测试！");

        // 修复后重新体检：HalfwidthPunct 诊断应消失。
        let gate2 = PreflightCenter::run(&book, &PreflightOptions::default());
        assert!(!gate2.diagnostics.iter().any(|d| d.code == "HalfwidthPunct"));
    }

    #[test]
    fn fix_keeps_untouched_blocks() {
        let mut book = book_with(&["正常段落。", "半角,在第二段"]);
        let gate = PreflightCenter::run(&book, &PreflightOptions::default());
        FixBusExec::auto_fix(&mut book, &gate);
        assert_eq!(book.chapters[0].blocks[0].text, "正常段落。");
        assert_eq!(book.chapters[0].blocks[1].text, "半角，在第二段");
    }

    #[test]
    fn unsupported_action_errors() {
        let mut book = book_with(&["正文。"]);
        let gate = PreflightCenter::run(&book, &PreflightOptions::default());
        let diag = crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Severity::Info,
            "X",
            "m",
            crate::diagnostic::Location::doc("book")
                .with_node("chapter[0].block[0]"),
        )
        .with_fix(crate::diagnostic::SuggestedFix::new(
            "unknown_action",
            serde_json::json!({}),
            "low",
        ));
        assert!(FixBusExec::apply(&mut book, &diag, &diag.suggested_fixes[0]).is_err());
        let _ = gate;
    }

    #[test]
    fn medium_risk_never_applies() {
        let mut book = book_with(&["正文。"]);
        let diag = crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Severity::Info,
            "X",
            "m",
            crate::diagnostic::Location::doc("book")
                .with_node("chapter[0].block[0]"),
        )
        .with_fix(crate::diagnostic::SuggestedFix::new(
            "normalize_punct",
            serde_json::json!({}),
            "medium",
        ));
        assert!(FixBusExec::apply(&mut book, &diag, &diag.suggested_fixes[0]).is_err());
    }

    #[test]
    fn out_of_range_location_fails_gracefully() {
        let mut book = book_with(&["正文。"]);
        let diag = crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Severity::Info,
            "X",
            "m",
            crate::diagnostic::Location::doc("book")
                .with_node("chapter[9].block[9]"),
        )
        .with_fix(crate::diagnostic::SuggestedFix::new(
            "normalize_punct",
            serde_json::json!({}),
            "low",
        ));
        assert!(FixBusExec::apply(&mut book, &diag, &diag.suggested_fixes[0]).is_err());
    }
}
