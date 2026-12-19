//! 许可（License）：SPDX 分类、市场红线执行与第三方 NOTICE 自动汇总。
//!
//! 许可分类复用 [`abf_assets::sources::License`]，与 M2 资产红线同一判据；此处在其上
//! 增加 SPDX 标识映射与插件市场策略。分发 / 安装时强制携带许可全文，并把整包依赖的
//! 第三方许可自动汇总为可归档的 `NOTICE`。

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use abf_assets::sources::License;

/// 一份许可声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseInfo {
    /// SPDX 标识（如 `MIT` / `Apache-2.0` / `CC-BY-NC-4.0`）。
    pub spdx: String,
    /// 人类可读名称。
    #[serde(default)]
    pub name: String,
    /// 许可全文 URL。
    #[serde(default)]
    pub url: String,
    /// 许可全文（分发时自动嵌入）。
    #[serde(default)]
    pub text: String,
}

impl LicenseInfo {
    /// 构造许可声明。
    pub fn new(spdx: impl Into<String>, name: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            spdx: spdx.into(),
            name: name.into(),
            url: url.into(),
            text: String::new(),
        }
    }

    /// 是否有效（必须含非空 SPDX）。
    pub fn is_valid(&self) -> bool {
        !self.spdx.trim().is_empty()
    }

    /// 映射到 M2 资产许可分类；未知 SPDX 视为专有。
    pub fn classify(&self) -> License {
        match self.spdx.trim().to_ascii_uppercase().as_str() {
            "MIT" => License::Mit,
            "APACHE-2.0" | "APACHE" => License::Apache,
            "OFL-1.1" | "OFL" => License::Ofl,
            "CC0-1.0" | "CC0" => License::Cc0,
            "CC-BY-4.0" | "CC-BY-3.0" | "CC-BY" => License::CcBy,
            "CC-BY-NC-4.0" | "CC-BY-NC-3.0" | "CC-BY-NC" => License::CcByNc,
            _ => License::Proprietary,
        }
    }

    /// 是否 OSI 认可（可商用 + 开源）。
    pub fn is_osi_like(&self) -> bool {
        matches!(
            self.classify(),
            License::Mit | License::Apache | License::Ofl
        )
    }
}

/// 插件市场许可策略。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PluginLicensePolicy {
    /// 是否允许非商用（CC BY-NC）许可。
    pub allow_noncommercial: bool,
    /// 是否允许专有许可。
    pub allow_proprietary: bool,
    /// 显式禁止的 SPDX 标识（大小写不敏感）。
    pub deny: Vec<String>,
}

impl PluginLicensePolicy {
    /// 严苛的商用策略：拒绝 NC 与专有。
    pub fn commercial() -> Self {
        Self::default()
    }

    /// 校验单条许可；返回拒绝原因。
    pub fn check(&self, lic: &LicenseInfo) -> Result<(), String> {
        let spdx_upper = lic.spdx.trim().to_ascii_uppercase();
        if self.deny.iter().any(|d| d.trim().to_ascii_uppercase() == spdx_upper) {
            return Err(format!("许可 {} 被列入市场黑名单", lic.spdx));
        }
        let class = lic.classify();
        if class.is_noncommercial() && !self.allow_noncommercial {
            return Err(format!("非商用许可 {} 不允许进入商用市场", lic.spdx));
        }
        if matches!(class, License::Proprietary) && !self.allow_proprietary {
            return Err(format!("专有许可 {} 需逐项授权", lic.spdx));
        }
        Ok(())
    }

    /// 是否需要署名。
    pub fn requires_attribution(lic: &LicenseInfo) -> bool {
        lic.classify().requires_attribution()
    }
}

/// 第三方许可自动汇总（NOTICE）。
#[derive(Debug, Clone, Default)]
pub struct ThirdPartyNotices {
    entries: Vec<(String, String, LicenseInfo)>, // (id, version, license)
}

impl ThirdPartyNotices {
    /// 新建空汇总。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条插件许可。
    pub fn add(&mut self, id: impl Into<String>, version: impl Into<String>, lic: LicenseInfo) {
        self.entries.push((id.into(), version.into(), lic));
    }

    /// 条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 渲染为可归档的 `NOTICE` 文本（确定性：按 id 排序）。
    pub fn render(&self) -> String {
        let mut entries = self.entries.clone();
        entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out = String::from("# Third-Party Notices\n\n");
        out.push_str("本产物包含以下第三方插件，其许可与版权声明如下：\n\n");
        for (id, version, lic) in &entries {
            let _ = writeln!(out, "## {id} {version}");
            let _ = writeln!(out, "- SPDX: {}", if lic.spdx.is_empty() { "-" } else { &lic.spdx });
            if !lic.name.is_empty() {
                let _ = writeln!(out, "- 名称: {}", lic.name);
            }
            if !lic.url.is_empty() {
                let _ = writeln!(out, "- 来源: {}", lic.url);
            }
            if !lic.text.trim().is_empty() {
                let _ = writeln!(out, "\n```\n{}\n```\n", lic.text.trim());
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_spdx() {
        assert_eq!(LicenseInfo::new("MIT", "", "").classify(), License::Mit);
        assert_eq!(
            LicenseInfo::new("CC-BY-NC-4.0", "", "").classify(),
            License::CcByNc
        );
        assert_eq!(
            LicenseInfo::new("GPL-3.0", "", "").classify(),
            License::Proprietary
        );
    }

    #[test]
    fn commercial_policy_blocks_nc_and_proprietary() {
        let p = PluginLicensePolicy::commercial();
        assert!(p.check(&LicenseInfo::new("CC-BY-NC-4.0", "", "")).is_err());
        assert!(p.check(&LicenseInfo::new("GPL-3.0", "", "")).is_err());
        assert!(p.check(&LicenseInfo::new("MIT", "", "")).is_ok());
    }

    #[test]
    fn notices_are_sorted_and_embed_text() {
        let mut n = ThirdPartyNotices::new();
        let mut mit = LicenseInfo::new("MIT", "MIT", "https://opensource.org/licenses/MIT");
        mit.text = "Permission is hereby granted...".into();
        n.add("com.b", "1.0.0", mit);
        n.add("com.a", "2.0.0", LicenseInfo::new("Apache-2.0", "Apache", ""));
        let text = n.render();
        let a = text.find("com.a").unwrap();
        let b = text.find("com.b").unwrap();
        assert!(a < b);
        assert!(text.contains("Permission is hereby granted"));
    }
}
