//! # abf-project —— AutoBookForge 工程规范
//!
//! - [`bookfile`]：`Bookfile.toml` schema（书籍 / 样式 / 资源 / 布局 / 视觉 / 导出 /
//!   章节），解析与校验。
//! - [`editing`]：编辑会话，把 `abf-ir` 的 Command Pattern Undo/Redo 接入工程层。
//! - [`cache`]：Blake3 章节级增量编译缓存。
//! - [`history`]：导出历史与不可变快照（记录 / 回滚）。

pub mod batch_report;
pub mod bookfile;
pub mod bookfile_diff;
pub mod cache;
pub mod distribution;
pub mod editing;
pub mod editions;
pub mod history;
pub mod scaffold;
pub mod services;
pub mod publisher;
pub mod translation;
pub mod workspace;
pub mod edition_lineage;
pub mod series;
pub mod starter;

pub use abf_layout::Category;
pub use bookfile::{
    AssetsSection, BookSection, Bookfile, ChapterEntry, ExportSection, LayoutSection,
    ProofreadSection, StylePreset, StyleSection, ValidationError, VisualSection,
};
pub use cache::{CacheEntry, IncrementalCache, CACHE_FILE};
pub use distribution::{CatalogError, ChannelOffer, DistributionCatalog, EditionProduct, ListingStatus, Price, Promotion, PublicationFormat, SalesChannel, DISTRIBUTION_CATALOG_FILE, normalize_isbn13};
pub use editing::EditSession;
pub use editions::{Edition, EditionError, EditionKind, EditionLineage, EDITIONS_FILE};
pub use history::{ExportHistory, HistoryEntry};
pub use publisher::{EditionHandoff, PublisherWorkflow, PublishingAction, PublishingError, PublishingEvent, PublishingRole, PublishingStage, PUBLISHER_WORKFLOW_FILE};
pub use translation::{TranslationError, TranslationMemory, TranslationStatus, TranslationView, TRANSLATION_MEMORY_FILE};
pub use workspace::{ResolvedBook, Series, Workspace, WorkspaceBook, WorkspaceError, DEFAULT_WORKSPACE};

use thiserror::Error;

/// 工程配置错误。
#[derive(Debug, Error)]
pub enum ProjectError {
    /// 文件读写失败。
    #[error("读取 Bookfile 失败: {0}")]
    Io(#[from] std::io::Error),
    /// TOML 解析失败。
    #[error("Bookfile TOML 解析失败: {0}")]
    Parse(#[from] toml::de::Error),
    /// 校验失败（聚合多条错误信息）。
    #[error("Bookfile 校验失败: {0}")]
    Validation(String),
    /// 缓存读写失败。
    #[error("缓存错误: {0}")]
    Cache(String),
}
