//! # abf-export —— EPUB 3.3（Reflowable）与 PDF 导出
//!
//! - [`EpubExporter`]：合法 EPUB 3 容器（mimetype 首条 Stored、container.xml、
//!   OPF 3.0、Navigation Document、章节 XHTML、样式与封面）。
//! - [`PdfExporter`]：生成 Typst 源并优先用 `typst` 编译；无 typst 时回退
//!   Chrome / Edge headless 打印同一份 Reflowable HTML。
//!
//! EPUB 与 PDF 共用 [`abf_layout::StyleCompiler`] 产出的、受白名单约束的 CSS，
//! 其中注入 `orphans` / `widows` / `break-inside` / `line-break` 等排印约束
//! （Reflowable 软约束，不做硬分页）。

pub mod a11y;
pub mod a11y_meta;
pub mod channel;
pub mod colophon;
pub mod cover_wrap;
pub mod epub;
mod epub_sections;
pub mod html;
mod editorial;
mod editorial_figures;
mod premium_candidate;
mod whole_book;
mod whole_nav;
mod whole_texture;
pub use whole_texture::{validate_chapter_papers, ChapterPaper, ChapterPaperAssignment, ChapterPaperPlan};
pub use whole_book::{WholeBookEdition, WholeBookNotes, WholeBookOptions, WholeBookRole, WholeBookSource, PublicEditionHistoryEntry, validate_public_edition_history, DialogueReadingTurn, dialogue_reading_turn_candidates, validate_dialogue_reading_turns};
pub use epub::{validate_whole_book_approved_opened_edition, validate_whole_book_edition, validate_whole_book_opened_edition};
pub use html::chapter_openers::{chapter_opener_anchor_candidate, validate_approved_chapter_openers, validate_met_chapter_openers, ApprovedChapterOpener, ChapterOpenerAsset, MetChapterOpener};
pub use premium_candidate::{premium_candidate_ids, validate_premium_candidate};
pub use editorial_figures::{EditorialPlateCommentary, archival_figure_anchor_candidates, validate_whole_book_figures, whole_book_figure_asset_key, MIN_ZHEN_PRINT_BYTES, MIN_ZHEN_PRINT_SOURCE_SHA256, CHURCH_FERN_SCREEN_BYTES, CHURCH_FERN_SCREEN_SHA256, figure_anchor_candidates, figure_block_fingerprint, met_figure_asset_key, scene_figure_anchor_candidates, validate_met_figure_edition, validate_editorial_texture, FigureCaption, FigurePlacement, MetFigureEdition, MET_54400_SOURCE_SHA256, MET_70033_SOURCE_SHA256};
pub use editorial::{render_editorial_html, ChapterEditorialOverride, DialoguePresentation, EditorialEdition, OpenerMotif, SystemPresentation};
pub mod interactive;
pub mod links;
pub mod media_overlay;
pub mod pdf;
mod pdf_notes;
mod pdf_scholarly;
pub mod review;
pub mod scholarly;
pub mod ssml;

pub use a11y::{accessibility_report, contrast_ratio, render_a11y_markdown, A11yCheck, A11yReport, ContrastPair};
pub use a11y_meta::AccessibilityMetadata;
pub use channel::{check_channel, summarize as summarize_channel, Channel, ChannelIssue, IssueSeverity};
pub use colophon::render_colophon;
pub use cover_wrap::{render_cover_wrap, render_cover_wrap_with_isbn, CoverPanel, CoverRaster, CoverWrap, CoverWrapError, CoverWrapGeometry, CoverWrapSpec, RectUm, Rgb};
pub use epub::{export_picture_book, EmbeddedFont, EpubExporter, EpubReport};
mod epub_volume_nav;
pub use epub_volume_nav::{EpubVolume, EpubVolumeNav};
pub use html::note_diagnostics::{inspect_chapter_note_links, CanonicalNoteDiagnostics, UnresolvedNoteLocation};
pub use html::note_relink::{eligible_note_relink_targets, prepare_exact_note_relink, EligibleNoteRelink, ExactNoteRelinkCandidate, ExactNoteRelinkRequest, NoteRelinkHold};
pub use html::{
    block_to_html, block_to_html_in, escape_html, render_chapters, render_chapters_with_annotations, render_print_html,
    render_print_html_with, render_print_html_with_annotations, render_title_page, substitute_noterefs,
    title_page_fragment, AnnotationPlacement, RenderedDoc,
};
pub use media_overlay::{NarrationClip, NarrationTrack};
pub use pdf::{detect_engine, render_typst, typst_on_path, EngineProbe, PdfEngine, PdfExporter, PdfInteriorGeometry, PdfReport, PdfFacingProofOptions, PdfFacingProofReport, PdfArchivalProofReport};
pub use review::{render_review_package, review_source_revision, ReviewNote};
pub use interactive::{export_interactive_book, render_interactive_book, render_interactive_book_with_links, BranchChoice, ChapterInteraction, Interaction, InteractiveError, InteractiveReport};
pub use links::{render_publisher_links, PublisherLink, PublisherLinkError, PublisherLinkKind};
pub use scholarly::render_scholarly_html;
pub use ssml::{render_ssml_chapters_with_pacing, NarrationPacing, SsmlPacingError, SsmlPacingPlan, SsmlPacingPlanHint, render_ssml_chapters, render_ssml_chapters_with_hints, NarrationVoice, PronunciationOverride, PronunciationValue, SsmlChapter, SsmlHintError, SsmlPronunciationPlan};

use thiserror::Error;

/// 导出错误。
#[derive(Debug, Error)]
pub enum ExportError {
    /// IO 错误。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    /// ZIP 容器错误。
    #[error("ZIP 错误: {0}")]
    Zip(String),
    /// 样式错误。
    #[error("样式错误: {0}")]
    Layout(String),
    /// 无可用 PDF 引擎。
    #[error("无可用 PDF 引擎（typst / chrome / edge 均未找到）")]
    NoPdfEngine,
    /// 外部进程失败。
    #[error("外部进程失败: {0}")]
    Process(String),
}

impl From<zip::result::ZipError> for ExportError {
    fn from(e: zip::result::ZipError) -> Self {
        ExportError::Zip(e.to_string())
    }
}

/// 导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Epub,
    Pdf,
}

impl ExportFormat {
    /// 文件扩展名。
    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::Epub => "epub",
            ExportFormat::Pdf => "pdf",
        }
    }
}

/// 导出器接口。
pub trait Exporter {
    /// 导出格式。
    fn format(&self) -> ExportFormat;
}
