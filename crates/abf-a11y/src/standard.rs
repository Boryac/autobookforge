//! 无障碍标准与符合性等级定义。

use serde::{Deserialize, Serialize};

/// 涉及的无障碍标准。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standard {
    /// EPUB Accessibility 1.1（W3C）。
    EpubA11y11,
    /// 欧盟无障碍法案（EAA），技术映射 EN 301 549 / WCAG 2.1 AA。
    Eaa,
    /// WCAG 2.1。
    Wcag21,
}

impl Standard {
    /// 简短标识。
    pub fn as_str(&self) -> &'static str {
        match self {
            Standard::EpubA11y11 => "EPUB A11y 1.1",
            Standard::Eaa => "EAA/EN 301 549",
            Standard::Wcag21 => "WCAG 2.1",
        }
    }

    /// 全称。
    pub fn title(&self) -> &'static str {
        match self {
            Standard::EpubA11y11 => "EPUB Accessibility 1.1",
            Standard::Eaa => "European Accessibility Act (EN 301 549)",
            Standard::Wcag21 => "Web Content Accessibility Guidelines 2.1",
        }
    }

    /// 本套件评估的全部标准。
    pub fn all() -> &'static [Standard] {
        &[Standard::EpubA11y11, Standard::Eaa, Standard::Wcag21]
    }
}

/// 符合性等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConformanceLevel {
    /// A 级。
    A,
    /// AA 级（EAA / 发行默认目标）。
    AA,
    /// AAA 级。
    AAA,
}

impl ConformanceLevel {
    /// 展示名。
    pub fn as_str(&self) -> &'static str {
        match self {
            ConformanceLevel::A => "A",
            ConformanceLevel::AA => "AA",
            ConformanceLevel::AAA => "AAA",
        }
    }

    /// 解析（大小写不敏感），默认 AA。
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "A" => ConformanceLevel::A,
            "AAA" => ConformanceLevel::AAA,
            _ => ConformanceLevel::AA,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_parse() {
        assert_eq!(ConformanceLevel::parse("aa"), ConformanceLevel::AA);
        assert_eq!(ConformanceLevel::parse("AAA"), ConformanceLevel::AAA);
        assert_eq!(ConformanceLevel::parse("x"), ConformanceLevel::AA);
    }

    #[test]
    fn standard_labels() {
        assert_eq!(Standard::all().len(), 3);
        assert_eq!(Standard::Wcag21.as_str(), "WCAG 2.1");
    }
}
