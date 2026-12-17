//! 三级视觉成本路由：L0 零生图费智能策展 / L1 混合省钱 / L2 全量 AI 典藏。
//!
//! 路由为每个视觉槽位（封面 / 卷首 / 章头 / 分隔 / 尾花）选择生成模式
//! （[`GenerationMode`]）并估算成本。L0/L1 不依赖任何 AI 或生图服务；L2 的
//! [`GenerationMode::AiGenerated`] 为 M3 端侧 ONNX / LLM 生图预留，本阶段仅规划不执行。

/// 视觉成本档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostTier {
    /// L0：零生图费，全程序化智能策展。
    L0,
    /// L1：混合省钱，主视觉用公版 CC0 典藏，装饰用程序化。
    L1,
    /// L2：全量 AI 典藏（预留 M3 生图）。
    L2,
}

impl CostTier {
    /// 字符串标识（配置 / 前端用）。
    pub fn as_str(&self) -> &'static str {
        match self {
            CostTier::L0 => "L0",
            CostTier::L1 => "L1",
            CostTier::L2 => "L2",
        }
    }

    /// 从字符串解析（大小写不敏感）。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "L0" | "0" => Some(CostTier::L0),
            "L1" | "1" => Some(CostTier::L1),
            "L2" | "2" => Some(CostTier::L2),
            _ => None,
        }
    }
}

/// 视觉槽位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualSlot {
    /// 封面。
    Cover,
    /// 卷首过渡页。
    VolumeOpening,
    /// 章节头图。
    ChapterBanner,
    /// 场景分隔纹样。
    SceneDivider,
    /// 章末尾花。
    Endpiece,
}

impl VisualSlot {
    /// 展示名。
    pub fn label(&self) -> &'static str {
        match self {
            VisualSlot::Cover => "cover",
            VisualSlot::VolumeOpening => "volume-opening",
            VisualSlot::ChapterBanner => "chapter-banner",
            VisualSlot::SceneDivider => "scene-divider",
            VisualSlot::Endpiece => "endpiece",
        }
    }
}

/// 生成模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationMode {
    /// 程序化矢量引擎（零成本、确定性）。
    Procedural,
    /// 公版 CC0 典藏策展（零成本、免 Key）。
    Curated,
    /// AI 生图（M3 预留；成本 > 0）。
    AiGenerated,
}

/// 单个槽位的路由计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotPlan {
    pub slot: VisualSlot,
    pub mode: GenerationMode,
    /// 估算成本（微单位；1 单位 = 1e-6，仅用于相对比较）。
    pub est_cost_micros: u64,
}

/// 一次路由的完整结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostRoute {
    pub tier: CostTier,
    pub plans: Vec<SlotPlan>,
    pub total_cost_micros: u64,
    /// 说明（成本构成 / 许可提示）。
    pub notes: String,
}

impl CostRoute {
    /// 槽位计划数量。
    pub fn len(&self) -> usize {
        self.plans.len()
    }
    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.plans.is_empty()
    }
    /// 是否完全零成本。
    pub fn is_zero_cost(&self) -> bool {
        self.total_cost_micros == 0
    }
}

/// 路由请求。
#[derive(Debug, Clone, Copy)]
pub struct RouteRequest {
    /// 成本档位。
    pub tier: CostTier,
    /// 章节数（决定章头图数量，至少 1）。
    pub chapter_count: usize,
    /// 是否商用（商用强制禁用 CC BY-NC）。
    pub commercial: bool,
    /// 是否允许非商用资产（商用语境下会被强制置 false）。
    pub allow_noncommercial: bool,
}

impl RouteRequest {
    /// 构造（默认非商用、不允许 NC）。
    pub fn new(tier: CostTier, chapter_count: usize) -> Self {
        Self {
            tier,
            chapter_count: chapter_count.max(1),
            commercial: false,
            allow_noncommercial: false,
        }
    }

    /// 商用语境（自带 NC 红线）。
    pub fn commercial(tier: CostTier, chapter_count: usize) -> Self {
        Self {
            tier,
            chapter_count: chapter_count.max(1),
            commercial: true,
            allow_noncommercial: false,
        }
    }

    /// 实际生效的「是否允许非商用」：商用语境恒 false。
    pub fn effective_allow_noncommercial(&self) -> bool {
        self.allow_noncommercial && !self.commercial
    }
}

/// AI 单图估算成本（微单位，仅相对比较用）。
const AI_IMAGE_MICROS: u64 = 4_000;

/// 执行路由规划。
pub fn plan(req: &RouteRequest) -> CostRoute {
    let chapters = req.chapter_count.max(1);
    // 槽位清单：封面 1、卷首 1、章头每章 1、分隔 2、尾花 1。
    let mut slots: Vec<VisualSlot> = Vec::new();
    slots.push(VisualSlot::Cover);
    slots.push(VisualSlot::VolumeOpening);
    for _ in 0..chapters {
        slots.push(VisualSlot::ChapterBanner);
    }
    slots.push(VisualSlot::SceneDivider);
    slots.push(VisualSlot::SceneDivider);
    slots.push(VisualSlot::Endpiece);

    let plans: Vec<SlotPlan> = slots
        .into_iter()
        .map(|slot| {
            let mode = mode_for(req.tier, slot);
            let cost = match mode {
                GenerationMode::Procedural | GenerationMode::Curated => 0,
                GenerationMode::AiGenerated => AI_IMAGE_MICROS,
            };
            SlotPlan {
                slot,
                mode,
                est_cost_micros: cost,
            }
        })
        .collect();

    let total: u64 = plans.iter().map(|p| p.est_cost_micros).sum();
    let notes = route_notes(req, total);
    CostRoute {
        tier: req.tier,
        plans,
        total_cost_micros: total,
        notes,
    }
}

fn mode_for(tier: CostTier, slot: VisualSlot) -> GenerationMode {
    match tier {
        CostTier::L0 => GenerationMode::Procedural,
        CostTier::L1 => match slot {
            // 主视觉走公版 CC0 典藏（免费且质感高），装饰走程序化。
            VisualSlot::Cover | VisualSlot::VolumeOpening => GenerationMode::Curated,
            _ => GenerationMode::Procedural,
        },
        CostTier::L2 => GenerationMode::AiGenerated,
    }
}

fn route_notes(req: &RouteRequest, total: u64) -> String {
    let nc = if req.effective_allow_noncommercial() {
        "允许 CC BY-NC"
    } else {
        "排除 CC BY-NC（商用红线）"
    };
    match req.tier {
        CostTier::L0 => format!("L0 全程序化策展，零生图费；{nc}"),
        CostTier::L1 => format!(
            "L1 主视觉用公版 CC0 典藏、装饰程序化，成本 {total} 微单位；{nc}"
        ),
        CostTier::L2 => format!(
            "L2 全量 AI 典藏（M3 预留，本阶段不执行生图），估算 {total} 微单位；{nc}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_parse_roundtrip() {
        for t in [CostTier::L0, CostTier::L1, CostTier::L2] {
            assert_eq!(CostTier::parse(t.as_str()), Some(t));
        }
        assert_eq!(CostTier::parse("l1"), Some(CostTier::L1));
        assert_eq!(CostTier::parse("bad"), None);
    }

    #[test]
    fn l0_all_procedural_zero_cost() {
        let route = plan(&RouteRequest::new(CostTier::L0, 5));
        assert!(route.is_zero_cost());
        assert!(route
            .plans
            .iter()
            .all(|p| p.mode == GenerationMode::Procedural));
        // 槽位数 = 封面1 + 卷首1 + 章头5 + 分隔2 + 尾花1 = 10
        assert_eq!(route.len(), 10);
    }

    #[test]
    fn l1_hero_curated_chrome_procedural() {
        let route = plan(&RouteRequest::new(CostTier::L1, 3));
        assert!(route.is_zero_cost()); // 典藏=CC0 免费
        let cover = route
            .plans
            .iter()
            .find(|p| p.slot == VisualSlot::Cover)
            .unwrap();
        assert_eq!(cover.mode, GenerationMode::Curated);
        let banner = route
            .plans
            .iter()
            .find(|p| p.slot == VisualSlot::ChapterBanner)
            .unwrap();
        assert_eq!(banner.mode, GenerationMode::Procedural);
    }

    #[test]
    fn l2_all_ai_cost_positive() {
        let route = plan(&RouteRequest::new(CostTier::L2, 4));
        assert!(route.total_cost_micros > 0);
        assert!(route
            .plans
            .iter()
            .all(|p| p.mode == GenerationMode::AiGenerated));
    }

    #[test]
    fn commercial_forces_nc_off() {
        let req = RouteRequest::commercial(CostTier::L1, 2);
        assert!(!req.effective_allow_noncommercial());
        // 即便显式传入 allow_noncommercial，商用时仍被强制关闭。
        let req2 = RouteRequest {
            allow_noncommercial: true,
            ..RouteRequest::commercial(CostTier::L1, 2)
        };
        assert!(!req2.effective_allow_noncommercial());
    }

    #[test]
    fn chapter_count_affects_banner_slots() {
        let a = plan(&RouteRequest::new(CostTier::L0, 1));
        let b = plan(&RouteRequest::new(CostTier::L0, 6));
        assert!(b.len() > a.len());
        let banners_a = a
            .plans
            .iter()
            .filter(|p| p.slot == VisualSlot::ChapterBanner)
            .count();
        let banners_b = b
            .plans
            .iter()
            .filter(|p| p.slot == VisualSlot::ChapterBanner)
            .count();
        assert_eq!(banners_a, 1);
        assert_eq!(banners_b, 6);
    }
}
