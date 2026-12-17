//! Preflight Center 与 Fix Bus：聚合诊断、编排修复、判定签发。
//!
//! 规则：**绿灯全亮才签发**——只要存在 `error` 级诊断即 `ready = false`；
//! 可自动修复项由 [`FixBus`] 汇总为结构化修复清单，交由底层执行。

use serde::{Deserialize, Serialize};

use crate::checks::{self, PreflightOptions};
use crate::diagnostic::{Diagnostic, Severity, SuggestedFix};

/// 诊断汇总统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSummary {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub auto_fixable: usize,
}

/// 签发门结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateReport {
    pub diagnostics: Vec<Diagnostic>,
    pub summary: GateSummary,
    /// 可自动修复项的结构化修复清单（Fix Bus 产物）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested_fixes: Vec<SuggestedFix>,
    /// 是否可签发（无 error 即绿灯）。
    pub ready: bool,
}

/// 出版前体检中心。
pub struct PreflightCenter;

impl PreflightCenter {
    /// 对一本书执行全量体检并判定签发门。
    pub fn run(book: &abf_ir::Book, opts: &PreflightOptions) -> GateReport {
        let diagnostics = checks::run(book, opts);
        let mut errors = 0;
        let mut warnings = 0;
        let mut infos = 0;
        let mut auto_fixable = 0;
        let mut fixes = Vec::new();
        for d in &diagnostics {
            match d.severity {
                Severity::Error => errors += 1,
                Severity::Warning => warnings += 1,
                Severity::Info => infos += 1,
            }
            if d.auto_fixable {
                auto_fixable += 1;
                fixes.extend(d.suggested_fixes.iter().cloned());
            }
        }
        GateReport {
            ready: errors == 0,
            summary: GateSummary {
                errors,
                warnings,
                infos,
                auto_fixable,
            },
            suggested_fixes: fixes,
            diagnostics,
        }
    }
}

/// Fix Bus：统一收集诊断中的可自动修复项。
pub struct FixBus;

impl FixBus {
    /// 从诊断集合提取修复清单（`risk=low` 者可自动执行）。
    pub fn plan(diagnostics: &[Diagnostic]) -> Vec<SuggestedFix> {
        diagnostics
            .iter()
            .filter(|d| d.auto_fixable)
            .flat_map(|d| d.suggested_fixes.iter().cloned())
            .collect()
    }

    /// 可自动执行（低风险）的修复项。
    pub fn auto_applicable(diagnostics: &[Diagnostic]) -> Vec<SuggestedFix> {
        Self::plan(diagnostics)
            .into_iter()
            .filter(|f| f.risk == "low")
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, Book, BookMeta, Chapter};

    #[test]
    fn clean_book_is_ready() {
        let mut ch = Chapter::new("c1", "第一章");
        ch.push(Block::paragraph("一切正常的段落。"));
        let mut book = Book::new(BookMeta {
            title: "好书名".into(),
            ..Default::default()
        });
        book.push(ch);
        let g = PreflightCenter::run(&book, &PreflightOptions::default());
        assert!(g.ready);
        assert_eq!(g.summary.errors, 0);
    }

    #[test]
    fn empty_book_not_ready() {
        let book = Book::new(BookMeta {
            title: "x".into(),
            ..Default::default()
        });
        let g = PreflightCenter::run(&book, &PreflightOptions::default());
        assert!(!g.ready);
        assert!(g.summary.errors >= 1);
    }

    #[test]
    fn fix_bus_collects_low_risk() {
        let mut ch = Chapter::new("c1", "第一章");
        ch.push(Block::paragraph("中文,带半角"));
        let mut book = Book::new(BookMeta {
            title: "书名".into(),
            ..Default::default()
        });
        book.push(ch);
        let g = PreflightCenter::run(&book, &PreflightOptions::default());
        let fixes = FixBus::auto_applicable(&g.diagnostics);
        assert!(fixes.iter().any(|f| f.action == "normalize_punct"));
    }
}
