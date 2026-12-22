//! # abf-skills —— Editorial Skills 引擎
//!
//! Markdown 声明式 [`SKILL.md`](skill) 经解析 → Schema 校验 → 幻觉防火墙后，只产出
//! **结构化指令**，绝不直写原文、绝不直出 HTML。结构化结果再交给底层确定性渲染器执行
//! （例如 [`style_sheet_from_output`] 把美术指导数值转换为 [`abf_visual::VisualStyleSheet`]）。
//!
//! ## 双层解耦
//! - 底层 Rust 确定性管线：永远在线、零幻觉；
//! - 上层 Editorial Skills：提供结构化 JSON 校验；来源绑定清洗审阅也可离线运行，不调用模型。

mod ad_review;
mod alt_text_review;
mod art_review;
pub mod builtin;
mod editorial;
pub mod execute;
pub mod layout_advice;
pub mod playground;
mod chapter_plan;
mod dialogue_review;
mod glossary_review;
mod historical_note_review;
mod restoration_review;
pub mod schema;
pub mod skill;
mod system_panel_review;
mod verse_review;

pub use ad_review::{
    AdReview, AdReviewCandidate, AdReviewDisposition, AdReviewReason, AdReviewSelection,
    AD_REVIEW_NAME, AD_REVIEW_SCHEMA,
};
pub use alt_text_review::{
    AltTextAudit, AltTextEvidence, AltTextReview, AltTextSelection, ALT_TEXT_REVIEW_NAME,
    ALT_TEXT_REVIEW_SCHEMA,
};
pub use art_review::{
    ArtReview, ArtReviewDisposition, ArtReviewSelection, ArtReviewSource, CoverReviewDraft,
    ART_REVIEW_NAME, ART_REVIEW_SCHEMA,
};
pub use builtin::{
    builtin_skills, AD_REVIEW_MD, ALT_TEXT_REVIEW_MD, ART_DIRECTION_MD, ART_REVIEW_MD,
    CHAPTER_PLAN_MD, DIALOGUE_REVIEW_MD, FORMAT_NORMALIZER_MD, GLOSSARY_REVIEW_MD,
    HISTORICAL_NOTE_REVIEW_MD, RESTORATION_REVIEW_MD, SEMANTIC_CHAPTER_MD, SYSTEM_PANEL_REVIEW_MD,
    VERSE_REVIEW_MD,
};
pub use chapter_plan::{
    AuthoredChapterPlan, ChapterHeadingAnchor, ChapterPlanDisposition, ChapterPlanPolicy,
    ChapterPlanReview, ChapterPlanSelection, VerifiedChapterLocation, CHAPTER_PLAN_NAME,
    CHAPTER_PLAN_SCHEMA,
};
pub use dialogue_review::{
    AuthoredDialoguePlan, DialogueDisposition, DialogueLine, DialoguePatchCounts,
    DialogueProtectionAudit, DialogueReview, DialogueSelection, DialogueSide, DialogueTurnAnchor,
    VerifiedDialogueTurn, DIALOGUE_REVIEW_NAME, DIALOGUE_REVIEW_SCHEMA,
};
pub use execute::{style_sheet_from_output, SkillEngine, SkillOutput};
pub use playground::{
    PlaygroundDiagnostic, PlaygroundReport, PlaygroundRequest, PlaygroundStage, PlaygroundTrial,
};
pub use glossary_review::{
    AuthoredGlossaryPlan, GlossaryAnchor, GlossaryDisposition, GlossaryEntryPlan, GlossaryLocation,
    GlossaryReview, GlossarySelection, GLOSSARY_REVIEW_NAME, GLOSSARY_REVIEW_SCHEMA,
};
pub use historical_note_review::{
    AuthoredHistoricalNotePlan, HistoricalNoteAudit, HistoricalNoteLocation, HistoricalNoteReview,
    HistoricalNoteSelection, HistoricalNoteSource, HISTORICAL_NOTE_REVIEW_NAME,
    HISTORICAL_NOTE_REVIEW_SCHEMA,
};
pub use restoration_review::{
    RestorationAnchor, RestorationCandidate, RestorationDisposition, RestorationLocation,
    RestorationReview, RestorationSelection, RestorationSource, RESTORATION_REVIEW_NAME,
    RESTORATION_REVIEW_SCHEMA,
};
pub use schema::{
    art_direction, firewall_check, format_normalizer, schema_for, semantic_chapter, Schema,
};
pub use skill::{parse_skill_md, Skill, SkillError, SkillManifest};
pub use system_panel_review::{
    AuthoredSystemPanelPlan, SystemPanelAudit, SystemPanelLine, SystemPanelReview,
    SystemPanelSelection, SYSTEM_PANEL_REVIEW_NAME, SYSTEM_PANEL_REVIEW_SCHEMA,
};
pub use verse_review::{
    AuthoredVersePlan, NativeVerseLineState, VerseDisposition, VerseIntegrityAudit, VerseLineAudit,
    VerseReview, VerseSelection, VerseStanzaAudit, VERSE_REVIEW_NAME, VERSE_REVIEW_SCHEMA,
};
