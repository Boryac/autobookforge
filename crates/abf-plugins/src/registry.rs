//! 市场索引（`index.json`）+ 版本解析 + 安装。
//!
//! 索引只登记**元数据 + 整包 blake3 校验和 + 下载地址**，不内嵌字节码；安装时用三重闸门
//! 校验：校验和一致 → 包结构合法 → 许可与沙箱合规。任一不满足即拒绝安装。

use serde::{Deserialize, Serialize};

use crate::license::{LicenseInfo, PluginLicensePolicy};
use crate::manifest::{version_cmp, PluginKind, PluginManifest};
use crate::package::{plugin_checksum, PluginPackage};
use crate::permissions::{Permissions, SandboxPolicy};
use crate::PluginError;

/// 当前索引 schema 版本。
pub const INDEX_SCHEMA_VERSION: u32 = 1;

/// 索引中的一条插件记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: PluginKind,
    pub license_spdx: String,
    #[serde(default)]
    pub permissions: Permissions,
    /// 整包 blake3 校验和。
    pub checksum: String,
    /// 下载地址（相对或绝对）。
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub description: String,
}

/// 市场索引。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginIndex {
    #[serde(default = "default_index_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub plugins: Vec<IndexEntry>,
}

fn default_index_schema() -> u32 {
    INDEX_SCHEMA_VERSION
}

impl PluginIndex {
    /// 新建空索引。
    pub fn new() -> Self {
        Self {
            schema_version: INDEX_SCHEMA_VERSION,
            plugins: Vec::new(),
        }
    }

    /// 从 JSON 解析。
    pub fn from_json(text: &str) -> Result<Self, PluginError> {
        serde_json::from_str(text).map_err(|e| PluginError::Index(e.to_string()))
    }

    /// 序列化为 JSON。
    pub fn to_json(&self) -> Result<String, PluginError> {
        serde_json::to_string_pretty(self).map_err(|e| PluginError::Index(e.to_string()))
    }

    /// 登记一条记录。
    pub fn add(&mut self, entry: IndexEntry) {
        self.plugins.push(entry);
    }

    /// 由插件包构造索引记录。
    pub fn entry_from_package(pkg: &PluginPackage, url: impl Into<String>) -> IndexEntry {
        let bytes = pkg.build().unwrap_or_default();
        IndexEntry {
            id: pkg.manifest.id.clone(),
            name: pkg.manifest.name.clone(),
            version: pkg.manifest.version.clone(),
            kind: pkg.manifest.kind,
            license_spdx: pkg.manifest.license.spdx.clone(),
            permissions: pkg.manifest.permissions.clone(),
            checksum: plugin_checksum(&bytes),
            url: url.into(),
            description: pkg.manifest.description.clone(),
        }
    }

    /// 按版本需求解析出最高匹配记录。
    pub fn resolve(&self, id: &str, req: &VersionReq) -> Option<&IndexEntry> {
        self.plugins
            .iter()
            .filter(|e| e.id == id && req.matches(&e.version))
            .max_by(|a, b| version_cmp(&a.version, &b.version))
    }

    /// 列出某插件的全部版本。
    pub fn versions(&self, id: &str) -> Vec<&IndexEntry> {
        self.plugins.iter().filter(|e| e.id == id).collect()
    }
}

impl Default for PluginIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// 版本需求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionReq {
    /// 任意版本（取最高）。
    Any,
    /// 精确匹配。
    Exact(String),
    /// `>=` 语义。
    Gte(String),
}

impl VersionReq {
    /// 解析需求表达式：`*` / `""` → Any；`>=x.y.z` → Gte；其余视为精确。
    pub fn parse(s: &str) -> Self {
        let t = s.trim();
        if t.is_empty() || t == "*" {
            VersionReq::Any
        } else if let Some(rest) = t.strip_prefix(">=") {
            VersionReq::Gte(rest.trim().to_string())
        } else {
            VersionReq::Exact(t.to_string())
        }
    }

    /// 判断版本是否满足需求。
    pub fn matches(&self, version: &str) -> bool {
        match self {
            VersionReq::Any => true,
            VersionReq::Exact(v) => version == v,
            VersionReq::Gte(v) => version_cmp(version, v) != std::cmp::Ordering::Less,
        }
    }
}

/// 已安装插件记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub package_checksum: String,
    pub license_spdx: String,
}

/// 安装一个插件：校验和 → 结构 → 许可 → 沙箱，全绿才落库。
pub fn install(
    index: &PluginIndex,
    id: &str,
    req: &VersionReq,
    package_bytes: &[u8],
    sandbox: &SandboxPolicy,
    license_policy: &PluginLicensePolicy,
) -> Result<InstalledPlugin, PluginError> {
    let entry = index
        .resolve(id, req)
        .ok_or_else(|| PluginError::Index(format!("索引中无匹配版本: {id} {req:?}")))?;

    let checksum = plugin_checksum(package_bytes);
    if checksum != entry.checksum {
        return Err(PluginError::Integrity(format!(
            "校验和不符：期望 {} 实际 {}",
            entry.checksum, checksum
        )));
    }

    let pkg = PluginPackage::read(package_bytes)?;
    if pkg.manifest.id != entry.id || pkg.manifest.version != entry.version {
        return Err(PluginError::Integrity("包内清单与索引记录不一致".into()));
    }

    let report = pkg.verify(sandbox);
    if !report.ok {
        if !report.sandbox.ok {
            return Err(PluginError::Sandbox(report.sandbox.denied.join("; ")));
        }
        return Err(PluginError::Package(report.issues.join("; ")));
    }

    license_policy
        .check(&pkg.manifest.license)
        .map_err(PluginError::License)?;

    Ok(InstalledPlugin {
        package_checksum: checksum,
        license_spdx: pkg.manifest.license.spdx.clone(),
        manifest: pkg.manifest,
    })
}

/// 市场种子：返回索引与对应可安装包（确定性样例，供 CLI / 测试）。
pub fn seed_market() -> (PluginIndex, Vec<PluginPackage>) {
    use crate::manifest::{PluginKind, PluginManifest};

    let mut index = PluginIndex::new();
    let mut packages = Vec::new();

    let mut art = PluginManifest {
        schema_version: 1,
        api_version: "1.0".into(),
        id: "com.autobookforge.artpack".into(),
        name: "Art Pack".into(),
        version: "1.2.0".into(),
        kind: PluginKind::Wasm,
        entry: "plugin.wasm".into(),
        description: "确定性美术外壳扩展".into(),
        author: "AutoBookForge".into(),
        license: LicenseInfo::new("MIT", "MIT License", "https://opensource.org/licenses/MIT"),
        permissions: Permissions {
            max_memory_mb: 32,
            max_cpu_ms: 800,
            ..Default::default()
        },
    };
    art.license.text = "MIT License\n\nPermission is hereby granted...".into();
    let art_pkg = PluginPackage::new(art, b"\0asm\x01\0\0\0".to_vec(), "MIT License text");
    index.add(PluginIndex::entry_from_package(&art_pkg, "market/com.autobookforge.artpack-1.2.0.abfp"));
    packages.push(art_pkg);

    let mut clean = PluginManifest {
        schema_version: 1,
        api_version: "1.0".into(),
        id: "com.autobookforge.cleanup".into(),
        name: "Cleanup Rules".into(),
        version: "0.3.1".into(),
        kind: PluginKind::Rhai,
        entry: "plugin.rhai".into(),
        description: "规则清洗扩展示例".into(),
        author: "Community".into(),
        license: LicenseInfo::new("MIT", "MIT License", "https://opensource.org/licenses/MIT"),
        permissions: Permissions {
            filesystem_read: vec!["assets".into()],
            max_memory_mb: 16,
            max_cpu_ms: 300,
            ..Default::default()
        },
    };
    clean.license.text = "MIT License text".into();
    let clean_pkg = PluginPackage::new(clean, b"fn clean(s) { s }".to_vec(), "MIT License text");
    index.add(PluginIndex::entry_from_package(&clean_pkg, "market/com.autobookforge.cleanup-0.3.1.abfp"));
    packages.push(clean_pkg);

    (index, packages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_req_matches() {
        assert!(VersionReq::parse("*").matches("9.9.9"));
        assert!(VersionReq::parse(">=1.2.0").matches("1.3.0"));
        assert!(!VersionReq::parse(">=1.2.0").matches("1.1.9"));
        assert!(VersionReq::parse("1.0.0").matches("1.0.0"));
    }

    #[test]
    fn resolve_picks_highest() {
        let (index, _) = seed_market();
        let e = index
            .resolve("com.autobookforge.artpack", &VersionReq::Any)
            .unwrap();
        assert_eq!(e.version, "1.2.0");
        assert_eq!(index.versions("com.autobookforge.artpack").len(), 1);
    }

    #[test]
    fn install_passes_all_gates() {
        let (index, packages) = seed_market();
        let bytes = packages[0].build().unwrap();
        let installed = install(
            &index,
            "com.autobookforge.artpack",
            &VersionReq::Any,
            &bytes,
            &SandboxPolicy::marketplace(),
            &PluginLicensePolicy::commercial(),
        )
        .expect("安装成功");
        assert_eq!(installed.license_spdx, "MIT");
    }

    #[test]
    fn install_rejects_tampered_checksum() {
        let (index, packages) = seed_market();
        let mut bytes = packages[0].build().unwrap();
        bytes.push(0xFF);
        let err = install(
            &index,
            "com.autobookforge.artpack",
            &VersionReq::Any,
            &bytes,
            &SandboxPolicy::marketplace(),
            &PluginLicensePolicy::commercial(),
        )
        .unwrap_err();
        assert!(matches!(err, PluginError::Integrity(_)));
    }

    #[test]
    fn install_rejects_sandbox_violation() {
        let (mut index, _) = seed_market();
        let mut bad = index.plugins[0].clone();
        bad.id = "com.autobookforge.net".into();
        bad.version = "1.0.0".into();
        let mut m = crate::manifest::PluginManifest {
            schema_version: 1,
            api_version: "1.0".into(),
            id: "com.autobookforge.net".into(),
            name: "Net".into(),
            version: "1.0.0".into(),
            kind: PluginKind::Rhai,
            entry: "plugin.rhai".into(),
            description: String::new(),
            author: String::new(),
            license: LicenseInfo::new("MIT", "", ""),
            permissions: Permissions {
                network: vec!["evil.example".into()],
                ..Default::default()
            },
        };
        m.license.text = "MIT".into();
        let pkg = PluginPackage::new(m, b"x".to_vec(), "MIT");
        bad.checksum = plugin_checksum(&pkg.build_with_policy(&SandboxPolicy::permissive()).unwrap());
        index.add(bad);
        let bytes = pkg.build_with_policy(&SandboxPolicy::permissive()).unwrap();
        let err = install(
            &index,
            "com.autobookforge.net",
            &VersionReq::Any,
            &bytes,
            &SandboxPolicy::marketplace(),
            &PluginLicensePolicy::commercial(),
        )
        .unwrap_err();
        assert!(matches!(err, PluginError::Sandbox(_)));
    }
}
