//! # abf-skillreg —— M4 社区 Editorial Skills 仓库
//!
//! 在 [`abf_skills`] 引擎之上建立**社区技能包**标准与治理：技能包目录规范、双闸门校验
//! （Schema + 幻觉防火墙）、提交/审核状态机、社区索引与分发。
//!
//! 铁律不变：技能包**只能**声明结构化输出，任何试图直写原文 / 直出 HTML 的字段都会被
//! [`abf_skills::firewall_check`] 拦截；底层确定性管线永远在线。
//!
//! - [`pack`]：技能包规范（`pack.toml` + `SKILL.md` + 可选 `schema.json` + `fixtures/` + `LICENSE`）。
//! - [`validate`]：复用 `abf-skills` 的双闸门校验，并支持 JSON 化的自定义 Schema。
//! - [`submission`]：提交/审核状态机与审核清单。
//! - [`registry`]：社区索引（`skills.json`）+ 检索 + 分发校验和。

pub mod intake;
pub mod pack;
pub mod registry;
pub mod submission;
pub mod validate;

pub use intake::{
    review_local_intake, review_local_upgrade, IntakeMember, IntakeMemberChange, IntakeRelease,
    IntakeReview, IntakeSource, IntakeUpgradeReview, INTAKE_SCHEMA,
};
pub use pack::{pack_checksum, SkillPack, SkillPackManifest};
pub use registry::{CommunityEntry, CommunityIndex};
pub use submission::{ReviewChecklist, ReviewEvent, Submission, SubmissionState};
pub use validate::{validate_pack, PackValidation, SchemaKind, SchemaSpec};

/// 社区仓库统一错误。
#[derive(Debug, thiserror::Error)]
pub enum SkillRegError {
    /// 清单 TOML 解析失败。
    #[error("技能包清单解析失败: {0}")]
    Toml(String),
    /// 技能 SKILL.md 解析失败。
    #[error("SKILL.md 解析失败: {0}")]
    Skill(String),
    /// 校验失败。
    #[error("校验失败: {0}")]
    Invalid(String),
    /// Schema 失败。
    #[error("Schema 错误: {0}")]
    Schema(String),
    /// 非法状态迁移。
    #[error("非法状态迁移: {0}")]
    State(String),
    /// 索引错误。
    #[error("索引错误: {0}")]
    Index(String),
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
}
