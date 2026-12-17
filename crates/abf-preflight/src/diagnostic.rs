//! 诊断与修复协议（统一 Diagnostic 格式）。
//!
//! 所有检查器都产出一致的 [`Diagnostic`]，汇总至 Preflight Center；`auto_fixable` 的
//! 诊断携带结构化 [`SuggestedFix`]，由 Fix Bus 统一编排（`action` + `params` + `risk`）。

use abf_ir::Span;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 严重级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// 定位：文档 + 字节区间 + 可选节点标识。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub doc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
}

impl Location {
    pub fn doc(doc: impl Into<String>) -> Self {
        Self {
            doc: doc.into(),
            span: None,
            node: None,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_node(mut self, node: impl Into<String>) -> Self {
        self.node = Some(node.into());
        self
    }
}

/// 结构化修复建议。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuggestedFix {
    /// 动作标识（如 `normalize_punct` / `trim_whitespace` / `set_heading_level`）。
    pub action: String,
    /// 动作参数。
    pub params: Value,
    /// 风险等级：`low` / `medium` / `high`。
    pub risk: String,
}

impl SuggestedFix {
    pub fn new(action: impl Into<String>, params: Value, risk: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            params,
            risk: risk.into(),
        }
    }
}

/// 一条诊断。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    /// 稳定错误码，如 `MissingChapter` / `MissingAlt` / `ContrastFail` / `LicenseNC`。
    pub code: String,
    pub message: String,
    pub location: Location,
    pub auto_fixable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggested_fixes: Vec<SuggestedFix>,
}

impl Diagnostic {
    pub fn new(
        severity: Severity,
        code: impl Into<String>,
        message: impl Into<String>,
        location: Location,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            message: message.into(),
            location,
            auto_fixable: false,
            suggested_fixes: Vec::new(),
        }
    }

    pub fn with_fix(mut self, fix: SuggestedFix) -> Self {
        self.auto_fixable = true;
        self.suggested_fixes.push(fix);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_severity_lowercase() {
        let d = Diagnostic::new(
            Severity::Error,
            "MissingChapter",
            "缺章",
            Location::doc("book"),
        );
        let s = serde_json::to_string(&d).unwrap();
        assert!(s.contains("\"severity\":\"error\""));
        assert!(s.contains("\"code\":\"MissingChapter\""));
    }

    #[test]
    fn fix_marks_auto_fixable() {
        let d = Diagnostic::new(Severity::Warning, "X", "m", Location::doc("d"))
            .with_fix(SuggestedFix::new("trim_whitespace", json!({}), "low"));
        assert!(d.auto_fixable);
        assert_eq!(d.suggested_fixes.len(), 1);
    }
}
