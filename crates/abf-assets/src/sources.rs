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

#[cfg(test)]
mod tests {
    use super::*;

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
