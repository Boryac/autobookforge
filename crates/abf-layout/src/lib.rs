//! # abf-layout —— 确定性样式编译 / Design Tokens / Safe CSS Subset / CJK·竖排·注音·双语
//!
//! 提供 [`StyleCompiler`]：把 [`DesignTokens`] 与 [`LayoutSettings`] 确定性编译为
//! 受白名单约束的 CSS（[`CompiledStyles`]），并给出块级语义分类
//! （[`classify`]）与文档级 class。产出的 CSS 不含脚本 / 外部 url，可安全注入
//! EPUB 与打印管线。品类模板包（[`Category`] / [`TemplateBundle`]）以声明式的
//! 令牌覆盖与专属块样式叠加在预设之上。

pub mod cite;
pub mod classical_plan;
pub mod classify;
pub mod css;
pub mod magazine;
pub mod magazine_proof;
pub mod picture_book;
pub mod premium_profiles;
pub mod print_proof;
pub mod foldout;
pub mod scholarly;
pub mod templates;
pub mod textbook;
pub mod tokens;

pub use cite::{apply_citations, format_reference, parse_bibtex, BibEntry, CitationReport};
pub use classify::{classify, BlockClass, LayoutSettings};
pub use css::{is_safe_property, is_safe_value, validate_css, CompiledStyles, StyleCompiler};
pub use templates::{
    resolve_bundle, Category, TemplateBundle, TemplateDef, TemplateFamily, TokenOverrides,
};
pub use tokens::DesignTokens;

use thiserror::Error;

/// CSS 安全校验错误。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CssError {
    /// 属性不在白名单。
    #[error("非法 CSS 属性: {0}")]
    UnsafeProperty(String),
    /// 属性值含危险内容。
    #[error("非法 CSS 值: {0}")]
    UnsafeValue(String),
}

/// 布局引擎接口（供后续引擎 / 管线调用）。
pub trait LayoutEngine {
    /// 引擎名。
    fn name(&self) -> &str;
    /// 编译样式。
    fn compile_styles(
        &self,
        tokens: &DesignTokens,
        settings: &LayoutSettings,
    ) -> Result<CompiledStyles, Vec<CssError>>;
}

impl LayoutEngine for StyleCompiler {
    fn name(&self) -> &str {
        "abf-style-compiler"
    }

    fn compile_styles(
        &self,
        tokens: &DesignTokens,
        settings: &LayoutSettings,
    ) -> Result<CompiledStyles, Vec<CssError>> {
        self.compile(tokens, settings)
    }
}