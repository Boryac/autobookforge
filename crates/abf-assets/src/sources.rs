//! 三类资产源：程序化矢量引擎、分体裁开源矢量 / 装饰字体（含 CC BY-NC 红线隔离）、
//! 公版博物馆 CC0（见 [`crate::museum`]）。
//!
//! 本模块聚焦「来源登记 + 许可（License）红线」。许可为 **CC BY-NC** 的资产默认被隔离，
//! 只有在显式 [`LicensePolicy::allow_noncommercial`] 时才可用于内部 / 非商用场景，
//! 商用产出永不静默混入 NC 资产。

use thiserror::Error;

use crate::AssetKind;

/// 许可类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum License {
    /// 公共领域 / CC0（无限制）。
    Cc0,
    /// CC BY（署名）。
    CcBy,
    /// CC BY-NC（署名 + 非商用）—— 红线隔离对象。
    CcByNc,
    /// SIL Open Font License。
    Ofl,
    /// MIT。
    Mit,
    /// Apache-2.0。
    Apache,
    /// 专有（须逐项授权）。
    Proprietary,
}

impl License {
    /// 是否带「非商用」限制。
    pub fn is_noncommercial(&self) -> bool {
        matches!(self, License::CcByNc)
    }

    /// 是否要求署名。
    pub fn requires_attribution(&self) -> bool {
        matches!(self, License::CcBy | License::CcByNc | License::Ofl)
    }

    /// 商用是否安全（无需附加条件即可商用）。
    pub fn commercial_ok(&self) -> bool {
        !self.is_noncommercial() && !matches!(self, License::Proprietary)
    }

    /// 展示名。
    pub fn label(&self) -> &'static str {
        match self {
            License::Cc0 => "CC0",
            License::CcBy => "CC BY",
            License::CcByNc => "CC BY-NC",
            License::Ofl => "OFL",
            License::Mit => "MIT",
            License::Apache => "Apache-2.0",
            License::Proprietary => "Proprietary",
        }
    }
}

/// 许可错误（红线违规）。
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LicenseError {
    /// CC BY-NC 资产在商用语境下被隔离拒绝。
    #[error("CC BY-NC 资产不可用于商用输出: {id}")]
    NonCommercialBlocked { id: String },
    /// 缺少署名。
    #[error("资产需要署名但未提供: {id}")]
    AttributionRequired { id: String },
}

/// 许可策略：红线执行器。
#[derive(Debug, Clone, Copy)]
pub struct LicensePolicy {
    /// 是否允许非商用（CC BY-NC）资产。
    pub allow_noncommercial: bool,
    /// 是否强制署名。
    pub require_attribution: bool,
}

impl Default for LicensePolicy {
    fn default() -> Self {
        Self {
            allow_noncommercial: false,
            require_attribution: true,
        }
    }
}

impl LicensePolicy {
    /// 商用策略：拒绝一切 NC 资产。
    pub fn commercial() -> Self {
        Self {
            allow_noncommercial: false,
            require_attribution: true,
        }
    }

    /// 检查单条资产是否可用；不满足返回错误。
    pub fn permit(&self, asset: &OpenSourceAsset) -> Result<(), LicenseError> {
        if asset.license.is_noncommercial() && !self.allow_noncommercial {
            return Err(LicenseError::NonCommercialBlocked {
                id: asset.id.clone(),
            });
        }
        if self.require_attribution
            && asset.license.requires_attribution()
            && asset.attribution.trim().is_empty()
        {
            return Err(LicenseError::AttributionRequired {
                id: asset.id.clone(),
            });
        }
        Ok(())
    }

    /// 把一组资产划分为（可用, 被隔离的 NC）。商用红线不抛错，改为物理隔离。
    pub fn partition<'a>(
        &self,
        assets: &'a [OpenSourceAsset],
    ) -> (Vec<&'a OpenSourceAsset>, Vec<&'a OpenSourceAsset>) {
        let mut allowed = Vec::new();
        let mut isolated = Vec::new();
        for a in assets {
            if self.permit(a).is_ok() {
                allowed.push(a);
            } else {
                isolated.push(a);
            }
        }
        (allowed, isolated)
    }
}

/// 一条开源矢量 / 装饰字体资产。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSourceAsset {
    /// 稳定 id。
    pub id: String,
    /// 适配体裁（如「仙侠 / 言情」）。
    pub genre: String,
    /// 资产类型。
    pub kind: AssetKind,
    /// 许可。
    pub license: License,
    /// 署名信息（CC BY / OFL 必填）。
    pub attribution: String,
    /// 句柄：字体族名或 SVG 资源标识。
    pub handle: String,
}

/// 分体裁开源资产目录。
#[derive(Debug, Clone, Default)]
pub struct GenreCatalog {
    items: Vec<OpenSourceAsset>,
}

impl GenreCatalog {
    /// 内置精选目录（离线、确定性；真实下载由 [`crate::museum`] / 前端接入）。
    pub fn curated() -> Self {
        let mk = |id: &str,
                  genre: &str,
                  kind: AssetKind,
                  license: License,
                  attribution: &str,
                  handle: &str| OpenSourceAsset {
            id: id.into(),
            genre: genre.into(),
            kind,
            license,
            attribution: attribution.into(),
            handle: handle.into(),
        };
        Self {
            items: vec![
                mk("font.noto-serif-sc", "通用", AssetKind::Font, License::Ofl, "Google / Noto", "Noto Serif SC"),
                mk("font.source-han-serif", "通用", AssetKind::Font, License::Ofl, "Adobe / Source Han", "Source Han Serif SC"),
                mk("font.kaiti-hand", "言情", AssetKind::Font, License::CcByNc, "某开源书法作者", "Kaiti Hand"),
                mk("vec.ink-landscape", "仙侠", AssetKind::Vector, License::Cc0, "", "ink-landscape"),
                mk("vec.vine-frame", "言情", AssetKind::Vector, License::Mit, "open-ornaments", "vine-frame"),
                mk("vec.han-border", "古风", AssetKind::Vector, License::CcByNc, "某纹样库", "han-border"),
                mk("vec.geo-grid", "商务", AssetKind::Vector, License::Cc0, "", "geo-grid"),
            ],
        }
    }

    /// 追加一条资产。
    pub fn push(&mut self, asset: OpenSourceAsset) {
        self.items.push(asset);
    }

    /// 全部资产。
    pub fn all(&self) -> &[OpenSourceAsset] {
        &self.items
    }

    /// 按体裁筛选（空体裁返回全部）。
    pub fn for_genre(&self, genre: &str) -> Vec<&OpenSourceAsset> {
        let g = genre.trim();
        if g.is_empty() {
            self.items.iter().collect()
        } else {
            self.items.iter().filter(|a| a.genre == g).collect()
        }
    }

    /// 商用安全子集（排除 NC 与专有）。
    pub fn commercial_safe(&self) -> Vec<&OpenSourceAsset> {
        self.items.iter().filter(|a| a.license.commercial_ok()).collect()
    }
}

/// 程序化矢量引擎（可选接入；当前均以内置确定性实现兜底）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProceduralEngine {
    /// shan-shui-inf 风格山水生成。
    ShanShuiInf,
    /// roughr 风格手绘粗糙化。
    Roughr,
    /// geo_pattern 几何纹样。
    GeoPattern,
}

impl ProceduralEngine {
    /// 引擎名。
    pub fn name(&self) -> &'static str {
        match self {
            ProceduralEngine::ShanShuiInf => "shan-shui-inf",
            ProceduralEngine::Roughr => "roughr",
            ProceduralEngine::GeoPattern => "geo_pattern",
        }
    }

    /// 对应资产类型（均为矢量）。
    pub fn kind(&self) -> AssetKind {
        AssetKind::Vector
    }

    /// 是否已接入编译（本阶段均为可选，未启用 feature，使用内置兜底）。
    pub fn available(&self) -> bool {
        false
    }
}

/// 程序化引擎目录。
#[derive(Debug, Clone, Default)]
pub struct ProceduralEngines {
    engines: Vec<ProceduralEngine>,
}

impl ProceduralEngines {
    /// 默认三家引擎。
    pub fn default_catalog() -> Self {
        Self {
            engines: vec![
                ProceduralEngine::ShanShuiInf,
                ProceduralEngine::Roughr,
                ProceduralEngine::GeoPattern,
            ],
        }
    }

    /// 全部引擎。
    pub fn all(&self) -> &[ProceduralEngine] {
        &self.engines
    }

    /// 当前可用的引擎（已接入编译的）。
    pub fn available(&self) -> Vec<ProceduralEngine> {
        self.engines.iter().copied().filter(|e| e.available()).collect()
    }
}

/// Asset source category from PRD v2.0 §5.1–5.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetSourceGroup {
    PatternAndProcedural,
    IllustrationAndMuseum,
}

/// Delivery strategy for an official open-source asset source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetDeliveryMode {
    Builtin,
    RegistrySync,
}

/// Official asset source entry from PRD v2.0 §5.1–5.2 (13 sources total).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfficialAssetSource {
    pub id: &'static str,
    pub name: &'static str,
    pub group: AssetSourceGroup,
    pub url: &'static str,
    pub license: License,
    pub license_label: &'static str,
    pub delivery: AssetDeliveryMode,
    pub description: &'static str,
}

impl OfficialAssetSource {
    pub fn commercial_ok(&self) -> bool {
        self.license.commercial_ok()
    }
}

/// All 13 official pattern, procedural engine, illustration, and public-domain
/// museum sources declared in PRD v2.0 §5.1–5.2.
pub const OFFICIAL_ASSET_SOURCES: [OfficialAssetSource; 13] = [
    // §5.1 Patterns & procedural generators (7)
    OfficialAssetSource {
        id: "chinese-patterns",
        name: "chinese-patterns",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/enhaopang-dot/chinese-patterns",
        license: License::Mit,
        license_label: "MIT",
        delivery: AssetDeliveryMode::Builtin,
        description: "东方传统纹样 SVG (78个)",
    },
    OfficialAssetSource {
        id: "chinese-traditional-patterns",
        name: "chinese-traditional-patterns (Wényàng)",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/dososo/chinese-traditional-patterns",
        license: License::CcByNc,
        license_label: "CC BY-NC 4.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "高清传统纹样 (100+含元数据，强制标非商用)",
    },
    OfficialAssetSource {
        id: "hero-patterns",
        name: "Hero Patterns",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/steveschoger/hero-patterns",
        license: License::CcBy,
        license_label: "CC BY 4.0",
        delivery: AssetDeliveryMode::Builtin,
        description: "现代无缝 SVG 几何纹理",
    },
    OfficialAssetSource {
        id: "vintageart",
        name: "vintageart",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/WelshPixie/vintageart",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::Builtin,
        description: "西洋复古花饰与线稿",
    },
    OfficialAssetSource {
        id: "shan-shui-inf",
        name: "shan-shui-inf",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/LingDong-/shan-shui-inf",
        license: License::Mit,
        license_label: "MIT",
        delivery: AssetDeliveryMode::Builtin,
        description: "程序化无限水墨山水引擎",
    },
    OfficialAssetSource {
        id: "roughr",
        name: "roughr",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/orhanbalci/roughr",
        license: License::Apache,
        license_label: "Apache-2.0 / MIT",
        delivery: AssetDeliveryMode::Builtin,
        description: "Rust 手绘素描/排线渲染引擎",
    },
    OfficialAssetSource {
        id: "geo_pattern",
        name: "geo_pattern",
        group: AssetSourceGroup::PatternAndProcedural,
        url: "https://github.com/jasonlong/geo_pattern",
        license: License::Mit,
        license_label: "MIT",
        delivery: AssetDeliveryMode::Builtin,
        description: "字符串哈希确定性几何纹样",
    },
    // §5.2 Open-source illustrations & museum open access (6)
    OfficialAssetSource {
        id: "game-icons",
        name: "game-icons",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/game-icons/icons",
        license: License::CcBy,
        license_label: "CC BY 3.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "奇幻/科幻/网文徽章 SVG (数千枚，版权页自动署名)",
    },
    OfficialAssetSource {
        id: "open-peeps",
        name: "Open Peeps",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/pablostanley/open-peeps",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "手绘人物插画组件库",
    },
    OfficialAssetSource {
        id: "met-open-access",
        name: "The Met Open Access",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/metmuseum/openaccess",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "大都会博物馆馆藏 (47万+含中国古画/浮世绘)",
    },
    OfficialAssetSource {
        id: "cma-open-access",
        name: "Cleveland Museum of Art",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/ClevelandMuseumArt/openaccess",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "克利夫兰艺术博物馆高清馆藏",
    },
    OfficialAssetSource {
        id: "aic-open-access",
        name: "Art Institute of Chicago",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/art-institute-of-chicago/api-data",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "芝加哥艺术学院 (支持 IIIF 裁切)",
    },
    OfficialAssetSource {
        id: "smithsonian-open-access",
        name: "Smithsonian Open Access",
        group: AssetSourceGroup::IllustrationAndMuseum,
        url: "https://github.com/Smithsonian/OpenAccess",
        license: License::Cc0,
        license_label: "CC0 1.0",
        delivery: AssetDeliveryMode::RegistrySync,
        description: "史密森尼博物学/动植物版画 (280万+)",
    },
];

/// Return the 13 official PRD §5.1–5.2 asset sources.
pub fn official_asset_sources() -> &'static [OfficialAssetSource] {
    &OFFICIAL_ASSET_SOURCES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_sources_cover_13_and_isolate_nc() {
        let all = official_asset_sources();
        assert_eq!(all.len(), 13);
        let nc = all
            .iter()
            .filter(|s| !s.commercial_ok())
            .collect::<Vec<_>>();
        assert_eq!(nc.len(), 1);
        assert_eq!(nc[0].id, "chinese-traditional-patterns");
        assert!(all.iter().all(|s| s.url.starts_with("https://github.com/")));
    }

    #[test]
    fn license_flags() {
        assert!(License::CcByNc.is_noncommercial());
        assert!(!License::CcByNc.commercial_ok());
        assert!(License::Cc0.commercial_ok());
        assert!(!License::Proprietary.commercial_ok());
        assert!(License::Ofl.requires_attribution());
    }

    #[test]
    fn commercial_policy_isolates_nc() {
        let cat = GenreCatalog::curated();
        let (allowed, isolated) = LicensePolicy::commercial().partition(cat.all());
        assert!(isolated.iter().all(|a| a.license.is_noncommercial()));
        assert!(isolated.iter().any(|a| a.id == "font.kaiti-hand"));
        assert!(allowed.iter().all(|a| !a.license.is_noncommercial()));
    }

    #[test]
    fn noncommercial_policy_allows_nc() {
        let cat = GenreCatalog::curated();
        let policy = LicensePolicy {
            allow_noncommercial: true,
            require_attribution: false,
        };
        let (allowed, isolated) = policy.partition(cat.all());
        assert!(isolated.is_empty());
        assert!(allowed.iter().any(|a| a.id == "font.kaiti-hand"));
    }

    #[test]
    fn permit_blocks_nc_with_error() {
        let cat = GenreCatalog::curated();
        let nc = cat.all().iter().find(|a| a.license.is_noncommercial()).unwrap();
        let err = LicensePolicy::commercial().permit(nc).unwrap_err();
        assert!(matches!(err, LicenseError::NonCommercialBlocked { .. }));
    }

    #[test]
    fn genre_filter_and_commercial_safe() {
        let cat = GenreCatalog::curated();
        assert_eq!(cat.for_genre("言情").len(), 2);
        assert!(cat.commercial_safe().iter().all(|a| a.license.commercial_ok()));
    }

    #[test]
    fn procedural_engines_catalog() {
        let engines = ProceduralEngines::default_catalog();
        assert_eq!(engines.all().len(), 3);
        assert!(engines.available().is_empty()); // 本阶段均未接入
        assert_eq!(ProceduralEngine::GeoPattern.name(), "geo_pattern");
    }
}
