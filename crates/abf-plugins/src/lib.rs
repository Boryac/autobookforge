//! # abf-plugins —— M4 插件市场
//!
//! WASM / Rhai 插件的**声明式**分发与治理层：包格式、沙箱权限声明、市场索引与
//! License 自动嵌入。执行期沙箱（真正加载 wasm / rhai 字节码）留待后续 milestone，
//! 本 crate 只负责「可校验、可分发、可审计」的确定性部分，与 M1–M3 铁律一致：
//! 插件必须先通过权限闸门与许可闸门，底层确定性管线永远在线。
//!
//! - [`manifest`]：`plugin.toml` 清单（id / version / kind / entry / 权限 / 许可）。
//! - [`permissions`]：最小权限模型 + 宿主沙箱策略（默认拒绝网络 / 子进程 / 环境变量）。
//! - [`license`]：SPDX 许可分类与红线执行，第三方 NOTICE 自动汇总。
//! - [`package`]：ZIP 插件包（`plugin.toml` + entry + `LICENSE`）构建、读取与完整性校验。
//! - [`registry`]：市场索引（`index.json`）+ 版本解析 + 安装（校验和 / 许可 / 沙箱三重闸门）。

mod editorial_gate;
pub mod license;
pub mod manifest;
pub mod package;
pub mod permissions;
pub mod registry;

pub use editorial_gate::{
    EditorialAudit, EditorialDecision, EditorialGate, EditorialReceiptError, EditorialScopeError,
    ReviewedRange, EDITORIAL_RECEIPT_SCHEMA, EDITORIAL_SCOPE_SCHEMA,
};
pub use license::{LicenseInfo, PluginLicensePolicy, ThirdPartyNotices};
pub use manifest::{parse_version, PluginKind, PluginManifest, PLUGIN_SCHEMA_VERSION};
pub use package::{plugin_checksum, PackageReport, PluginPackage};
pub use permissions::{Operation, Permissions, Sandbox, SandboxPolicy, SandboxReport};
pub use registry::{install, seed_market, IndexEntry, InstalledPlugin, PluginIndex, VersionReq};

/// 插件市场统一错误。
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// 清单 TOML 解析失败。
    #[error("清单解析失败: {0}")]
    Toml(String),
    /// 清单语义校验失败。
    #[error("清单校验失败: {0}")]
    Invalid(String),
    /// 插件包格式错误。
    #[error("插件包错误: {0}")]
    Package(String),
    /// 完整性（blake3）校验失败。
    #[error("完整性校验失败: {0}")]
    Integrity(String),
    /// 许可红线违规。
    #[error("许可违规: {0}")]
    License(String),
    /// 权限超出沙箱上限。
    #[error("权限超出沙箱: {0}")]
    Sandbox(String),
    /// 索引错误。
    #[error("索引错误: {0}")]
    Index(String),
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
}

impl From<zip::result::ZipError> for PluginError {
    fn from(e: zip::result::ZipError) -> Self {
        PluginError::Package(e.to_string())
    }
}
