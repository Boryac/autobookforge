//! 输出 Schema 校验 + 幻觉防火墙。
//!
//! 技能输出是**结构化指令**（JSON），必须同时满足两道闸门：
//! 1. **Schema** —— 递归校验字段存在性与类型；
//! 2. **幻觉防火墙** —— 任何层级都不得出现 `html` / `final_text` / `body_html` 等
//!    直出字段，也不得出现形似整篇 HTML 文档的字符串。

use serde_json::Value;

/// 递归 Schema 节点。
#[derive(Debug, Clone)]
pub enum Schema {
    Object {
        fields: Vec<(String, Schema, bool)>,
        forbid: Vec<String>,
    },
    Array(Box<Schema>),
    String,
    Number,
    Bool,
    Any,
}

impl Schema {
    /// 校验一个 JSON 值是否满足本 Schema；失败返回人类可读的路径化错误。
    pub fn validate(&self, value: &Value, path: &str) -> Result<(), String> {
        match self {
            Schema::Object { fields, forbid } => {
                let obj = value
                    .as_object()
                    .ok_or_else(|| format!("{path} 期望对象，实际为 {}", type_name(value)))?;
                for key in forbid {
                    if obj.contains_key(key) {
                        return Err(format!("{path} 含被禁止字段 `{key}`（不得直出 HTML/原文）"));
                    }
                }
                for (name, sub, required) in fields {
                    match obj.get(name) {
                        Some(v) => sub.validate(v, &format!("{path}.{name}"))?,
                        None if *required => {
                            return Err(format!("{path} 缺少必填字段 `{name}`"));
                        }
                        None => {}
                    }
                }
                Ok(())
            }
            Schema::Array(inner) => {
                let arr = value
                    .as_array()
                    .ok_or_else(|| format!("{path} 期望数组，实际为 {}", type_name(value)))?;
                for (i, v) in arr.iter().enumerate() {
                    inner.validate(v, &format!("{path}[{i}]"))?;
                }
                Ok(())
            }
            Schema::String => {
                if value.is_string() {
                    Ok(())
                } else {
                    Err(format!("{path} 期望字符串，实际为 {}", type_name(value)))
                }
            }
            Schema::Number => {
                if value.is_number() {
                    Ok(())
                } else {
                    Err(format!("{path} 期望数字，实际为 {}", type_name(value)))
                }
            }
            Schema::Bool => {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err(format!("{path} 期望布尔，实际为 {}", type_name(value)))
                }
            }
            Schema::Any => Ok(()),
        }
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "布尔",
        Value::Number(_) => "数字",
        Value::String(_) => "字符串",
        Value::Array(_) => "数组",
        Value::Object(_) => "对象",
    }
}

fn obj(fields: Vec<(&str, Schema, bool)>, forbid: &[&str]) -> Schema {
    Schema::Object {
        fields: fields
            .into_iter()
            .map(|(n, s, r)| (n.to_string(), s, r))
            .collect(),
        forbid: forbid.iter().map(|s| s.to_string()).collect(),
    }
}

const FORBID: &[&str] = &[
    "html",
    "html_doc",
    "body_html",
    "final_text",
    "final_html",
    "page_html",
];

/// 按 `output_schema` 标识返回内置 Schema。
pub fn schema_for(id: &str) -> Option<Schema> {
    match id {
        "art-direction" => Some(art_direction()),
        "semantic-chapter" => Some(semantic_chapter()),
        "format-normalizer" => Some(format_normalizer()),
        _ => editorial_schema(id),
    }
}

/// Contracts for source-grounded editorial skills.
fn editorial_schema(id: &str) -> Option<Schema> {
    let (key, fields) = match id {
        "dialogue-classifier" => (
            "dialogues",
            vec![
                ("line", Schema::Number, true),
                ("excerpt", Schema::String, true),
                ("kind", Schema::String, true),
            ],
        ),
        "system-panel" | "poetry-detector" => (
            if id == "system-panel" {
                "panels"
            } else {
                "poems"
            },
            vec![
                ("start_line", Schema::Number, true),
                ("end_line", Schema::Number, true),
                ("kind", Schema::String, true),
            ],
        ),
        "historical-annotator" => (
            "references",
            vec![
                ("line", Schema::Number, true),
                ("token", Schema::String, true),
                ("status", Schema::String, true),
            ],
        ),
        "glossary-extractor" => (
            "terms",
            vec![
                ("line", Schema::Number, true),
                ("term", Schema::String, true),
                ("definition", Schema::String, true),
            ],
        ),
        "anti-piracy-cleaner" => (
            "candidates",
            vec![
                ("line", Schema::Number, true),
                ("excerpt", Schema::String, true),
                ("reason", Schema::String, true),
            ],
        ),
        "alt-text-writer" => (
            "images",
            vec![
                ("id", Schema::String, true),
                ("alt", Schema::String, true),
                ("status", Schema::String, true),
            ],
        ),
        "de-censorship" => (
            "redactions",
            vec![
                ("line", Schema::Number, true),
                ("marker", Schema::String, true),
                ("status", Schema::String, true),
            ],
        ),
        _ => return None,
    };
    Some(obj(
        vec![(key, Schema::Array(Box::new(obj(fields, FORBID))), true)],
        FORBID,
    ))
}

/// 美术指导输出 Schema：`{ style_sheet: VisualStyleSheet }`。
pub fn art_direction() -> Schema {
    let palette = obj(
        vec![
            ("background", Schema::String, true),
            ("foreground", Schema::String, true),
            ("accent", Schema::String, true),
        ],
        FORBID,
    );
    let typography = obj(
        vec![
            ("display_family", Schema::String, true),
            ("body_family", Schema::String, true),
        ],
        FORBID,
    );
    let style_sheet = obj(
        vec![
            ("name", Schema::String, true),
            ("palette", palette, true),
            ("typography", typography, true),
            ("motif", Schema::String, true),
            ("line_weight", Schema::Number, true),
            ("density", Schema::Number, true),
            ("corner_radius", Schema::Number, true),
        ],
        FORBID,
    );
    obj(vec![("style_sheet", style_sheet, true)], FORBID)
}

/// 语义分章输出 Schema：`{ chapters: [{title, blocks[], summary?}] }`。
pub fn semantic_chapter() -> Schema {
    let chapter = obj(
        vec![
            ("title", Schema::String, true),
            ("blocks", Schema::Array(Box::new(Schema::String)), true),
            ("summary", Schema::String, false),
        ],
        FORBID,
    );
    obj(
        vec![("chapters", Schema::Array(Box::new(chapter)), true)],
        FORBID,
    )
}

/// 格式归一化输出 Schema：`{ normalizations: [{find, replace, reason?}] }`。
pub fn format_normalizer() -> Schema {
    let rule = obj(
        vec![
            ("find", Schema::String, true),
            ("replace", Schema::String, true),
            ("reason", Schema::String, false),
        ],
        FORBID,
    );
    obj(
        vec![("normalizations", Schema::Array(Box::new(rule)), true)],
        FORBID,
    )
}

/// 幻觉防火墙：递归扫描整棵 JSON，禁止直出 HTML/原文的字段与字符串。
///
/// 复用 [`abf_proofread::firewall::contains_html`] 做 HTML 特征探测，保证与精校引擎同一判据。
pub fn firewall_check(value: &Value) -> Result<(), String> {
    walk(value, "$")
}

fn walk(v: &Value, path: &str) -> Result<(), String> {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                let kl = k.to_ascii_lowercase();
                if FORBID.contains(&kl.as_str()) {
                    return Err(format!(
                        "{path} 含禁止字段 `{k}`（技能不得直写原文/直出 HTML）"
                    ));
                }
                walk(child, &format!("{path}.{k}"))?;
            }
            Ok(())
        }
        Value::Array(arr) => {
            for (i, child) in arr.iter().enumerate() {
                walk(child, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        Value::String(s) => {
            if abf_proofread::firewall::contains_html(s) {
                return Err(format!("{path} 疑似整篇 HTML 文档，被拦截"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn art_direction_accepts_valid() {
        let v = json!({"style_sheet":{
            "name":"清冷","palette":{"background":"#000","foreground":"#fff","accent":"#38bdf8"},
            "typography":{"display_family":"serif","body_family":"serif"},
            "motif":"Landscape","line_weight":1.0,"density":0.4,"corner_radius":0.2
        }});
        assert!(art_direction().validate(&v, "$").is_ok());
        assert!(firewall_check(&v).is_ok());
    }

    #[test]
    fn rejects_missing_field() {
        let v = json!({"style_sheet":{"name":"x"}});
        assert!(art_direction().validate(&v, "$").is_err());
    }

    #[test]
    fn firewall_blocks_html_and_final_text() {
        let v = json!({"chapters":[],"final_text":"x"});
        assert!(firewall_check(&v).is_err());
        let v2 = json!({"chapters":[{"title":"a","blocks":["<html><body>hi</body></html>"]}]});
        assert!(firewall_check(&v2).is_err());
    }
}
