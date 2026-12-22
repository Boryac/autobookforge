//! 技能执行引擎：Schema 校验 + 幻觉防火墙，并在美术指导场景下把结构化指令
//! 转交底层确定性渲染契约（[`abf_visual::VisualStyleSheet`]）。

use abf_visual::{CoverPalette, Motif, Typography, VisualStyleSheet};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ad_review::{self, AdReview, AdReviewSelection, AD_REVIEW_NAME, AD_REVIEW_SCHEMA};
use crate::alt_text_review::{
    self, AltTextEvidence, AltTextReview, AltTextSelection, ALT_TEXT_REVIEW_NAME,
    ALT_TEXT_REVIEW_SCHEMA,
};
use crate::art_review::{
    self, ArtReview, ArtReviewSelection, ArtReviewSource, CoverReviewDraft, ART_REVIEW_NAME,
    ART_REVIEW_SCHEMA,
};
use crate::builtin::builtin_skills;
use crate::chapter_plan::{
    self, AuthoredChapterPlan, ChapterPlanReview, ChapterPlanSelection, CHAPTER_PLAN_NAME,
    CHAPTER_PLAN_SCHEMA,
};
use crate::dialogue_review::{
    self, AuthoredDialoguePlan, DialogueReview, DialogueSelection, DIALOGUE_REVIEW_NAME,
    DIALOGUE_REVIEW_SCHEMA,
};
use crate::glossary_review::{
    self, AuthoredGlossaryPlan, GlossaryReview, GlossarySelection, GLOSSARY_REVIEW_NAME,
    GLOSSARY_REVIEW_SCHEMA,
};
use crate::historical_note_review::{
    self, AuthoredHistoricalNotePlan, HistoricalNoteReview, HistoricalNoteSelection,
    HistoricalNoteSource, HISTORICAL_NOTE_REVIEW_NAME, HISTORICAL_NOTE_REVIEW_SCHEMA,
};
use crate::restoration_review::{
    self, RestorationAnchor, RestorationReview, RestorationSelection, RestorationSource,
    RESTORATION_REVIEW_NAME, RESTORATION_REVIEW_SCHEMA,
};
use crate::schema::{firewall_check, schema_for};
use crate::skill::{Skill, SkillError};
use crate::system_panel_review::{
    self, AuthoredSystemPanelPlan, SystemPanelReview, SystemPanelSelection,
    SYSTEM_PANEL_REVIEW_NAME, SYSTEM_PANEL_REVIEW_SCHEMA,
};
use crate::verse_review::{
    self, AuthoredVersePlan, VerseReview, VerseSelection, VERSE_REVIEW_NAME, VERSE_REVIEW_SCHEMA,
};

/// 技能执行结果：始终是**结构化指令**，绝不是原文或 HTML。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillOutput {
    pub skill: String,
    pub output_schema: String,
    pub output: Value,
}

/// 技能引擎：持有已加载技能集。
#[derive(Debug, Clone)]
pub struct SkillEngine {
    skills: Vec<Skill>,
}

impl Default for SkillEngine {
    fn default() -> Self {
        Self {
            skills: builtin_skills().unwrap_or_default(),
        }
    }
}

impl SkillEngine {
    /// 以内置技能集构造。
    pub fn with_builtins() -> Self {
        Self::default()
    }

    /// 以自定义技能集构造。
    pub fn new(skills: Vec<Skill>) -> Self {
        Self { skills }
    }

    pub fn skills(&self) -> &[Skill] {
        &self.skills
    }

    pub fn find(&self, name: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.manifest.name == name)
    }

    fn require_source_review(&self, name: &str, schema: &str) -> Result<(), SkillError> {
        let skill = self
            .find(name)
            .ok_or_else(|| SkillError::UnknownSkill(name.into()))?;
        if skill.manifest.output_schema != schema {
            return Err(SkillError::Schema(
                "source-bound skill manifest schema differs".into(),
            ));
        }
        Ok(())
    }

    /// Inspect exact source with the existing deterministic L1 review and no model calls.
    pub fn inspect_ad_review<'a>(
        &self,
        source: &'a str,
        protected: &abf_proofread::ProofreadConfig,
    ) -> Result<AdReview<'a>, SkillError> {
        self.require_source_review(AD_REVIEW_NAME, AD_REVIEW_SCHEMA)?;
        ad_review::inspect(source, protected)
    }

    /// Match an explicit local choice to the exact current source. Never applies a patch.
    pub fn choose_ad_review(
        &self,
        current_source: &str,
        review: &AdReview<'_>,
        choice_json: &str,
    ) -> Result<AdReviewSelection, SkillError> {
        self.require_source_review(AD_REVIEW_NAME, AD_REVIEW_SCHEMA)?;
        ad_review::select(current_source, review, choice_json)
    }

    /// Verify exact author-provided source and reference anchors without editing either.
    pub fn inspect_restoration<'a>(
        &self,
        source: RestorationSource<'a>,
        reference: RestorationSource<'a>,
        plan: &[RestorationAnchor<'_>],
    ) -> Result<RestorationReview<'a>, SkillError> {
        self.require_source_review(RESTORATION_REVIEW_NAME, RESTORATION_REVIEW_SCHEMA)?;
        restoration_review::inspect(source, reference, plan)
    }

    /// Return a review-only location from a currently exact, author-bound pair.
    pub fn choose_restoration(
        &self,
        current_source: &str,
        current_reference: &str,
        review: &RestorationReview<'_>,
        choice_json: &str,
    ) -> Result<RestorationSelection, SkillError> {
        self.require_source_review(RESTORATION_REVIEW_NAME, RESTORATION_REVIEW_SCHEMA)?;
        restoration_review::select(current_source, current_reference, review, choice_json)
    }

    /// Cross-check the complete author chapter plan against native ingest and original spans.
    pub fn inspect_chapter_plan<'a>(
        &self,
        source: &'a str,
        plan: &AuthoredChapterPlan<'_>,
    ) -> Result<ChapterPlanReview<'a>, SkillError> {
        self.require_source_review(CHAPTER_PLAN_NAME, CHAPTER_PLAN_SCHEMA)?;
        chapter_plan::inspect(source, plan)
    }

    /// Return exact verified chapter ranges for editor review; never applies a plan.
    pub fn choose_chapter_plan(
        &self,
        current_source: &str,
        review: &ChapterPlanReview<'_>,
        choice_json: &str,
    ) -> Result<ChapterPlanSelection, SkillError> {
        self.require_source_review(CHAPTER_PLAN_NAME, CHAPTER_PLAN_SCHEMA)?;
        chapter_plan::select(current_source, review, choice_json)
    }

    /// Verify author-registered terms and exact references and inspect native L2 advice.
    pub fn inspect_glossary<'a>(
        &self,
        source: &'a str,
        plan: &AuthoredGlossaryPlan<'_>,
        protected: &abf_proofread::ProofreadConfig,
    ) -> Result<GlossaryReview<'a>, SkillError> {
        self.require_source_review(GLOSSARY_REVIEW_NAME, GLOSSARY_REVIEW_SCHEMA)?;
        glossary_review::inspect(source, plan, protected)
    }

    /// Return exact glossary/advice locations on the original source, never replacements.
    pub fn choose_glossary(
        &self,
        current_source: &str,
        review: &GlossaryReview<'_>,
        choice_json: &str,
    ) -> Result<GlossarySelection, SkillError> {
        self.require_source_review(GLOSSARY_REVIEW_NAME, GLOSSARY_REVIEW_SCHEMA)?;
        glossary_review::select(current_source, review, choice_json)
    }

    /// Check exact authored dialogue turns and measure proposed overlaps with/without protection.
    pub fn inspect_dialogue<'a>(
        &self,
        source: &'a str,
        plan: &AuthoredDialoguePlan<'_>,
        protected: &abf_proofread::ProofreadConfig,
    ) -> Result<DialogueReview<'a>, SkillError> {
        self.require_source_review(DIALOGUE_REVIEW_NAME, DIALOGUE_REVIEW_SCHEMA)?;
        dialogue_review::inspect(source, plan, protected)
    }

    /// Select exact dialogue metadata for editorial review, not formatting or patch application.
    pub fn choose_dialogue(
        &self,
        current_source: &str,
        review: &DialogueReview<'_>,
        choice_json: &str,
    ) -> Result<DialogueSelection, SkillError> {
        self.require_source_review(DIALOGUE_REVIEW_NAME, DIALOGUE_REVIEW_SCHEMA)?;
        dialogue_review::select(current_source, review, choice_json)
    }

    /// Audit the actual native hard-line/stanza treatment of a literal author plan.
    pub fn inspect_verse<'a>(
        &self,
        source: &'a str,
        plan: &AuthoredVersePlan<'_>,
    ) -> Result<VerseReview<'a>, SkillError> {
        self.require_source_review(VERSE_REVIEW_NAME, VERSE_REVIEW_SCHEMA)?;
        verse_review::inspect(source, plan)
    }

    /// Return source-bound verse audit metadata without editing or rendering.
    pub fn choose_verse(
        &self,
        current_source: &str,
        review: &VerseReview<'_>,
        choice_json: &str,
    ) -> Result<VerseSelection, SkillError> {
        self.require_source_review(VERSE_REVIEW_NAME, VERSE_REVIEW_SCHEMA)?;
        verse_review::select(current_source, review, choice_json)
    }

    /// Validate exact author-supplied native SVGs for one manuscript and cover metadata.
    pub fn inspect_art_review<'a>(
        &self,
        source: ArtReviewSource<'a>,
        baseline: CoverReviewDraft<'a>,
        candidate: CoverReviewDraft<'a>,
    ) -> Result<ArtReview<'a>, SkillError> {
        self.require_source_review(ART_REVIEW_NAME, ART_REVIEW_SCHEMA)?;
        art_review::inspect(source, baseline, candidate)
    }

    /// Retain the baseline or record the exact alternative for human editorial review.
    pub fn choose_art_review(
        &self,
        current: ArtReviewSource<'_>,
        baseline_svg: &[u8],
        candidate_svg: &[u8],
        review: &ArtReview<'_>,
        choice_json: &str,
    ) -> Result<ArtReviewSelection, SkillError> {
        self.require_source_review(ART_REVIEW_NAME, ART_REVIEW_SCHEMA)?;
        art_review::select(current, baseline_svg, candidate_svg, review, choice_json)
    }

    /// Audit an explicit native-located system panel without interpreting its values.
    pub fn inspect_system_panel<'a>(
        &self,
        source: &'a str,
        plan: &AuthoredSystemPanelPlan<'_>,
        author: &abf_proofread::ProofreadConfig,
    ) -> Result<SystemPanelReview<'a>, SkillError> {
        self.require_source_review(SYSTEM_PANEL_REVIEW_NAME, SYSTEM_PANEL_REVIEW_SCHEMA)?;
        system_panel_review::inspect(source, plan, author)
    }

    /// Retain the baseline or return exact panel bounds for human review, never apply formatting.
    pub fn choose_system_panel(
        &self,
        current_source: &str,
        review: &SystemPanelReview<'_>,
        choice_json: &str,
    ) -> Result<SystemPanelSelection, SkillError> {
        self.require_source_review(SYSTEM_PANEL_REVIEW_NAME, SYSTEM_PANEL_REVIEW_SCHEMA)?;
        system_panel_review::select(current_source, review, choice_json)
    }

    /// Audit one exact scholarly-note anchor and one author-supplied reference quotation.
    pub fn inspect_historical_note<'a>(
        &self,
        source: HistoricalNoteSource<'a>,
        plan: &AuthoredHistoricalNotePlan<'_>,
        author: &abf_proofread::ProofreadConfig,
    ) -> Result<HistoricalNoteReview<'a>, SkillError> {
        self.require_source_review(HISTORICAL_NOTE_REVIEW_NAME, HISTORICAL_NOTE_REVIEW_SCHEMA)?;
        historical_note_review::inspect(source, plan, author)
    }

    /// Return bibliographic review coordinates, not historical verification or edits.
    pub fn choose_historical_note(
        &self,
        current: HistoricalNoteSource<'_>,
        review: &HistoricalNoteReview<'_>,
        choice_json: &str,
    ) -> Result<HistoricalNoteSelection, SkillError> {
        self.require_source_review(HISTORICAL_NOTE_REVIEW_NAME, HISTORICAL_NOTE_REVIEW_SCHEMA)?;
        historical_note_review::select(current, review, choice_json)
    }

    /// Cross-check exact independently reviewed Python figure/alt evidence without image decoding.
    pub fn inspect_alt_text<'a>(
        &self,
        current: AltTextEvidence<'_>,
        python_verified: AltTextEvidence<'a>,
    ) -> Result<AltTextReview<'a>, SkillError> {
        self.require_source_review(ALT_TEXT_REVIEW_NAME, ALT_TEXT_REVIEW_SCHEMA)?;
        alt_text_review::inspect(current, python_verified)
    }

    /// Retain baseline or return an existing author decision for editorial review.
    pub fn choose_alt_text(
        &self,
        current: AltTextEvidence<'_>,
        review: &AltTextReview<'_>,
        choice_json: &str,
    ) -> Result<AltTextSelection, SkillError> {
        self.require_source_review(ALT_TEXT_REVIEW_NAME, ALT_TEXT_REVIEW_SCHEMA)?;
        alt_text_review::select(current, review, choice_json)
    }

    /// 执行一个技能：对 LLM 返回的 JSON 依次做幻觉防火墙 + Schema 校验。
    ///
    /// 只接受**结构化指令**；被拦截或不合规即失败，绝不透传。
    /// Run one of the rule-based editorial skills without a model or resource access.
    /// The result passes the same firewall and schema as a model's suggested output.
    pub fn preview_offline(
        &self,
        skill_name: &str,
        input: &Value,
    ) -> Result<SkillOutput, SkillError> {
        self.find(skill_name)
            .ok_or_else(|| SkillError::UnknownSkill(skill_name.into()))?;
        let output = crate::editorial::run(skill_name, input)?;
        self.apply(skill_name, &output.to_string())
    }

    pub fn apply(&self, skill_name: &str, llm_json: &str) -> Result<SkillOutput, SkillError> {
        let skill = self
            .find(skill_name)
            .ok_or_else(|| SkillError::UnknownSkill(skill_name.to_string()))?;
        if matches!(
            skill_name,
            AD_REVIEW_NAME
                | RESTORATION_REVIEW_NAME
                | CHAPTER_PLAN_NAME
                | GLOSSARY_REVIEW_NAME
                | DIALOGUE_REVIEW_NAME
                | VERSE_REVIEW_NAME
                | ART_REVIEW_NAME
                | SYSTEM_PANEL_REVIEW_NAME
                | HISTORICAL_NOTE_REVIEW_NAME
                | ALT_TEXT_REVIEW_NAME
        ) || skill.manifest.output_schema == AD_REVIEW_SCHEMA
        {
            return Err(SkillError::Schema(
                "this skill requires its dedicated source-bound native review API".into(),
            ));
        }
        let value: Value =
            serde_json::from_str(llm_json).map_err(|e| SkillError::Json(e.to_string()))?;

        // 闸门一：幻觉防火墙（禁止直出 HTML / 原文）。
        firewall_check(&value).map_err(SkillError::Firewall)?;

        // 闸门二：Schema。
        let schema = schema_for(&skill.manifest.output_schema).ok_or_else(|| {
            SkillError::Schema(format!("未注册 Schema: {}", skill.manifest.output_schema))
        })?;
        schema.validate(&value, "$").map_err(SkillError::Schema)?;

        Ok(SkillOutput {
            skill: skill.manifest.name.clone(),
            output_schema: skill.manifest.output_schema.clone(),
            output: value,
        })
    }
}

/// 把已通过校验的 `art-direction` 输出转换为底层渲染契约。
///
/// 这一步是「技能只出指令、底层负责执行」铁律的落点：LLM 只给出样式数值，
/// 真正的封面/页面仍由 `abf-visual` 的确定性渲染器生成。
pub fn style_sheet_from_output(output: &Value) -> Option<VisualStyleSheet> {
    let ss = output.get("style_sheet")?;
    let palette = ss.get("palette")?;
    let typography = ss.get("typography")?;

    Some(VisualStyleSheet {
        name: ss.get("name")?.as_str()?.to_string(),
        palette: CoverPalette {
            background: palette.get("background")?.as_str()?.to_string(),
            foreground: palette.get("foreground")?.as_str()?.to_string(),
            accent: palette.get("accent")?.as_str()?.to_string(),
        },
        typography: Typography {
            display_family: typography.get("display_family")?.as_str()?.to_string(),
            body_family: typography.get("body_family")?.as_str()?.to_string(),
        },
        motif: parse_motif(ss.get("motif")?.as_str()?)?,
        line_weight: ss.get("line_weight")?.as_f64()? as f32,
        density: ss.get("density")?.as_f64()? as f32,
        corner_radius: ss.get("corner_radius")?.as_f64()? as f32,
    })
}

fn parse_motif(s: &str) -> Option<Motif> {
    Some(match s {
        "Geometric" => Motif::Geometric,
        "Floral" => Motif::Floral,
        "Landscape" => Motif::Landscape,
        "Botanical" => Motif::Botanical,
        "Minimal" => Motif::Minimal,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn art_direction_end_to_end() {
        let engine = SkillEngine::with_builtins();
        let json = json!({"style_sheet":{
            "name":"清冷","palette":{"background":"#0f172a","foreground":"#e2e8f0","accent":"#38bdf8"},
            "typography":{"display_family":"serif","body_family":"serif"},
            "motif":"Landscape","line_weight":1.0,"density":0.35,"corner_radius":0.15
        }}).to_string();
        let out = engine.apply("art-direction", &json).unwrap();
        let sheet = style_sheet_from_output(&out.output).unwrap();
        assert_eq!(sheet.motif, Motif::Landscape);
        assert_eq!(sheet.accent(), "#38bdf8");
    }

    #[test]
    fn deterministic_preview_skills_return_valid_source_grounded_rows() {
        let engine = SkillEngine::with_builtins();
        let cases = [
            (
                "dialogue-classifier",
                json!({"text":"Narration\nALICE: Hi\n“你好”"}),
                "dialogues",
                2,
            ),
            (
                "system-panel",
                json!({"text":":::system\nHP: 10\n:::\n:::system\nUnclosed"}),
                "panels",
                1,
            ),
            (
                "poetry-detector",
                json!({"text":":::poem\nwind\n:::\n:::system\nHP: 10\n:::"}),
                "poems",
                1,
            ),
            (
                "historical-annotator",
                json!({"text":"1911 年 · 2025 年 · 123456"}),
                "references",
                2,
            ),
            (
                "glossary-extractor",
                json!({"text":"Proof\n: A test impression.\nFolio::Page number"}),
                "terms",
                2,
            ),
            (
                "anti-piracy-cleaner",
                json!({"text":"版权：关注公众号下载\n加入QQ群 123 下载"}),
                "candidates",
                1,
            ),
            (
                "alt-text-writer",
                json!({"images":[{"id":"cover","description":"Blue circle"},{"id":"fig-a"}]}),
                "images",
                2,
            ),
            (
                "de-censorship",
                json!({"text":"这里有[删节]，但 *** 不是有来源的删节。"}),
                "redactions",
                1,
            ),
        ];
        for (skill, input, key, count) in cases {
            let out = engine.preview_offline(skill, &input).unwrap();
            assert_eq!(out.output[key].as_array().unwrap().len(), count, "{skill}");
            assert!(engine.apply(skill, &out.output.to_string()).is_ok());
            assert!(engine.apply(skill, "{}").is_err());
        }
        let alt = engine
            .preview_offline("alt-text-writer", &json!({"images":[{"id":"figure"}]}))
            .unwrap();
        assert_eq!(alt.output["images"][0]["alt"], "");
        assert_eq!(alt.output["images"][0]["status"], "needs-review");
        assert!(engine
            .preview_offline(
                "alt-text-writer",
                &json!({"images":[{"id":"figure","description":123}]})
            )
            .is_err());
        assert!(engine
            .preview_offline("dialogue-classifier", &json!({"text":123}))
            .is_err());
    }

    #[test]
    fn unknown_skill_errors() {
        let engine = SkillEngine::with_builtins();
        assert!(matches!(
            engine.apply("nope", "{}"),
            Err(SkillError::UnknownSkill(_))
        ));
    }

    #[test]
    fn firewall_blocks_html_output() {
        let engine = SkillEngine::with_builtins();
        let json = json!({"chapters":[{"title":"a","blocks":["<html><body>x</body></html>"]}]})
            .to_string();
        assert!(matches!(
            engine.apply("semantic-chapter", &json),
            Err(SkillError::Firewall(_))
        ));
    }
}
