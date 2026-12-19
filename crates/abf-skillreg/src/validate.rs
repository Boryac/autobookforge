//! 技能包双闸门校验：Schema（内置或自定义）+ 幻觉防火墙（复用 `abf-skills`）。
//!
//! 任何技能包的每个样例输出都必须同时通过两道闸门；任一含直出 HTML / 原文特征即判失败。
//! 这是 Editorial Skills「不得直写原文」铁律在社区分发环节的强制落地。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use abf_skills::{firewall_check, parse_skill_md, schema_for, Schema};

use crate::pack::SkillPack;

/// 生效的 Schema 类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchemaKind {
    /// 复用 `abf-skills` 内置 schema（按 id）。
    Builtin(String),
    /// 包内自定义 `schema.json`。
    Custom,
}

/// JSON 化的轻量 Schema（支持 object/array/string/number/bool/any）。
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SchemaSpec {
    /// 对象：字段表 + 必填 + 禁字段。
    Object {
        #[serde(default)]
        fields: BTreeMap<String, SchemaSpec>,
        #[serde(default)]
        required: Vec<String>,
        #[serde(default)]
        forbid: Vec<String>,
    },
    /// 数组。
    Array { items: Box<SchemaSpec> },
    /// 字符串。
    String,
    /// 数字。
    Number,
    /// 布尔。
    Bool,
    /// 任意。
    Any,
}

impl SchemaSpec {
    /// 递归校验。
    pub fn validate(&self, value: &Value, path: &str) -> Result<(), String> {
        match self {
            SchemaSpec::Object {
                fields,
                required,
                forbid,
            } => {
                let obj = value
                    .as_object()
                    .ok_or_else(|| format!("{path} 期望对象，实际为 {}", type_name(value)))?;
                for key in forbid {
                    if obj.contains_key(key) {
                        return Err(format!("{path} 含被禁止字段 `{key}`（不得直出 HTML/原文）"));
                    }
                }
                for name in required {
                    if !obj.contains_key(name) {
                        return Err(format!("{path} 缺少必填字段 `{name}`"));
                    }
                }
                for (name, sub) in fields {
                    if let Some(v) = obj.get(name) {
                        sub.validate(v, &format!("{path}.{name}"))?;
                    }
                }
                Ok(())
            }
            SchemaSpec::Array { items } => {
                let arr = value
                    .as_array()
                    .ok_or_else(|| format!("{path} 期望数组，实际为 {}", type_name(value)))?;
                for (i, v) in arr.iter().enumerate() {
                    items.validate(v, &format!("{path}[{i}]"))?;
                }
                Ok(())
            }
            SchemaSpec::String => value
                .is_string()
                .then_some(())
                .ok_or_else(|| format!("{path} 期望字符串，实际为 {}", type_name(value))),
            SchemaSpec::Number => value
                .is_number()
                .then_some(())
                .ok_or_else(|| format!("{path} 期望数字，实际为 {}", type_name(value))),
            SchemaSpec::Bool => value
                .is_boolean()
                .then_some(())
                .ok_or_else(|| format!("{path} 期望布尔，实际为 {}", type_name(value))),
            SchemaSpec::Any => Ok(()),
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

/// 校验结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackValidation {
    /// 是否全部通过。
    pub ok: bool,
    /// 生效的 Schema 类型。
    pub schema_kind: SchemaKind,
    /// 已检查的样例数。
    pub fixtures_checked: usize,
    /// 全部问题。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
}

enum Validator {
    Builtin(Schema),
    Custom(SchemaSpec),
}

impl Validator {
    fn validate(&self, v: &Value, path: &str) -> Result<(), String> {
        match self {
            Validator::Builtin(s) => s.validate(v, path),
            Validator::Custom(s) => s.validate(v, path),
        }
    }
}

/// 对技能包执行双闸门校验。
pub fn validate_pack(pack: &SkillPack) -> PackValidation {
    let mut issues = Vec::new();

    if let Err(errs) = pack.manifest.validate() {
        issues.extend(errs);
    }

    // 闸门零：SKILL.md 可解析，且与 pack.toml 声明一致。
    match parse_skill_md(&pack.skill_md) {
        Ok(skill) => {
            if skill.manifest.name != pack.manifest.name {
                issues.push(format!(
                    "SKILL.md name `{}` 与 pack.toml `{}` 不一致",
                    skill.manifest.name, pack.manifest.name
                ));
            }
            if skill.manifest.output_schema != pack.manifest.output_schema {
                issues.push(format!(
                    "SKILL.md output_schema `{}` 与 pack.toml `{}` 不一致",
                    skill.manifest.output_schema, pack.manifest.output_schema
                ));
            }
            if skill.body.trim().is_empty() {
                issues.push("SKILL.md 正文为空".into());
            }
        }
        Err(e) => issues.push(format!("SKILL.md 解析失败: {e}")),
    }

    if pack.license_text.trim().is_empty() {
        issues.push("缺少 LICENSE 全文（社区包必须携带许可）".into());
    }

    // 选择 Schema：优先自定义 schema.json，其次内置 schema。
    let (schema_kind, validator) = if let Some(json) = &pack.schema_json {
        match serde_json::from_str::<SchemaSpec>(json) {
            Ok(spec) => (SchemaKind::Custom, Some(Validator::Custom(spec))),
            Err(e) => {
                issues.push(format!("schema.json 解析失败: {e}"));
                (SchemaKind::Custom, None)
            }
        }
    } else if let Some(s) = schema_for(&pack.manifest.output_schema) {
        (
            SchemaKind::Builtin(pack.manifest.output_schema.clone()),
            Some(Validator::Builtin(s)),
        )
    } else {
        issues.push(format!(
            "output_schema `{}` 未注册且未提供 schema.json",
            pack.manifest.output_schema
        ));
        (SchemaKind::Builtin(pack.manifest.output_schema.clone()), None)
    };

    // 逐样例：Schema + 防火墙双闸门。
    let mut fixtures_checked = 0;
    for (name, text) in &pack.fixtures {
        fixtures_checked += 1;
        let value: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                issues.push(format!("样例 {name} 非法 JSON: {e}"));
                continue;
            }
        };
        if let Err(e) = firewall_check(&value) {
            issues.push(format!("样例 {name} 被幻觉防火墙拦截: {e}"));
        }
        if let Some(v) = &validator {
            if let Err(e) = v.validate(&value, "$") {
                issues.push(format!("样例 {name} Schema 校验失败: {e}"));
            }
        }
    }

    PackValidation {
        ok: issues.is_empty(),
        schema_kind,
        fixtures_checked,
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::SkillPackManifest;

    fn manifest(output_schema: &str) -> SkillPackManifest {
        SkillPackManifest {
            name: "art-plus".into(),
            version: "1.0.0".into(),
            domain: "visual".into(),
            output_schema: output_schema.into(),
            author: "community".into(),
            license: "MIT".into(),
            description: String::new(),
            tags: Vec::new(),
            min_engine: "0.1.0".into(),
        }
    }

    const SKILL_MD: &str = "---\nname: art-plus\ndomain: visual\noutput_schema: art-direction\n---\n# 规范\n保持配色一致。\n";

    fn fixture_ok() -> String {
        serde_json::json!({
            "style_sheet": {
                "name": "x",
                "palette": {"background":"#fff","foreground":"#000","accent":"#888"},
                "typography": {"display_family":"a","body_family":"b"},
                "motif": "Minimal",
                "line_weight": 1.0,
                "density": 0.5,
                "corner_radius": 4.0
            }
        })
        .to_string()
    }

    #[test]
    fn passes_builtin_schema_and_firewall() {
        let mut fx = BTreeMap::new();
        fx.insert("ok.json".to_string(), fixture_ok());
        let pack = SkillPack::from_parts(manifest("art-direction"), SKILL_MD, None, fx, "MIT text");
        let v = validate_pack(&pack);
        assert!(v.ok, "issues={:?}", v.issues);
        assert_eq!(v.schema_kind, SchemaKind::Builtin("art-direction".into()));
        assert_eq!(v.fixtures_checked, 1);
    }

    #[test]
    fn blocks_direct_html_fixture() {
        let mut fx = BTreeMap::new();
        fx.insert("bad.json".to_string(), r#"{"html":"<html><body>x</body></html>"}"#.to_string());
        let pack = SkillPack::from_parts(manifest("art-direction"), SKILL_MD, None, fx, "MIT");
        let v = validate_pack(&pack);
        assert!(!v.ok);
        assert!(v.issues.iter().any(|i| i.contains("防火墙")));
    }

    #[test]
    fn custom_schema_is_enforced() {
        let md = "---\nname: art-plus\ndomain: visual\noutput_schema: custom-x\n---\n# 规范\n";
        let schema = r#"{"type":"object","required":["value"],"fields":{"value":{"type":"number"}}}"#;
        let mut fx = BTreeMap::new();
        fx.insert("ok.json".into(), r#"{"value": 3}"#.into());
        let pack = SkillPack::from_parts(
            manifest("custom-x"),
            md,
            Some(schema.to_string()),
            fx,
            "MIT",
        );
        let v = validate_pack(&pack);
        assert!(v.ok, "issues={:?}", v.issues);
        assert_eq!(v.schema_kind, SchemaKind::Custom);

        let mut fx2 = BTreeMap::new();
        fx2.insert("bad.json".into(), r#"{"value": "not-number"}"#.into());
        let pack2 = SkillPack::from_parts(
            manifest("custom-x"),
            md,
            Some(schema.to_string()),
            fx2,
            "MIT",
        );
        assert!(!validate_pack(&pack2).ok);
    }
}
