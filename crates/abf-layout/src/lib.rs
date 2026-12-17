//! # abf-layout —— 精排布局
//!
//! **M1 骨架**：定义“把 [`abf_ir::Book`] 排成版式结果”的接口契约。具体分页、
//! 样式注入、字体度量等由后续 layout 引擎 worker 实现。

use abf_ir::Book;

/// 布局结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutResult {
    /// 页数（占位）。
    pub pages: usize,
    /// 布局产物的不透明标识（占位）。
    pub artifact_id: Option<String>,
}

/// 布局引擎接口。
pub trait LayoutEngine {
    /// 引擎名。
    fn name(&self) -> &str;
    /// 将 Book IR 布局为结果。
    fn layout(&self, book: &Book) -> LayoutResult;
}
