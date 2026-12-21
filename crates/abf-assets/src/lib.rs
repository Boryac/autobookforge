//! # abf-assets —— 资产登记 + 三级视觉成本路由（M2）
//!
//! 两层能力：
//! - [`AssetRegistry`]：按稳定 id 登记字体 / 样式 / 矢量 / 图片资源，提供路径解析
//!   （[`AssetRegistry::resolve`]）与完整性校验（[`AssetRegistry::validate`]）。
//! - 视觉成本路由：[`routing`] 三级成本档（L0 零生图费 / L1 混合省钱 / L2 全量典藏），
//!   [`sources`] 三类资产源（程序化矢量引擎 / 分体裁开源矢量与字体含 CC BY-NC 红线 /
//!   公版博物馆 CC0），[`museum`] 免 Key 公版博物馆接口 + 精选索引 + 本地缓存。
//!
//! 所有路径都以 [`AssetRegistry::root`] 为基准，便于工程随 Bookfile 整体迁移。

pub mod font_registry;
pub mod library;
pub mod museum;
pub mod packages;
pub mod routing;
pub mod sha256;
pub mod sources;
pub mod sync;

pub use font_registry::{
    font_media_type, inspect_font_registry, resolve_font_file, sync_font_family,
    validate_font_magic, FontCatalog, FontCatalogEntry, FontFamilyStatus, FontPlanMode,
    FontRegistryError, FontStageState, ResolvedFontFile, StagedFontManifest,
};
pub use library::{
    BlockedLibraryAsset, LibraryAsset, LibraryAuditReport, LibraryError, LibraryLicense,
    PersonalAssetLibrary,
};
pub use museum::{CuratedIndex, MuseumCache, MuseumItem, MuseumProvider, StaticMuseumProvider};
pub use routing::{CostRoute, CostTier, GenerationMode, RouteRequest, SlotPlan, VisualSlot};
pub use sources::{
    official_asset_sources, AssetDeliveryMode, AssetSourceGroup, GenreCatalog, License,
    LicenseError, LicensePolicy, OfficialAssetSource, OpenSourceAsset, ProceduralEngine,
    ProceduralEngines, OFFICIAL_ASSET_SOURCES,
};
pub use sync::{
    looks_like_image, url_encode, CurlHttpFetcher, HttpFetcher, LiveMuseumBackend,
    LiveMuseumProvider, MockHttpFetcher,
};

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 资产类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    /// 字体（ttf / otf / ttc）。
    Font,
    /// 样式表（css）。
    Style,
    /// 矢量资产（svg）。
    Vector,
    /// 位图（png / jpg / jpeg / webp）。
    Image,
}

impl AssetKind {
    /// 该类型允许的扩展名（小写，不含点）。
    pub fn allowed_extensions(&self) -> &'static [&'static str] {
        match self {
            AssetKind::Font => &["ttf", "otf", "ttc"],
            AssetKind::Style => &["css"],
            AssetKind::Vector => &["svg"],
            AssetKind::Image => &["png", "jpg", "jpeg", "webp"],
        }
    }
}

/// 一条资产登记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    /// 稳定 id（唯一）。
    pub id: String,
    /// 资产类型。
    pub kind: AssetKind,
    /// 相对 [`AssetRegistry::root`] 的路径。
    pub path: String,
    /// 展示标签（可选）。
    #[serde(default)]
    pub label: Option<String>,
}

/// 资产错误。
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AssetError {
    /// id 重复。
    #[error("资产 id 重复: {0}")]
    DuplicateId(String),
    /// 引用的文件不存在。
    #[error("资产文件不存在: {id} -> {path}")]
    MissingFile { id: String, path: String },
    /// 扩展名与资产类型不符。
    #[error("资产扩展名非法: {id} 期望 {expected:?}，实际 {actual}")]
    BadExtension {
        id: String,
        expected: &'static [&'static str],
        actual: String,
    },
    /// 空 id / 空路径。
    #[error("资产登记非法: {0}")]
    Invalid(String),
}

/// 资产登记表。
#[derive(Debug, Clone, Default)]
pub struct AssetRegistry {
    root: PathBuf,
    entries: Vec<AssetEntry>,
}

impl AssetRegistry {
    /// 以 root 为基准创建空登记表。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            entries: Vec::new(),
        }
    }

    /// 资源根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 全部登记。
    pub fn entries(&self) -> &[AssetEntry] {
        &self.entries
    }

    /// 登记一条资产（不做磁盘校验）。
    pub fn add(&mut self, entry: AssetEntry) {
        self.entries.push(entry);
    }

    /// 按 id 查找登记。
    pub fn get(&self, id: &str) -> Option<&AssetEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// 按 id 解析为绝对路径。
    pub fn resolve(&self, id: &str) -> Option<PathBuf> {
        self.get(id).map(|e| self.root.join(&e.path))
    }

    /// 按类型筛选。
    pub fn by_kind(&self, kind: AssetKind) -> impl Iterator<Item = &AssetEntry> {
        self.entries.iter().filter(move |e| e.kind == kind)
    }

    /// 完整性校验：非空 id/path、id 唯一、文件存在、扩展名合法。
    pub fn validate(&self) -> Result<(), Vec<AssetError>> {
        let mut errors = Vec::new();
        let mut seen = HashSet::new();

        for entry in &self.entries {
            if entry.id.trim().is_empty() {
                errors.push(AssetError::Invalid("id 为空".into()));
                continue;
            }
            if entry.path.trim().is_empty() {
                errors.push(AssetError::Invalid(format!("{} 的 path 为空", entry.id)));
                continue;
            }
            if !seen.insert(entry.id.clone()) {
                errors.push(AssetError::DuplicateId(entry.id.clone()));
            }

            let path = self.root.join(&entry.path);
            if !path.is_file() {
                errors.push(AssetError::MissingFile {
                    id: entry.id.clone(),
                    path: path.display().to_string(),
                });
            }

            let actual = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let allowed = entry.kind.allowed_extensions();
            if !allowed.contains(&actual.as_str()) {
                errors.push(AssetError::BadExtension {
                    id: entry.id.clone(),
                    expected: allowed,
                    actual,
                });
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// 资源解析接口（供 layout / export 消费）。
pub trait AssetResolver {
    /// 解析资源 id 为路径字符串。
    fn resolve(&self, key: &str) -> Option<String>;
}

impl AssetResolver for AssetRegistry {
    fn resolve(&self, key: &str) -> Option<String> {
        self.resolve(key).map(|p| p.display().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmpdir(tag: &str) -> PathBuf {
        let mut d = std::env::temp_dir();
        d.push(format!(
            "abf_assets_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resolve_and_kind_filter() {
        let mut reg = AssetRegistry::new("assets");
        reg.add(AssetEntry {
            id: "serif".into(),
            kind: AssetKind::Font,
            path: "fonts/a.ttf".into(),
            label: None,
        });
        reg.add(AssetEntry {
            id: "logo".into(),
            kind: AssetKind::Image,
            path: "img/logo.png".into(),
            label: None,
        });
        assert_eq!(reg.resolve("serif"), Some(PathBuf::from("assets/fonts/a.ttf")));
        assert_eq!(reg.by_kind(AssetKind::Font).count(), 1);
        assert_eq!(reg.by_kind(AssetKind::Image).count(), 1);
        assert_eq!(reg.resolve("missing"), None);
    }

    #[test]
    fn validate_detects_missing_and_duplicate() {
        let root = tmpdir("val");
        fs::write(root.join("ok.ttf"), b"x").unwrap();

        let mut reg = AssetRegistry::new(&root);
        reg.add(AssetEntry {
            id: "ok".into(),
            kind: AssetKind::Font,
            path: "ok.ttf".into(),
            label: None,
        });
        reg.add(AssetEntry {
            id: "ok".into(), // 重复
            kind: AssetKind::Font,
            path: "ok.ttf".into(),
            label: None,
        });
        reg.add(AssetEntry {
            id: "gone".into(),
            kind: AssetKind::Font,
            path: "nope.ttf".into(),
            label: None,
        });
        let errs = reg.validate().expect_err("应报错");
        assert!(errs.iter().any(|e| matches!(e, AssetError::DuplicateId(_))));
        assert!(errs.iter().any(|e| matches!(e, AssetError::MissingFile { .. })));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_bad_extension() {
        let root = tmpdir("ext");
        fs::write(root.join("a.css"), b"x").unwrap();
        let mut reg = AssetRegistry::new(&root);
        reg.add(AssetEntry {
            id: "a".into(),
            kind: AssetKind::Font, // 但文件是 css
            path: "a.css".into(),
            label: None,
        });
        let errs = reg.validate().expect_err("应报错");
        assert!(errs.iter().any(|e| matches!(e, AssetError::BadExtension { .. })));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_ok() {
        let root = tmpdir("ok");
        fs::write(root.join("a.ttf"), b"x").unwrap();
        let mut reg = AssetRegistry::new(&root);
        reg.add(AssetEntry {
            id: "a".into(),
            kind: AssetKind::Font,
            path: "a.ttf".into(),
            label: Some("主字体".into()),
        });
        assert!(reg.validate().is_ok());
        let _ = fs::remove_dir_all(&root);
    }
}
