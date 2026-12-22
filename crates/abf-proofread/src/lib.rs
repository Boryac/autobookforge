//! # abf-proofread —— 四层漏斗精校引擎
//!
//! ## 铁律
//! AI 永远**不得直写原文**，也**不得直出 HTML**。任何一层（尤其 L3/L4）都只产出以原文
//! 字节区间为坐标的**结构化补丁** [`ProofPatch`]，经[幻觉防火墙](firewall)校验后，由
//! [`abf_ir::Overlay`] 叠加生效；原文 [`abf_ir::AuthorSource`] 始终只读，可审校 / 回滚 /
//! 一键剥离。
//!
//! ## 四层漏斗
//! - **L1** [`cleaning`]：NFC 归一化、零宽/控制字符剥离、Mojibake 反向修复（确定性、零 AI）；
//! - **L2** [`dictionary`]：内置词典 + 专有名词一致性 + 高频冗余（离线统计）；
//! - **L3** [`model`]：端侧轻量模型（可插拔接口，默认空实现）；
//! - **L4** [`llm`]：云端 LLM 分级路由（滑动窗口 + 动态术语表 + 强制 JSON Patch）。
//!
//! [`engine::ProofreadEngine`] 负责编排；[`review::ReviewConsole`] 提供 Git 风格审校台。

pub mod chapter_review;
pub mod cleaning;
pub mod dictionary;
pub mod editorial;
pub mod editorial_audit;
pub mod engine;
pub mod firewall;
pub mod llm;
pub mod mechanical;
pub mod model;
pub mod offline_review;
pub mod source_projection;
pub mod patch;
pub mod review;
pub mod review_queue;
mod thread_review;
mod workbench_navigation;
pub use workbench_navigation::{
    classify_workbench_navigation_row, preview_workbench_navigation, WorkbenchNavigationError,
    WorkbenchNavigationMode, WorkbenchNavigationPreview, WorkbenchNavigationProposal,
    WorkbenchNavigationRule,
};
pub mod util;

pub use editorial::{EditorialAuditEvent, EditorialError, EditorialPreview, EditorialSession};
pub use editorial_audit::{
    restore_audit_checkpoint, save_audit_checkpoint, AuditAnchor, AuditCheckpoint,
    AuditCheckpointError, CheckpointRecord,
};
pub use engine::{
    detect_category_regions, detect_poetry_regions, detect_protect_regions, ProofreadConfig,
    ProofreadEngine,
};
pub use firewall::{FirewallPolicy, Verdict};
pub use llm::{LlmProvider, LlmRequest, LlmRouter, LlmSuggestion, LlmTier};
pub use mechanical::{derive_mechanical_edition, MechanicalAudit, MechanicalChange, MechanicalEdition, MechanicalRule};
pub use model::{LocalModel, ModelSuggestion, NoopLocalModel};
pub use offline_review::{scan_offline_review, OfflineReviewItem, OfflineReviewRule, OfflineReviewSkips, OfflineReviewSummary};
pub use patch::{PatchKind, PatchStatus, ProofLevel, ProofPatch, ProofreadReport, ProofreadStats};
pub use review::{diff_lines, unified_diff, DiffLine, DiffTag, ReviewConsole};
pub use review_queue::{
    review_queue, ReviewAllowlist, ReviewAllowlistEntry, ReviewAllowlistError, ReviewCategory,
    ReviewEntry, ReviewFilter, ReviewRule,
};
pub use thread_review::{
    review_authored_threads, ThreadFinding, ThreadLocation, ThreadReview, ThreadReviewError,
    ThreadStatus, THREAD_REVIEW_SCHEMA,
};

/// 便捷：对一段原始文本执行默认（L1+L2）精校，返回报告。
pub fn proofread_text(text: &str, cfg: &ProofreadConfig) -> ProofreadReport {
    let src = abf_ir::AuthorSource::new(text);
    ProofreadEngine::run(&src, cfg, None, None)
}
