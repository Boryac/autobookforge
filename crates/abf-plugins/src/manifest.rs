//! 插件清单 `plugin.toml`：id / 版本 / 类型 / 入口 / 权限 / 许可。
//!
//! 清单是插件与宿主之间的**声明式契约**：它是权限申请与许可归属的唯一真源，
//! 插件包内必须原样携带，安装与分发阶段都以此为准。

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::license::LicenseInfo;
use crate::permissions::Permissions;
use crate::PluginError;

/// 当前插件清单 schema 版本。
pub const PLUGIN_SCHEMA_VERSION: u32 = 1;
/// 当前插件 API 版本。
pub const PLUGIN_API_VERSION: &str = "1.0";

/// 插件载体类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginKind {
    /// WebAssembly 模块（`.wasm`）。
    Wasm,
    /// Rhai 脚本（`.rhai`）。
    Rhai,
}

impl PluginKind {
    /// 展示名。
    pub fn as_str(&self) -> &'static str {
        match self {
            PluginKind::Wasm => "wasm",
            PluginKind::Rhai => "rhai",
        }
    }

    /// 入口文件所要求的扩展名。
    pub fn entry_extension(&self) -> &'static str {
        match self {
            PluginKind::Wasm => "wasm",
            PluginKind::Rhai => "rhai",
        }
    }
}

/// 插件清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    /// 清单 schema 版本（须为 [`PLUGIN_SCHEMA_VERSION`]）。
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    /// 插件 API 版本（须与宿主兼容）。
    #[serde(default = "default_api")]
    pub api_version: String,
    /// 全局唯一 id（反向域名，如 `com.autobookforge.artpack`）。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 语义化版本字符串（`major.minor.patch[-pre]`）。
    pub version: String,
    /// 载体类型。
    pub kind: PluginKind,
    /// 包内入口相对路径（`plugin.wasm` / `plugin.rhai`）。
    pub entry: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    /// 许可声明（SPDX + 全文）。
    pub license: LicenseInfo,
    /// 申请的权限（默认零权限）。
    #[serde(default)]
    pub permissions: Permissions,
}

fn default_schema() -> u32 {
    PLUGIN_SCHEMA_VERSION
}
fn default_api() -> String {
    PLUGIN_API_VERSION.to_string()
}

impl PluginManifest {
    /// 从 `plugin.toml` 文本解析。
    pub fn from_toml(text: &str) -> Result<Self, PluginError> {
        toml::from_str(text).map_err(|e| PluginError::Toml(e.to_string()))
    }

    /// 序列化为 `plugin.toml` 文本。
    pub fn to_toml(&self) -> Result<String, PluginError> {
        toml::to_string(self).map_err(|e| PluginError::Toml(e.to_string()))
    }

    /// 语义校验；返回全部错误。
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.schema_version != PLUGIN_SCHEMA_VERSION {
            errors.push(format!(
                "schema_version 必须为 {PLUGIN_SCHEMA_VERSION}，实际 {}",
                self.schema_version
            ));
        }
        if self.api_version != PLUGIN_API_VERSION {
            errors.push(format!(
                "api_version 必须为 {PLUGIN_API_VERSION}（宿主不兼容 {}）",
                self.api_version
            ));
        }
        if !is_valid_id(&self.id) {
            errors.push(format!("id 非反向域名格式: {}", self.id));
        }
        if self.name.trim().is_empty() {
            errors.push("name 不可为空".to_string());
        }
        if parse_version(&self.version).is_none() {
            errors.push(format!("version 非语义化版本: {}", self.version));
        }
        if self.entry.trim().is_empty() {
            errors.push("entry 不可为空".to_string());
        } else if !self
            .entry
            .to_ascii_lowercase()
            .ends_with(&format!(".{}", self.kind.entry_extension()))
        {
            errors.push(format!(
                "entry 扩展名与 kind={} 不符（应为 .{}）",
                self.kind.as_str(),
                self.kind.entry_extension()
            ));
        }
        if !self.license.is_valid() {
            errors.push("license 缺少 spdx 标识".to_string());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

fn is_valid_id(id: &str) -> bool {
    if !id.contains('.') {
        return false;
    }
    id.split('.').all(|seg| {
        !seg.is_empty()
            && seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

/// 解析语义化版本为核心三元组（忽略 `-pre` / `+build` 后缀）；非法返回 `None`。
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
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

/// 按语义化版本比较（非法版本排在最前）。
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_toml() -> String {
        r#"
schema_version = 1
api_version = "1.0"
id = "com.autobookforge.artpack"
name = "Art Pack"
version = "1.2.0"
kind = "wasm"
entry = "plugin.wasm"
description = "示例美术插件"
author = "AutoBookForge"

[license]
spdx = "MIT"
name = "MIT License"
url = "https://opensource.org/licenses/MIT"

[permissions]
max_memory_mb = 32
"#
        .to_string()
    }

    #[test]
    fn parses_and_validates_manifest() {
        let m = PluginManifest::from_toml(&sample_toml()).expect("应解析成功");
        assert_eq!(m.id, "com.autobookforge.artpack");
        assert_eq!(m.kind, PluginKind::Wasm);
        assert_eq!(m.permissions.max_memory_mb, 32);
        m.validate().expect("应校验通过");
    }

    #[test]
    fn rejects_bad_entry_extension_and_id() {
        let mut m = PluginManifest::from_toml(&sample_toml()).unwrap();
        m.entry = "plugin.rhai".into();
        m.id = "bad".into();
        let errs = m.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("扩展名")));
        assert!(errs.iter().any(|e| e.contains("反向域名")));
    }

    #[test]
    fn compares_versions_semantically() {
        assert_eq!(version_cmp("1.2.0", "1.10.0"), Ordering::Less);
        assert_eq!(version_cmp("2.0.0-beta", "2.0.0"), Ordering::Equal);
        assert_eq!(parse_version("1.2"), None);
    }
}
