//! 社区索引（`skills.json`）：登记已发布技能包的元数据、校验和与检索信息。

use serde::{Deserialize, Serialize};

use crate::pack::{pack_checksum, SkillPack};
use crate::SkillRegError;

/// 当前索引 schema 版本。
pub const SKILL_INDEX_SCHEMA_VERSION: u32 = 1;

/// 社区索引中的一条记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityEntry {
    pub name: String,
    pub version: String,
    pub domain: String,
    pub output_schema: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    /// 技能包内容校验和（blake3）。
    pub checksum: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: String,
}

/// 社区技能索引。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityIndex {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub skills: Vec<CommunityEntry>,
}

fn default_schema() -> u32 {
    SKILL_INDEX_SCHEMA_VERSION
}

impl CommunityIndex {
    /// 新建空索引。
    pub fn new() -> Self {
        Self {
            schema_version: SKILL_INDEX_SCHEMA_VERSION,
            skills: Vec::new(),
        }
    }

    /// 从 JSON 解析。
    pub fn from_json(text: &str) -> Result<Self, SkillRegError> {
        serde_json::from_str(text).map_err(|e| SkillRegError::Index(e.to_string()))
    }

    /// 序列化 JSON。
    pub fn to_json(&self) -> Result<String, SkillRegError> {
        serde_json::to_string_pretty(self).map_err(|e| SkillRegError::Index(e.to_string()))
    }

    /// 由技能包生成索引记录。
    pub fn entry_from_pack(pack: &SkillPack) -> CommunityEntry {
        CommunityEntry {
            name: pack.manifest.name.clone(),
            version: pack.manifest.version.clone(),
            domain: pack.manifest.domain.clone(),
            output_schema: pack.manifest.output_schema.clone(),
            author: pack.manifest.author.clone(),
            license: pack.manifest.license.clone(),
            checksum: pack_checksum(pack),
            tags: pack.manifest.tags.clone(),
            description: pack.manifest.description.clone(),
        }
    }

    /// 登记一条记录。
    pub fn add(&mut self, entry: CommunityEntry) {
        self.skills.push(entry);
    }

    /// 按名称解析最高版本。
    pub fn resolve(&self, name: &str) -> Option<&CommunityEntry> {
        self.skills
            .iter()
            .filter(|e| e.name == name)
            .max_by(|a, b| crate::pack::version_cmp(&a.version, &b.version))
    }

    /// 关键词检索（名称 / 领域 / 标签 / 描述，大小写不敏感）。
    pub fn search(&self, query: &str) -> Vec<&CommunityEntry> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.skills.iter().collect();
        }
        self.skills
            .iter()
            .filter(|e| {
                e.name.to_ascii_lowercase().contains(&q)
                    || e.domain.to_ascii_lowercase().contains(&q)
                    || e.description.to_ascii_lowercase().contains(&q)
                    || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    /// 校验下载/安装的包与索引记录一致。
    pub fn verify_pack(&self, pack: &SkillPack) -> Result<&CommunityEntry, SkillRegError> {
        let entry = self
            .resolve(&pack.manifest.name)
            .ok_or_else(|| SkillRegError::Index(format!("索引中无技能: {}", pack.manifest.name)))?;
        let actual = pack_checksum(pack);
        if actual != entry.checksum {
            return Err(SkillRegError::Invalid(format!(
                "技能包校验和不符：索引 {} 实际 {}",
                entry.checksum, actual
            )));
        }
        Ok(entry)
    }
}

impl Default for CommunityIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::SkillPackManifest;
    use std::collections::BTreeMap;

    fn pack(name: &str, version: &str) -> SkillPack {
        let m = SkillPackManifest {
            name: name.into(),
            version: version.into(),
            domain: "visual".into(),
            output_schema: "art-direction".into(),
            author: "c".into(),
            license: "MIT".into(),
            description: "art helper".into(),
            tags: vec!["art".into()],
            min_engine: "0.1.0".into(),
        };
        SkillPack::from_parts(m, "---\nname: art\ndomain: visual\noutput_schema: art-direction\n---\nbody", None, BTreeMap::new(), "MIT")
    }

    #[test]
    fn index_roundtrip_and_search() {
        let mut idx = CommunityIndex::new();
        idx.add(CommunityIndex::entry_from_pack(&pack("art", "1.0.0")));
        let json = idx.to_json().unwrap();
        let back = CommunityIndex::from_json(&json).unwrap();
        assert_eq!(back.skills.len(), 1);
        assert_eq!(idx.search("art").len(), 1);
        assert_eq!(idx.search("nope").len(), 0);
    }

    #[test]
    fn verify_rejects_tampered_pack() {
        let mut idx = CommunityIndex::new();
        let p = pack("art", "1.0.0");
        idx.add(CommunityIndex::entry_from_pack(&p));
        assert!(idx.verify_pack(&p).is_ok());
        let mut tampered = p.clone();
        tampered.skill_md.push_str("changed");
        assert!(idx.verify_pack(&tampered).is_err());
    }
}
