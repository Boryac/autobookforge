//! # abf-assets —— 字体 / 图片资源管理
//!
//! **M1 骨架**：定义资源解析接口契约。具体资源定位、复制、校验与嵌入式字体
//! 子集化由后续 assets 引擎 worker 实现。

/// 资源解析器接口：把资源键（如字体逻辑名、图片路径）解析为实体路径。
pub trait AssetResolver {
    /// 解析资源键为路径字符串；未命中返回 `None`。
    fn resolve(&self, key: &str) -> Option<String>;
}
