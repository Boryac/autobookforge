//! 内置技能：以 SKILL.md 原文内嵌，运行时解析。

use crate::skill::{parse_skill_md, Skill, SkillError};

pub const ART_DIRECTION_MD: &str = r##"---
name: art-direction
domain: visual
requires: [abf-visual]
output_schema: art-direction
---
# 领域规范
你是资深书籍美术指导。依据输入的题材、基调、目标读者，推导一份全书统一、可复用的《视觉样式表》。
严禁直接生成 HTML、SVG、封面位图或任何最终页面代码；只输出结构化 JSON 指令，交由底层确定性渲染器执行。

# Few-shot
输入: {"genre":"仙侠","tone":"清冷","audience":"青年"}
输出: {"style_sheet":{"name":"清冷仙侠","palette":{"background":"#0f172a","foreground":"#e2e8f0","accent":"#38bdf8"},"typography":{"display_family":"'Noto Serif SC',serif","body_family":"'Noto Serif SC',serif"},"motif":"Landscape","line_weight":1.0,"density":0.35,"corner_radius":0.15}}

# 输出Schema
遵循 output_schema=art-direction；motif ∈ {Geometric,Floral,Landscape,Botanical,Minimal}；density/corner_radius ∈ [0,1]。不得新增 html/final_text 字段。
"##;

pub const SEMANTIC_CHAPTER_MD: &str = r##"---
name: semantic-chapter
domain: structure
requires: [abf-ir]
output_schema: semantic-chapter
---
# 领域规范
你是结构编辑。基于语义（而非固定行数）把连续文本块切分为合理章节，并为每章拟标题与一句话摘要。
只输出章节结构与**原文片段引用**，绝不改写或重写原文内容。

# Few-shot
输入: {"text":"……(若干段落)……"}
输出: {"chapters":[{"title":"第一章 山门","blocks":["天光未亮，他便起身。"],"summary":"主角清晨启程。"}]}

# 输出Schema
遵循 output_schema=semantic-chapter；blocks 为原文段落片段（不改写）。不得输出 html/final_text。
"##;

pub const FORMAT_NORMALIZER_MD: &str = r##"---
name: format-normalizer
domain: typesetting
requires: []
output_schema: format-normalizer
---
# 领域规范
你是排版规范师。识别文本中的格式不一致（全半角混用、多余空格、同义标点不一致等），
输出**查找-替换规则**清单，交由底层引擎统一执行，绝不直接改写正文。

# Few-shot
输入: {"text":"他说: “好” 。"}
输出: {"normalizations":[{"find":" 。","replace":"。","reason":"句号前冗余空格"}]}

# 输出Schema
遵循 output_schema=format-normalizer；每条规则含 find/replace，reason 可选。不得输出 html/final_text。
"##;

pub const AD_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-anti-piracy-cleaner/SKILL.md");

pub const RESTORATION_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-de-censorship/SKILL.md");

pub const CHAPTER_PLAN_MD: &str =
    include_str!("../../../skills/examples/skill-semantic-chapter/SKILL.md");

pub const GLOSSARY_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-glossary-extractor/SKILL.md");

pub const DIALOGUE_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-dialogue-classifier/SKILL.md");

pub const ART_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-art-director/SKILL.md");

pub const ALT_TEXT_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-alt-text-writer/SKILL.md");

pub const HISTORICAL_NOTE_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-historical-annotator/SKILL.md");

pub const SYSTEM_PANEL_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-system-panel/SKILL.md");

pub const VERSE_REVIEW_MD: &str =
    include_str!("../../../skills/examples/skill-poetry-detector/SKILL.md");

/// 全部内置技能（解析内嵌 SKILL.md）。
pub fn builtin_skills() -> Result<Vec<Skill>, SkillError> {
    [
        ART_DIRECTION_MD,
        SEMANTIC_CHAPTER_MD,
        FORMAT_NORMALIZER_MD,
        AD_REVIEW_MD,
        RESTORATION_REVIEW_MD,
        CHAPTER_PLAN_MD,
        GLOSSARY_REVIEW_MD,
        DIALOGUE_REVIEW_MD,
        VERSE_REVIEW_MD,
        ART_REVIEW_MD,
        SYSTEM_PANEL_REVIEW_MD,
        HISTORICAL_NOTE_REVIEW_MD,
        ALT_TEXT_REVIEW_MD,
    ]
    .into_iter()
    .chain(crate::editorial::EDITORIAL_SKILLS.iter().copied())
    .map(parse_skill_md)
    .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_builtins_parse() {
        let skills = super::builtin_skills().unwrap();
        assert_eq!(skills.len(), 21);
        let unique: std::collections::BTreeSet<_> =
            skills.iter().map(|s| &s.manifest.name).collect();
        assert_eq!(unique.len(), skills.len());
        assert!(skills.iter().filter(|s| !s.manifest.name.starts_with("skill-"))
            .all(|s| crate::schema::schema_for(&s.manifest.output_schema).is_some()));
        let names: Vec<_> = skills.iter().map(|s| s.manifest.name.as_str()).collect();
        assert!(names.contains(&"art-direction"));
        assert!(names.contains(&"semantic-chapter"));
        assert!(names.contains(&"format-normalizer"));
        assert!(names.contains(&crate::AD_REVIEW_NAME));
        assert!(names.contains(&crate::RESTORATION_REVIEW_NAME));
        assert!(names.contains(&crate::CHAPTER_PLAN_NAME));
        assert!(names.contains(&crate::GLOSSARY_REVIEW_NAME));
        assert!(names.contains(&crate::DIALOGUE_REVIEW_NAME));
        assert!(names.contains(&crate::VERSE_REVIEW_NAME));
        assert!(names.contains(&crate::ART_REVIEW_NAME));
        assert!(names.contains(&crate::SYSTEM_PANEL_REVIEW_NAME));
        assert!(names.contains(&crate::HISTORICAL_NOTE_REVIEW_NAME));
        assert!(names.contains(&crate::ALT_TEXT_REVIEW_NAME));
    }
}
