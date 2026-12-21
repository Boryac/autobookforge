//! 技能包规范：`pack.toml`（元数据）+ `SKILL.md`（声明式技能）+ 可选 `schema.json`
//! + `fixtures/*.json`（样例输出）+ `LICENSE`（许可全文）。
//!
//! 一个技能包是一个社区可提交、可校验、可分发的单元；目录布局固定，便于审核与索引。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::SkillRegError;

/// 技能包清单（`pack.toml`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPackManifest {
    /// 技能名（须与 `SKILL.md` frontmatter 的 `name` 一致）。
    pub name: String,
    /// 版本（semver 字符串）。
    pub version: String,
    /// 领域（如 `visual` / `proofread`）。
    pub domain: String,
    /// 输出 Schema 标识（内置 schema id，或自定义时指向 `schema.json`）。
    pub output_schema: String,
    #[serde(default)]
    pub author: String,
    /// 许可 SPDX 标识。
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// 最低引擎版本。
    #[serde(default = "default_min_engine")]
    pub min_engine: String,
}

fn default_min_engine() -> String {
    "0.1.0".to_string()
}

impl SkillPackManifest {
    /// 从 `pack.toml` 文本解析。
    pub fn from_toml(text: &str) -> Result<Self, SkillRegError> {
        toml::from_str(text).map_err(|e| SkillRegError::Toml(e.to_string()))
    }

    /// 序列化。
    pub fn to_toml(&self) -> Result<String, SkillRegError> {
        toml::to_string(self).map_err(|e| SkillRegError::Toml(e.to_string()))
    }

    /// 语义校验。
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.name.trim().is_empty() {
            errors.push("name 不可为空".into());
        }
        if self.version.trim().is_empty() {
            errors.push("version 不可为空".into());
        }
        if self.domain.trim().is_empty() {
            errors.push("domain 不可为空".into());
        }
        if self.output_schema.trim().is_empty() {
            errors.push("output_schema 不可为空".into());
        }
        if self.license.trim().is_empty() {
            errors.push("license 不可为空（社区包必须声明许可）".into());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// 一份技能包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillPack {
    /// 清单。
    pub manifest: SkillPackManifest,
    /// `SKILL.md` 原文。
    pub skill_md: String,
    /// 自定义 `schema.json` 原文（可选；内置 schema 时为空）。
    pub schema_json: Option<String>,
    /// 样例输出：文件名 → JSON 文本。
    pub fixtures: BTreeMap<String, String>,
    /// 许可全文。
    pub license_text: String,
}

impl SkillPack {
    /// 以部件构造。
    pub fn from_parts(
        manifest: SkillPackManifest,
        skill_md: impl Into<String>,
        schema_json: Option<String>,
        fixtures: BTreeMap<String, String>,
        license_text: impl Into<String>,
    ) -> Self {
        Self {
            manifest,
            skill_md: skill_md.into(),
            schema_json,
            fixtures,
            license_text: license_text.into(),
        }
    }

    /// 从目录加载：读取 `pack.toml` / `SKILL.md` / `schema.json` / `fixtures/*.json` / `LICENSE`。
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self, SkillRegError> {
        let dir = dir.as_ref();
        let manifest_text = std::fs::read_to_string(dir.join("pack.toml"))?;
        let manifest = SkillPackManifest::from_toml(&manifest_text)?;
        let skill_md = std::fs::read_to_string(dir.join("SKILL.md"))?;

        let schema_json = std::fs::read_to_string(dir.join("schema.json")).ok();
        let license_text = std::fs::read_to_string(dir.join("LICENSE")).unwrap_or_default();

        let mut fixtures = BTreeMap::new();
        let fx_dir = dir.join("fixtures");
        if fx_dir.is_dir() {
            for entry in std::fs::read_dir(&fx_dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("fixture.json")
                        .to_string();
                    fixtures.insert(name, std::fs::read_to_string(&path)?);
                }
            }
        }

        Ok(Self {
            manifest,
            skill_md,
            schema_json,
            fixtures,
            license_text,
        })
    }
}

/// 解析语义化版本三元组；非法返回 `None`。
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 语义化版本比较（非法版本排最前）。
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (None, None) => a.cmp(b),
    }
}

/// 技能包内容校验和（规范化拼接，确定性）。
pub fn pack_checksum(pack: &SkillPack) -> String {
    let mut s = String::new();
    s.push_str(&pack.manifest.name);
    s.push('\u{1}');
    s.push_str(&pack.manifest.version);
    s.push('\u{1}');
    s.push_str(&pack.skill_md);
    s.push('\u{1}');
    s.push_str(pack.schema_json.as_deref().unwrap_or(""));
    for (k, v) in &pack.fixtures {
        s.push('\u{2}');
        s.push_str(k);
        s.push('\u{1}');
        s.push_str(v);
    }
    s.push('\u{1}');
    s.push_str(&pack.license_text);
    blake3::hash(s.as_bytes()).to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_roundtrip_and_validate() {
        let toml = r#"
name = "art-direction-plus"
version = "1.0.0"
domain = "visual"
output_schema = "art-direction"
author = "community"
license = "MIT"
tags = ["visual", "art"]
"#;
        let m = SkillPackManifest::from_toml(toml).expect("解析");
        m.validate().expect("校验");
        assert_eq!(m.min_engine, "0.1.0");
        let t = m.to_toml().unwrap();
        let back = SkillPackManifest::from_toml(&t).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn missing_license_fails_validation() {
        let m = SkillPackManifest {
            name: "x".into(),
            version: "1".into(),
            domain: "d".into(),
            output_schema: "s".into(),
            author: String::new(),
            license: String::new(),
            description: String::new(),
            tags: Vec::new(),
            min_engine: "0.1.0".into(),
        };
        assert!(m.validate().is_err());
    }

    #[test]
    fn checksum_deterministic() {
        let m = SkillPackManifest {
            name: "a".into(),
            version: "1".into(),
            domain: "d".into(),
            output_schema: "s".into(),
            author: String::new(),
            license: "MIT".into(),
            description: String::new(),
            tags: Vec::new(),
            min_engine: "0.1.0".into(),
        };
        let p = SkillPack::from_parts(m, "# body", None, BTreeMap::new(), "MIT");
        assert_eq!(pack_checksum(&p), pack_checksum(&p.clone()));
    }
}
