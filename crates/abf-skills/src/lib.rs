//! # abf-skills —— Editorial Skills 引擎
//!
//! Markdown 声明式 [`SKILL.md`](skill) 经解析 → Schema 校验 → 幻觉防火墙后，只产出
//! **结构化指令**，绝不直写原文、绝不直出 HTML。结构化结果再交给底层确定性渲染器执行
//! （例如 [`style_sheet_from_output`] 把美术指导数值转换为 [`abf_visual::VisualStyleSheet`]）。
//!
//! ## 双层解耦
//! - 底层 Rust 确定性管线：永远在线、零幻觉；
//! - 上层 Editorial Skills：仅在接入 LLM 时激活，输入=规范+原文，输出=结构化 JSON。

pub mod builtin;
mod editorial;
pub mod execute;
pub mod layout_advice;
pub mod playground;
pub mod schema;
pub mod skill;

pub use builtin::{builtin_skills, ART_DIRECTION_MD, FORMAT_NORMALIZER_MD, SEMANTIC_CHAPTER_MD};
pub use execute::{style_sheet_from_output, SkillEngine, SkillOutput};
pub use playground::{
    PlaygroundDiagnostic, PlaygroundReport, PlaygroundRequest, PlaygroundStage, PlaygroundTrial,
};
pub use schema::{
    art_direction, firewall_check, format_normalizer, schema_for, semantic_chapter, Schema,
};
pub use skill::{parse_skill_md, Skill, SkillError, SkillManifest};
