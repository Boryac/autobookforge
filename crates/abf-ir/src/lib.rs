//! # abf-ir —— AutoBookForge Book IR
//!
//! 双层隔离的书籍中间表示：
//!
//! 1. **Author Source Layer（作者源层）** —— 只读原稿文本，所有定位通过 [`Span`]
//!    的字节区间完成，绝不回写，保证任何审校/剥离都可追溯与回滚。
//! 2. **Editorial Overlay Layer（编辑叠加层）** —— 以 [`OverlayOp`] 形式叠加的
//!    审校 / 剥离 / 插入操作，可通过 [`CommandStack`] 实现 Undo / Redo 与回滚，
//!    并可一键剥离（丢弃叠加层）还原到原始作者源。
//!
//! 另有 [`book`] 提供规范化 Book 数据模型（书 → 章 → 块），[`fingerprint`] 提供
//! 章节级增量缓存指纹（blake3）。
//!
//! > 状态：M1 Phase 1 骨架。数据结构与核心语义已实现并有单元测试覆盖；
//! > 后续 ingest / layout 引擎在此之上接入，不应修改本 crate 的公共语义。

pub mod book;
pub mod command;
pub mod fingerprint;
pub mod overlay;
pub mod source;
pub mod span;

pub use book::{Block, BlockKind, Book, BookMeta, Chapter};
pub use command::{AddOverlayOp, Command, CommandStack};
pub use fingerprint::{content_fingerprint, text_fingerprint};
pub use overlay::{Overlay, OverlayError, OverlayOp};
pub use source::AuthorSource;
pub use span::Span;
