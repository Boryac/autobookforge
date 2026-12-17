//! Editorial Overlay Layer（编辑叠加层）：可审校 / 回滚 / 剥离的编辑操作集合。
//!
//! 叠加层的所有操作都以 Author Source 的原始字节区间为坐标，叠加得到“生效文本”，
//! 但 **不修改** Author Source 本身。移除操作（回滚）或整体丢弃叠加层（剥离）
//! 即可恢复到更早 / 原始状态。

use serde::{Deserialize, Serialize};

use crate::source::AuthorSource;
use crate::span::Span;

/// 叠加层操作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OverlayOp {
    /// 审校：以 `replacement` 替换 `span` 区间原文。
    Review { span: Span, replacement: String },
    /// 剥离：删除 `span` 区间原文（如广告、水印、元信息残留）。
    Strip { span: Span },
    /// 插入：在 `at` 处插入文本（不覆盖原文，供审校补字等场景）。
    Insert { at: usize, text: String },
}

impl OverlayOp {
    /// 审校操作。
    pub fn review(span: Span, replacement: impl Into<String>) -> Self {
        OverlayOp::Review {
            span,
            replacement: replacement.into(),
        }
    }

    /// 剥离操作。
    pub fn strip(span: Span) -> Self {
        OverlayOp::Strip { span }
    }

    /// 插入操作。
    pub fn insert(at: usize, text: impl Into<String>) -> Self {
        OverlayOp::Insert {
            at,
            text: text.into(),
        }
    }

    /// 操作作用的原始区间（插入为零宽区间）。
    pub fn span(&self) -> Span {
        match self {
            OverlayOp::Review { span, .. } | OverlayOp::Strip { span } => *span,
            OverlayOp::Insert { at, .. } => Span::empty(*at),
        }
    }

    /// 人类可读的操作名（供 Undo / Redo 展示）。
    pub fn kind_label(&self) -> &'static str {
        match self {
            OverlayOp::Review { .. } => "review",
            OverlayOp::Strip { .. } => "strip",
            OverlayOp::Insert { .. } => "insert",
        }
    }
}

/// 叠加层错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OverlayError {
    #[error("操作区间越界或非字符边界: {0:?}")]
    InvalidSpan(Span),
    #[error("叠加层操作区间重叠: {0:?} 与 {1:?}")]
    Overlap(Span, Span),
}

/// 编辑叠加层：一组有序的 [`OverlayOp`]。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlay {
    ops: Vec<OverlayOp>,
}

impl Overlay {
    /// 空叠加层。
    pub fn new() -> Self {
        Self::default()
    }

    /// 现有操作（只读）。
    pub fn ops(&self) -> &[OverlayOp] {
        &self.ops
    }

    /// 操作数量。
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// 是否无操作。
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// 追加一个操作（不做重叠校验，校验发生在 [`Overlay::apply`]）。
    pub fn push(&mut self, op: OverlayOp) {
        self.ops.push(op);
    }

    /// 移除并返回最后一个操作（回滚）。
    pub fn pop(&mut self) -> Option<OverlayOp> {
        self.ops.pop()
    }

    /// 移除并返回指定下标的操作（回滚到某次审校）。
    pub fn remove(&mut self, index: usize) -> Option<OverlayOp> {
        if index < self.ops.len() {
            Some(self.ops.remove(index))
        } else {
            None
        }
    }

    /// 便捷：追加审校操作。
    pub fn review(&mut self, span: Span, replacement: impl Into<String>) {
        self.push(OverlayOp::review(span, replacement));
    }

    /// 便捷：追加剥离操作。
    pub fn strip(&mut self, span: Span) {
        self.push(OverlayOp::strip(span));
    }

    /// 应用全部操作，返回“生效文本”。
    ///
    /// 操作区间必须互不重叠且落在字符边界上，否则返回 [`OverlayError`]。
    pub fn apply(&self, source: &AuthorSource) -> Result<String, OverlayError> {
        // (start, end, replacement)
        let mut edits: Vec<(usize, usize, &str)> = Vec::with_capacity(self.ops.len());
        for op in &self.ops {
            match op {
                OverlayOp::Review { span, replacement } => {
                    if !source.is_valid_boundary(*span) {
                        return Err(OverlayError::InvalidSpan(*span));
                    }
                    edits.push((span.start, span.end, replacement.as_str()));
                }
                OverlayOp::Strip { span } => {
                    if !source.is_valid_boundary(*span) {
                        return Err(OverlayError::InvalidSpan(*span));
                    }
                    edits.push((span.start, span.end, ""));
                }
                OverlayOp::Insert { at, text } => {
                    let point = Span::empty(*at);
                    if !source.is_valid_boundary(point) {
                        return Err(OverlayError::InvalidSpan(point));
                    }
                    edits.push((*at, *at, text.as_str()));
                }
            }
        }

        // 稳定排序：按起点，再按终点（零宽插入排在替换之前）。
        edits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

        // 重叠校验。
        for window in edits.windows(2) {
            let (_, prev_end, _) = window[0];
            let (cur_start, _, _) = window[1];
            if cur_start < prev_end {
                return Err(OverlayError::Overlap(
                    Span::new(window[0].0, window[0].1),
                    Span::new(window[1].0, window[1].1),
                ));
            }
        }

        // 拼装结果。
        let text = source.as_str();
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0usize;
        for &(start, end, repl) in &edits {
            if start > cursor {
                out.push_str(&text[cursor..start]);
            }
            out.push_str(repl);
            cursor = end;
        }
        if cursor < text.len() {
            out.push_str(&text[cursor..]);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src() -> AuthorSource {
        // 0..3:中  3..6:文  6..9:广  9..12:告  12..18:正文
        AuthorSource::new("中文广告正文")
    }

    #[test]
    fn strip_removes_region() {
        let source = src();
        let mut ov = Overlay::new();
        ov.strip(Span::new(6, 12)); // “广告”
        assert_eq!(ov.apply(&source).unwrap(), "中文正文");
    }

    #[test]
    fn review_replaces_region() {
        let source = src();
        let mut ov = Overlay::new();
        ov.review(Span::new(12, 18), "内容"); // “正文” -> “内容”
        assert_eq!(ov.apply(&source).unwrap(), "中文广告内容");
    }

    #[test]
    fn insert_at_point() {
        let source = src();
        let mut ov = Overlay::new();
        ov.push(OverlayOp::insert(6, "【"));
        assert_eq!(ov.apply(&source).unwrap(), "中文【广告正文");
    }

    #[test]
    fn combined_non_overlapping_edits() {
        let source = src();
        let mut ov = Overlay::new();
        ov.strip(Span::new(6, 12)); // 去广告
        ov.review(Span::new(12, 18), "内容"); // 审校正文
        assert_eq!(ov.apply(&source).unwrap(), "中文内容");
    }

    #[test]
    fn overlapping_rejected() {
        let source = src();
        let mut ov = Overlay::new();
        ov.strip(Span::new(0, 6));
        ov.review(Span::new(3, 9), "x");
        assert!(matches!(ov.apply(&source), Err(OverlayError::Overlap(_, _))));
    }

    #[test]
    fn invalid_span_rejected() {
        let source = src();
        let mut ov = Overlay::new();
        ov.strip(Span::new(0, 1000));
        assert!(matches!(ov.apply(&source), Err(OverlayError::InvalidSpan(_))));
    }

    #[test]
    fn remove_op_reverts_edit() {
        let source = src();
        let mut ov = Overlay::new();
        ov.strip(Span::new(6, 12));
        assert_eq!(ov.apply(&source).unwrap(), "中文正文");
        // 回滚：移除该剥离操作
        let removed = ov.remove(0).expect("应移除");
        assert_eq!(removed.kind_label(), "strip");
        assert_eq!(ov.apply(&source).unwrap(), "中文广告正文");
        assert!(ov.is_empty());
    }
}
