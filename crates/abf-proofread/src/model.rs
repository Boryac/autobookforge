//! L3 端侧轻量模型接口。
//!
//! 真实部署可挂 ONNX Runtime（`ort`）或 `candle` 加载本地中文纠错模型；本层只定义
//! **可插拔接口**并提供零依赖的默认实现 [`NoopLocalModel`]，以保证在无模型环境下管线
//! 仍可运行。任何模型输出都必须经 [`crate::firewall`] 校验后才进入叠加层。

use abf_ir::Span;

/// 端侧模型给出的一条建议（坐标为整段文本的绝对字节区间）。
#[derive(Debug, Clone, PartialEq)]
pub struct ModelSuggestion {
    pub span: Span,
    pub proposed: String,
    pub confidence: f32,
    pub reason: String,
}

/// 端侧轻量模型抽象。
pub trait LocalModel {
    /// 模型标识（用于报告 / 审计）。
    fn id(&self) -> &str;

    /// 对一段文本给出纠错建议。`base_offset` 为 `segment` 在全文中起始的字节偏移，
    /// 返回的 `span` 应为绝对坐标。
    fn suggest(&self, segment: &str, base_offset: usize) -> Vec<ModelSuggestion>;
}

/// 默认空实现：不产生任何建议。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopLocalModel;

impl LocalModel for NoopLocalModel {
    fn id(&self) -> &str {
        "noop-l3"
    }

    fn suggest(&self, _segment: &str, _base_offset: usize) -> Vec<ModelSuggestion> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_returns_nothing() {
        let m = NoopLocalModel;
        assert!(m.suggest("任意文本", 0).is_empty());
        assert_eq!(m.id(), "noop-l3");
    }
}
