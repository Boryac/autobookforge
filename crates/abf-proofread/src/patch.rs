//! 结构化审校补丁（ProofPatch）与精校报告模型。
//!
//! 铁律：任何一层（尤其 L4 LLM）都**只产出结构化补丁**，绝不直接改写原文，也不生成
//! HTML。补丁以 [`abf_ir::Span`]（原文 UTF-8 字节区间）为坐标，经 [`abf_ir::Overlay`]
//! 叠加生效，可审校 / 回滚 / 一键剥离。

use abf_ir::{Overlay, OverlayError, OverlayOp, Span};
use serde::{Deserialize, Serialize};

/// 精校层级。数字越大越“智能”、越不确定，越需要人工兜底。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProofLevel {
    /// L1 确定性清洗。
    L1,
    /// L2 离线词典 / 统计。
    L2,
    /// L3 端侧轻量模型。
    L3,
    /// L4 云端 LLM（分级路由）。
    L4,
}

impl ProofLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProofLevel::L1 => "L1",
            ProofLevel::L2 => "L2",
            ProofLevel::L3 => "L3",
            ProofLevel::L4 => "L4",
        }
    }

    /// 解析层标签（大小写不敏感）。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "L1" => Some(ProofLevel::L1),
            "L2" => Some(ProofLevel::L2),
            "L3" => Some(ProofLevel::L3),
            "L4" => Some(ProofLevel::L4),
            _ => None,
        }
    }
}

/// 补丁类型：审校（替换）或剥离（删除）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchKind {
    Review,
    Strip,
}

impl PatchKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            PatchKind::Review => "review",
            PatchKind::Strip => "strip",
        }
    }
}

/// 补丁在审校台中的处置状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchStatus {
    /// 待审。
    Proposed,
    /// 已采纳（进入叠加层）。
    Accepted,
    /// 已驳回（不生效）。
    Rejected,
}

/// 一条结构化审校补丁。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProofPatch {
    /// 稳定 id（便于审校台引用）。
    pub id: u32,
    /// 作用区间（原文坐标）。
    pub span: Span,
    /// 原文片段（便于前端 diff 展示，不参与写回）。
    pub original: String,
    /// 替换文本；`None` 表示剥离（删除）。
    pub replacement: Option<String>,
    /// 补丁类型。
    pub kind: PatchKind,
    /// 来源层级。
    pub level: ProofLevel,
    /// 触发原因（人类可读）。
    pub reason: String,
    /// 置信度 0..=1。
    pub confidence: f32,
    /// 处置状态。
    pub status: PatchStatus,
}

impl ProofPatch {
    /// 构造审校（替换）补丁。
    pub fn review(
        id: u32,
        span: Span,
        original: impl Into<String>,
        replacement: impl Into<String>,
        level: ProofLevel,
        reason: impl Into<String>,
        confidence: f32,
    ) -> Self {
        Self {
            id,
            span,
            original: original.into(),
            replacement: Some(replacement.into()),
            kind: PatchKind::Review,
            level,
            reason: reason.into(),
            confidence: confidence.clamp(0.0, 1.0),
            status: PatchStatus::Proposed,
        }
    }

    /// 构造剥离（删除）补丁。
    pub fn strip(
        id: u32,
        span: Span,
        original: impl Into<String>,
        level: ProofLevel,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            id,
            span,
            original: original.into(),
            replacement: None,
            kind: PatchKind::Strip,
            level,
            reason: reason.into(),
            confidence: 1.0,
            status: PatchStatus::Proposed,
        }
    }

    /// 转成 `abf-ir` 叠加操作。
    pub fn to_overlay_op(&self) -> OverlayOp {
        match &self.replacement {
            Some(rep) => OverlayOp::review(self.span, rep.clone()),
            None => OverlayOp::strip(self.span),
        }
    }

    /// 是否被采纳。
    pub fn is_accepted(&self) -> bool {
        self.status == PatchStatus::Accepted
    }
}

/// 精校统计。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofreadStats {
    /// 各层补丁计数：[L1, L2, L3, L4]。
    pub by_level: [usize; 4],
    /// 补丁总数。
    pub total: usize,
    /// 扫描字节数。
    pub scanned_bytes: usize,
    /// 受保护、被跳过的字节数。
    pub protected_bytes: usize,
}

/// 精校报告：补丁集合 + 统计。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProofreadReport {
    pub patches: Vec<ProofPatch>,
    pub stats: ProofreadStats,
}

impl ProofreadReport {
    pub fn new(patches: Vec<ProofPatch>) -> Self {
        let mut stats = ProofreadStats {
            total: patches.len(),
            ..Default::default()
        };
        for p in &patches {
            stats.by_level[p.level as usize] += 1;
        }
        Self { patches, stats }
    }

    /// 已采纳补丁的迭代器。
    pub fn accepted(&self) -> impl Iterator<Item = &ProofPatch> {
        self.patches.iter().filter(|p| p.is_accepted())
    }

    /// 由已采纳补丁构建叠加层。
    pub fn to_overlay(&self) -> Overlay {
        let mut ov = Overlay::new();
        for p in self.accepted() {
            ov.push(p.to_overlay_op());
        }
        ov
    }

    /// 按已采纳补丁把原文合成为生效文本（原文不受影响）。
    pub fn apply(&self, source: &abf_ir::AuthorSource) -> Result<String, OverlayError> {
        self.to_overlay().apply(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::AuthorSource;

    #[test]
    fn overlay_only_includes_accepted() {
        let src = AuthorSource::new("中文广告正文");
        let mut rep = ProofreadReport::new(vec![
            ProofPatch::strip(1, Span::new(6, 12), "广告", ProofLevel::L1, "去广告"),
            ProofPatch::review(
                2,
                Span::new(12, 18),
                "正文",
                "内容",
                ProofLevel::L2,
                "润色",
                0.9,
            ),
        ]);
        // 未采纳前，生效文本等于原文。
        assert_eq!(rep.apply(&src).unwrap(), "中文广告正文");
        rep.patches[0].status = PatchStatus::Accepted;
        rep.patches[1].status = PatchStatus::Accepted;
        assert_eq!(rep.apply(&src).unwrap(), "中文内容");
        assert_eq!(rep.stats.by_level[0], 1);
        assert_eq!(rep.stats.by_level[1], 1);
    }
}
