//! 可归档合规报告：逐标准判定、汇总统计、确定性指纹，输出 JSON 与 Markdown。

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::rules::{evaluate, A11yInput, Finding, RuleStatus};
use crate::standard::{ConformanceLevel, Standard};

/// 判定统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub pass: usize,
    pub fail: usize,
    pub warning: usize,
    pub manual: usize,
}

/// 单标准符合性结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardVerdict {
    pub standard: Standard,
    /// 是否无阻断失败。
    pub conformant: bool,
    /// 该标准涉及的检查项数。
    pub checks: usize,
    /// 失败项数。
    pub fails: usize,
}

/// 无障碍合规报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct A11yReport {
    /// 书内容指纹（确定性，替代时间戳）。
    pub fingerprint: String,
    /// 目标等级。
    pub target: ConformanceLevel,
    /// 汇总统计。
    pub summary: Summary,
    /// 各标准结论。
    pub verdicts: Vec<StandardVerdict>,
    /// 通过率（0-100，仅计 pass/fail）。
    pub score: u8,
    /// 全部判定。
    pub findings: Vec<Finding>,
}

impl A11yReport {
    /// 由输入生成报告。
    pub fn build(input: &A11yInput) -> Self {
        let findings = evaluate(input);

        let mut summary = Summary {
            pass: 0,
            fail: 0,
            warning: 0,
            manual: 0,
        };
        for f in &findings {
            match f.status {
                RuleStatus::Pass => summary.pass += 1,
                RuleStatus::Fail => summary.fail += 1,
                RuleStatus::Warning => summary.warning += 1,
                RuleStatus::Manual => summary.manual += 1,
            }
        }

        let verdicts = Standard::all()
            .iter()
            .map(|std| {
                let related: Vec<&Finding> =
                    findings.iter().filter(|f| f.standards.contains(std)).collect();
                let fails = related.iter().filter(|f| f.status == RuleStatus::Fail).count();
                StandardVerdict {
                    standard: *std,
                    conformant: fails == 0,
                    checks: related.len(),
                    fails,
                }
            })
            .collect();

        let judged = summary.pass + summary.fail;
        let score = if judged == 0 {
            100
        } else {
            ((summary.pass as f64 / judged as f64) * 100.0).round() as u8
        };

        Self {
            fingerprint: fingerprint_of(input),
            target: input.target,
            summary,
            verdicts,
            score,
            findings,
        }
    }

    /// 是否全部标准均符合（无阻断失败）。
    pub fn conformant(&self) -> bool {
        self.verdicts.iter().all(|v| v.conformant)
    }

    /// 序列化为 JSON。
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 渲染为可归档 Markdown 报告。
    pub fn to_markdown(&self, title: &str) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# 无障碍自动检查报告\n");
        let _ = writeln!(
            out,
            "> 本报告仅反映自动规则检查，不是合规认证。通过率只统计自动判定为通过或失败的项；警告和待人工复核项不计入，也不视为通过。\n"
        );
        let _ = writeln!(out, "- 书名：{title}");
        let _ = writeln!(out, "- 检查参考等级（非合规结论）：WCAG 2.1 {}", self.target.as_str());
        let _ = writeln!(out, "- 内容指纹：`{}`", self.fingerprint);
        let _ = writeln!(out, "- 自动判定项通过率：{}%（通过 {} / 失败 {} / 警告 {} / 待人工复核 {}）\n",
            self.score, self.summary.pass, self.summary.fail, self.summary.warning, self.summary.manual);

        if self.summary.pass == 0 && self.summary.fail == 0 {
            let _ = writeln!(out, "> 无自动判定项；100% 为统计默认值，不代表检查通过。\n");
        }

        let _ = writeln!(out, "## 按参考标准汇总自动检查\n");
        let _ = writeln!(out, "| 参考标准 | 自动检查结果 | 检查项 | 自动失败 |");
        let _ = writeln!(out, "| --- | --- | --- | --- |");
        for v in &self.verdicts {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} |",
                v.standard.title(),
                if v.conformant {
                    "未发现自动阻断"
                } else {
                    "发现自动阻断"
                },
                v.checks,
                v.fails
            );
        }

        let _ = writeln!(out, "\n## 检查明细\n");
        let _ = writeln!(out, "| 规则 | 条款 | 状态 | 说明 | 证据 |");
        let _ = writeln!(out, "| --- | --- | --- | --- | --- |");
        for f in &self.findings {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} |",
                f.rule_id,
                f.criterion,
                f.status.as_str(),
                f.message,
                f.evidence
            );
        }

        let _ = writeln!(
            out,
            "\n> 待人工复核项不能由此报告确认；检查结果不能替代专业审计。"
        );
        out
    }
}

fn fingerprint_of(input: &A11yInput) -> String {
    let mut s = String::new();
    s.push_str(&input.book.meta.title);
    for ch in &input.book.chapters {
        s.push('\u{1}');
        s.push_str(&ch.title);
        for b in &ch.blocks {
            s.push('\u{2}');
            s.push_str(&b.text);
        }
    }
    abf_ir::text_fingerprint(&s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn input() -> A11yInput {
        let mut b = abf_ir::Book::new(BookMeta {
            title: "合规样书".into(),
            author: Some("甲".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![Block::heading(1, "第一章"), Block::paragraph("正文。")];
        b.push(ch);
        A11yInput::new(b, "simple")
    }

    #[test]
    fn report_has_verdicts_and_marks() {
        let r = A11yReport::build(&input());
        assert_eq!(r.verdicts.len(), 3);
        assert!(r.score > 0);
        let md = r.to_markdown("合规样书");
        assert!(md.starts_with("# 无障碍自动检查报告\n"));
        assert!(md.contains("不是合规认证"));
        assert!(md.contains("警告和待人工复核项不计入，也不视为通过"));
        assert!(md.contains("按参考标准汇总自动检查"));
        assert!(md.contains("自动判定项通过率"));
        assert!(!md.contains("标准符合性"));
        assert!(md.contains("WCAG 2.1"));
        let json = r.to_json().unwrap();
        let payload: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(payload["fingerprint"].as_str(), Some(r.fingerprint.as_str()));
        assert_eq!(payload["score"].as_u64(), Some(u64::from(r.score)));
        assert_eq!(
            payload["verdicts"][0]["conformant"].as_bool(),
            Some(r.verdicts[0].conformant)
        );
    }

    #[test]
    fn empty_automated_score_is_not_presented_as_a_pass() {
        let mut report = A11yReport::build(&input());
        report.score = 100;
        report.summary.pass = 0;
        report.summary.fail = 0;
        report.summary.warning = 1;
        report.summary.manual = 1;

        let rendered = report.to_markdown("仅待复核");
        assert!(rendered.contains("自动判定项通过率：100%"));
        assert!(rendered.contains("无自动判定项；100% 为统计默认值，不代表检查通过"));
        assert!(rendered.contains("警告 1 / 待人工复核 1"));
        assert_eq!(report.score, 100);
    }

    #[test]
    fn fingerprint_is_deterministic() {
        let a = A11yReport::build(&input());
        let b = A11yReport::build(&input());
        assert_eq!(a.fingerprint, b.fingerprint);
    }
}
