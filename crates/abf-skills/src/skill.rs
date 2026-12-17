//! SKILL.md 声明式技能：YAML frontmatter + Markdown 规范正文。
//!
//! 一份 SKILL.md 由两部分组成：
//! - **frontmatter**（`---` 包裹）：`name` / `domain` / `requires` / `output_schema`；
//! - **正文**：`# 领域规范` / `# Few-shot` / `# 输出Schema` 三段式说明。
//!
//! 解析器刻意保持极简（不引入 YAML 依赖），只识别上述扁平结构。

use serde::{Deserialize, Serialize};

/// 技能解析 / 校验错误。
#[derive(Debug, thiserror::Error)]
pub enum SkillError {
    #[error("缺少 frontmatter（应以上一行 --- 开始）")]
    MissingFrontmatter,
    #[error("frontmatter 未闭合")]
    UnclosedFrontmatter,
    #[error("缺少必填字段：{0}")]
    MissingField(String),
    #[error("JSON 解析失败：{0}")]
    Json(String),
    #[error("Schema 校验失败：{0}")]
    Schema(String),
    #[error("幻觉防火墙拦截：{0}")]
    Firewall(String),
    #[error("未知技能：{0}")]
    UnknownSkill(String),
}

/// 技能清单（frontmatter）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillManifest {
    pub name: String,
    pub domain: String,
    pub requires: Vec<String>,
    pub output_schema: String,
}

/// 一份解析后的技能。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub manifest: SkillManifest,
    /// 正文（去除 frontmatter），即领域规范 / few-shot / schema 说明。
    pub body: String,
}

impl Skill {
    /// 构造发送给 LLM 的完整提示：规范正文 + 待处理输入。
    pub fn prompt_for(&self, input: &serde_json::Value) -> String {
        format!(
            "{body}\n\n# 输入\n{input}\n\n# 要求\n只输出符合 output_schema={schema} 的单个 JSON 对象，不得输出 HTML 或最终原文。",
            body = self.body,
            input = input,
            schema = self.manifest.output_schema
        )
    }
}

/// 解析一份 SKILL.md。
pub fn parse_skill_md(text: &str) -> Result<Skill, SkillError> {
    let mut lines = text.lines();
    // 找到首个非空行必须是 ---
    let mut first = None;
    for l in lines.by_ref() {
        if l.trim().is_empty() {
            continue;
        }
        first = Some(l);
        break;
    }
    match first {
        Some(l) if l.trim() == "---" => {}
        _ => return Err(SkillError::MissingFrontmatter),
    }

    let mut fm_lines: Vec<String> = Vec::new();
    let mut closed = false;
    let mut body = String::new();
    for l in lines {
        if !closed {
            if l.trim() == "---" {
                closed = true;
            } else {
                fm_lines.push(l.to_string());
            }
        } else {
            body.push_str(l);
            body.push('\n');
        }
    }
    if !closed {
        return Err(SkillError::UnclosedFrontmatter);
    }

    let manifest = parse_frontmatter(&fm_lines)?;
    Ok(Skill {
        manifest,
        body: body.trim_start_matches('\n').to_string(),
    })
}

fn parse_frontmatter(lines: &[String]) -> Result<SkillManifest, SkillError> {
    let mut name = None;
    let mut domain = None;
    let mut requires: Vec<String> = Vec::new();
    let mut output_schema = None;
    let mut in_requires_block = false;

    for raw in lines {
        let line = raw.trim_end();
        if line.trim().is_empty() {
            in_requires_block = false;
            continue;
        }
        // 块状列表项：`  - item`
        if let Some(rest) = line.trim_start().strip_prefix('-') {
            if in_requires_block {
                requires.push(rest.trim().to_string());
                continue;
            }
        }

        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        in_requires_block = false;
        match key {
            "name" => name = Some(val.to_string()),
            "domain" => domain = Some(val.to_string()),
            "output_schema" => output_schema = Some(val.to_string()),
            "requires" => {
                if val.is_empty() {
                    in_requires_block = true;
                } else {
                    requires = parse_flow_list(val);
                }
            }
            _ => {}
        }
    }

    Ok(SkillManifest {
        name: name.ok_or_else(|| SkillError::MissingField("name".into()))?,
        domain: domain.unwrap_or_else(|| "general".to_string()),
        requires,
        output_schema: output_schema
            .ok_or_else(|| SkillError::MissingField("output_schema".into()))?,
    })
}

/// 解析 `[a, b, c]` 形式的流式列表。
fn parse_flow_list(val: &str) -> Vec<String> {
    let inner = val.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flow_and_block_lists() {
        let md = "---\nname: demo\ndomain: visual\nrequires: [a, b]\noutput_schema: art-direction\n---\n# 正文\n内容\n";
        let s = parse_skill_md(md).unwrap();
        assert_eq!(s.manifest.name, "demo");
        assert_eq!(s.manifest.requires, vec!["a", "b"]);
        assert!(s.body.contains("# 正文"));

        let md2 = "---\nname: d2\nrequires:\n  - x\n  - y\noutput_schema: s\n---\nbody";
        let s2 = parse_skill_md(md2).unwrap();
        assert_eq!(s2.manifest.requires, vec!["x", "y"]);
    }

    #[test]
    fn rejects_missing_frontmatter() {
        assert!(matches!(
            parse_skill_md("# no frontmatter"),
            Err(SkillError::MissingFrontmatter)
        ));
    }
}
