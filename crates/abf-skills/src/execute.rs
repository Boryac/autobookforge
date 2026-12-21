//! 技能执行引擎：Schema 校验 + 幻觉防火墙，并在美术指导场景下把结构化指令
//! 转交底层确定性渲染契约（[`abf_visual::VisualStyleSheet`]）。

use abf_visual::{CoverPalette, Motif, Typography, VisualStyleSheet};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::builtin::builtin_skills;
use crate::schema::{firewall_check, schema_for};
use crate::skill::{Skill, SkillError};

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
