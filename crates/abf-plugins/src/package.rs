//! 插件包：ZIP 容器（`plugin.toml` + 入口 + `LICENSE`）的构建、读取与完整性校验。
//!
//! 包格式固定且自描述：
//! - `plugin.toml`：清单（权限 / 许可唯一真源）；
//! - `<entry>`：`.wasm` 或 `.rhai` 入口；
//! - `LICENSE`：许可全文（**强制自动嵌入**，缺失即视为非法包）。
//!
//! 完整性用 blake3：包级校验和用于市场索引 / 下载校验，入口摘要用于发布审计。

use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::manifest::{PluginKind, PluginManifest};
use crate::permissions::{SandboxPolicy, SandboxReport};
use crate::PluginError;

/// `plugin.toml` 在包内的固定路径。
pub const MANIFEST_PATH: &str = "plugin.toml";
/// `LICENSE` 在包内的固定路径。
pub const LICENSE_PATH: &str = "LICENSE";

/// 计算整包 blake3 校验和（十六进制）。
pub fn plugin_checksum(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// 一个已解析的插件包。
#[derive(Debug, Clone)]
pub struct PluginPackage {
    /// 清单。
    pub manifest: PluginManifest,
    /// 入口字节。
    pub entry_bytes: Vec<u8>,
    /// 许可全文。
    pub license_text: String,
}

/// 包审计报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageReport {
    pub id: String,
    pub version: String,
    pub kind: PluginKind,
    /// 整包 blake3。
    pub package_checksum: String,
    /// 入口 blake3。
    pub entry_digest: String,
    /// 入口字节数。
    pub entry_bytes: usize,
    /// 许可 SPDX。
    pub license_spdx: String,
    /// 沙箱裁定。
    pub sandbox: SandboxReport,
    /// 结构性问题集合。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
    /// 是否通过全部结构 / 沙箱闸门。
    pub ok: bool,
}

impl PluginPackage {
    /// 构造一个新包。
    pub fn new(manifest: PluginManifest, entry_bytes: Vec<u8>, license_text: impl Into<String>) -> Self {
        Self {
            manifest,
            entry_bytes,
            license_text: license_text.into(),
        }
    }

    /// 构建为 ZIP 字节。
    pub fn build(&self) -> Result<Vec<u8>, PluginError> {
        self.build_with_policy(&SandboxPolicy::marketplace())
    }

    /// 按给定沙箱策略构建（先做清单与沙箱校验）。
    pub fn build_with_policy(&self, policy: &SandboxPolicy) -> Result<Vec<u8>, PluginError> {
        self.manifest
            .validate()
            .map_err(|errs| PluginError::Invalid(errs.join("; ")))?;
        policy
            .check(&self.manifest.permissions)
            .map_err(|d| PluginError::Sandbox(d.join("; ")))?;
        if self.license_text.trim().is_empty() {
            return Err(PluginError::License("缺少许可全文，拒绝打包".into()));
        }
        if self.entry_bytes.is_empty() {
            return Err(PluginError::Package("入口字节为空".into()));
        }

        let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let toml_text = self.manifest.to_toml()?;
        zw.start_file(MANIFEST_PATH, deflate)?;
        zw.write_all(toml_text.as_bytes())?;

        let mut opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        if self.manifest.kind == PluginKind::Wasm {
            // WASM 已压缩，Stored 更合理。
            opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        }
        zw.start_file(&self.manifest.entry, opts)?;
        zw.write_all(&self.entry_bytes)?;

        zw.start_file(LICENSE_PATH, deflate)?;
        zw.write_all(self.license_text.as_bytes())?;

        let cursor = zw.finish()?;
        Ok(cursor.into_inner())
    }

    /// 从 ZIP 字节解析。
    pub fn read(bytes: &[u8]) -> Result<Self, PluginError> {
        let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec()))
            .map_err(|e| PluginError::Package(e.to_string()))?;

        let mut toml_text = String::new();
        read_entry(&mut archive, MANIFEST_PATH, &mut toml_text)?;
        let manifest =
            PluginManifest::from_toml(&toml_text).map_err(|e| PluginError::Package(e.to_string()))?;

        let mut entry_bytes = Vec::new();
        {
            let mut f = archive
                .by_name(&manifest.entry)
                .map_err(|e| PluginError::Package(format!("缺少入口 {}: {e}", manifest.entry)))?;
            f.read_to_end(&mut entry_bytes)?;
        }

        let mut license_text = String::new();
        if let Ok(mut f) = archive.by_name(LICENSE_PATH) {
            f.read_to_string(&mut license_text)?;
        }

        Ok(Self {
            manifest,
            entry_bytes,
            license_text,
        })
    }

    /// 从文件读取。
    pub fn from_path(path: impl AsRef<std::path::Path>) -> Result<Self, PluginError> {
        let bytes = std::fs::read(path)?;
        Self::read(&bytes)
    }

    /// 写入文件。
    pub fn write(&self, path: impl AsRef<std::path::Path>) -> Result<Vec<u8>, PluginError> {
        let bytes = self.build()?;
        std::fs::write(path, &bytes)?;
        Ok(bytes)
    }

    /// 审计：结构校验 + 许可存在性 + 沙箱裁定。
    pub fn verify(&self, policy: &SandboxPolicy) -> PackageReport {
        let mut issues = Vec::new();
        if let Err(errs) = self.manifest.validate() {
            issues.extend(errs);
        }
        if self.license_text.trim().is_empty() {
            issues.push("缺少许可全文（LICENSE）".into());
        }
        if self.entry_bytes.is_empty() {
            issues.push("入口字节为空".into());
        }
        let sandbox = crate::permissions::audit(policy, &self.manifest.permissions);
        let ok = issues.is_empty() && sandbox.ok;
        PackageReport {
            id: self.manifest.id.clone(),
            version: self.manifest.version.clone(),
            kind: self.manifest.kind,
            package_checksum: plugin_checksum(&self.build().unwrap_or_default()),
            entry_digest: blake3::hash(&self.entry_bytes).to_hex().to_string(),
            entry_bytes: self.entry_bytes.len(),
            license_spdx: self.manifest.license.spdx.clone(),
            sandbox,
            issues,
            ok,
        }
    }
}

fn read_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    out: &mut String,
) -> Result<(), PluginError> {
    let mut f = archive
        .by_name(name)
        .map_err(|e| PluginError::Package(format!("缺少 {name}: {e}")))?;
    f.read_to_string(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::LicenseInfo;
    use crate::permissions::Permissions;

    fn manifest() -> PluginManifest {
        PluginManifest {
            schema_version: 1,
            api_version: "1.0".into(),
            id: "com.autobookforge.demo".into(),
            name: "Demo".into(),
            version: "1.0.0".into(),
            kind: PluginKind::Rhai,
            entry: "plugin.rhai".into(),
            description: String::new(),
            author: String::new(),
            license: LicenseInfo::new("MIT", "MIT", "https://opensource.org/licenses/MIT"),
            permissions: Permissions::default(),
        }
    }

    #[test]
    fn build_read_roundtrip() {
        let pkg = PluginPackage::new(manifest(), b"fn main() { 1 }".to_vec(), "MIT text");
        let bytes = pkg.build().expect("打包成功");
        assert!(!bytes.is_empty());
        let back = PluginPackage::read(&bytes).expect("解析成功");
        assert_eq!(back.manifest.id, "com.autobookforge.demo");
        assert_eq!(back.entry_bytes, b"fn main() { 1 }");
        assert_eq!(back.license_text, "MIT text");
        let report = back.verify(&SandboxPolicy::marketplace());
        assert!(report.ok, "issues={:?}", report.issues);
        assert_eq!(report.entry_bytes, 15);
    }

    #[test]
    fn rejects_missing_license() {
        let pkg = PluginPackage::new(manifest(), b"x".to_vec(), "  ");
        assert!(pkg.build().is_err());
    }

    #[test]
    fn checksum_is_deterministic() {
        let pkg = PluginPackage::new(manifest(), b"same".to_vec(), "L");
        let a = pkg.build().unwrap();
        let b = pkg.build().unwrap();
        assert_eq!(plugin_checksum(&a), plugin_checksum(&b));
    }
}
