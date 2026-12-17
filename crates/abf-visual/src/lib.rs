//! # abf-visual —— 封面与视觉
//!
//! **M1 骨架**：定义封面 / 视觉产物生成接口。具体绘图（Pillow 等价实现）由
//! 后续 visual 引擎 worker 实现。

use abf_ir::BookMeta;

/// 视觉 / 封面引擎接口。
pub trait VisualEngine {
    /// 引擎名。
    fn name(&self) -> &str;
    /// 依据元信息生成封面（返回产物路径占位）。
    fn render_cover(&self, meta: &BookMeta) -> Option<String>;
}
