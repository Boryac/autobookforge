//! # abf-studio-core —— M2 Studio 无 UI 核心服务层
//!
//! 把 Phase A 的 Rust 核心（ingest / layout / visual / assets / pipeline）封装为一组
//! **可序列化** 的纯函数式服务，供 Tauri Studio 的命令层直接调用，也供集成测试复用。
//!
//! 设计原则：
//! - **零 UI 依赖**：本 crate 不引入 tauri，只依赖 Phase A crate，便于 `cargo test` 快速验证。
//! - **DTO 边界**：所有对外类型均 `Serialize + Deserialize`，等价于 IPC 契约。
//! - **严格 M2 不越界**：仅调度既有能力，不内置 ONNX / LLM / WASM（留 M3-M4）。
//!
//! 对外能力：
//! - [`ingest_book`]：TXT/MD/EPUB → 可编辑 AST（章节树 + 块），供大纲树与预览。
//! - [`ingest_sample`] / [`sample_catalog`]：随 Studio 内嵌的示例书稿，离线即可导入。
//! - [`build_from_input`] / [`build_from_bookfile`] / [`build_from_ast`]：调用管线产出 EPUB/PDF + 视觉资产。
//! - [`plan_assets`]：三级视觉成本路由 + 许可红线检视。
//! - [`visual_preview`]：确定性美术指导 + 封面/卷首 SVG，供「封面成品」页。
//! - [`render_preview_html`]：把 AST 编译为与导出同源的 Reflowable HTML（预览与产物一致）。
//! - [`preflight`]：出版前体检（结构 / 编码 / 排印 / 许可）。
//! - [`diff_text`]：字符级 LCS Diff，供 Git 风格校对审校台。
//! - [`editing`]：M3.5 编辑服务——精校补丁产出/应用、体检一键自动修复、全文检索替换。

pub mod editing;
pub mod epub_art_review;
pub mod epub_note_review;
pub mod chapter_ssml;
pub mod markdown_import;
pub mod atx_note_relink;
pub mod whole_book_preview;
mod export_history;
mod studio_draft;
mod editorial_host;
pub use editorial_host::{StudioWorkbenchApprovalRequest, StudioWorkbenchPreviewRequest, StudioWorkbenchRollbackRequest};
pub use editorial_host::{EditorialPreview, StudioEditorialApprovalRequest, StudioEditorialHost, StudioEditorialPreviewRequest, StudioEditorialResult, StudioEditorialRollbackRequest};
mod workspace_shelf;
mod workspace_shelf_proof;
mod workspace_starter;
pub use workspace_starter::{StarterForm, StarterPreview, StarterReceipt, WorkspaceStarterHost};
pub use workspace_shelf_proof::{ShelfProofHost, ShelfSavedReview, ShelfEpubProofReceipt, WorkspaceProofVerification, WorkspaceProofComparison};
pub use workspace_shelf::{workspace_shelf, workspace_shelf_details, workspace_shelf_open, workspace_shelf_preflight, ShelfCatalog, ShelfDetails, WorkspaceSavedBookCheck};
mod reader_compat;
pub use reader_compat::{reader_compatibility, CompatMatrix};
pub use abf_preflight::QualityDossier;
pub use studio_draft::{open_studio_draft, save_studio_draft, StoredDraftStyle, StudioDraft};
pub use export_history::{read_export_history, read_registered_edition_lineage, RegisteredEditionLineage, EditionHistoryHost, ExportRecoveryHost, ExportRecoveryPreview, EpubPackageAudit, HistoryEntry, RecoveryResult};
#[cfg(test)]
mod recovery_tests;
mod trial_handoff;
pub use trial_handoff::{StudioTrialCopy, StudioTrialHost};

pub use abf_bi::{BookBiReport, BookSemanticDiff};

use serde::{Deserialize, Serialize};

use abf_assets::museum::{CuratedIndex, MuseumProvider, StaticMuseumProvider};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use abf_assets::sources::{GenreCatalog, LicensePolicy};
use abf_export::render_print_html_with;
use abf_ingest::ingest;
use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use abf_layout::{resolve_bundle, Category, DesignTokens, LayoutSettings, StyleCompiler, TemplateDef};
use abf_pipeline::{build_book, build_from_bookfile as pipe_build_from_bookfile, BuildReport, BuildRequest};
use abf_visual::{
    render_cover, style_sheet, ArtBrief, CoverOptions, CoverPalette, PatternKind, VisualStyleSheet,
};

// ============================================================================
// 通用 DTO
// ============================================================================

/// 文本块 DTO（可编辑 AST 的基本单元）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDto {
    /// 类型：`heading` / `paragraph` / `quote` / `separator` / `verse`。
    pub kind: String,
    /// 标题层级（仅 heading 有意义，1=卷/章级）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// 文本。
    pub text: String,
    /// 双语对照译文。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

/// 章 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterDto {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub blocks: Vec<BlockDto>,
    #[serde(default)]
    pub word_count: usize,
}

/// 书籍 AST DTO（大纲树的数据源）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BookAst {
    /// Studio outline grouping only; ast_to_book does not export it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub studio_volumes: Vec<StudioVolume>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub chapters: Vec<ChapterDto>,
    #[serde(default)]
    pub total_blocks: usize,
    #[serde(default)]
    pub word_count: usize,
    /// 源类型：`txt` / `markdown` / `epub` / `edited`。
    #[serde(default)]
    pub source_kind: String,
    /// 源编码标签（EPUB 为 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_encoding: Option<String>,
    /// 编码置信度 0..1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding_confidence: Option<f32>,
    // ==== 扩展元数据（EPUB OPF / 版权页的单一数据源）====
    /// 内容简介（`dc:description`，兼作封底文案）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_index: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioVolume {
    pub id: String,
    pub name: String,
    pub chapter_ids: Vec<String>,
}

/// 构建选项（前端「风格选择 / 生成」步骤的入参）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOptions {
    /// Presence always means trial mode, even when the editable amount is invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio_sample: Option<StudioSampleOptions>,
    /// Opt-in Studio volume entries in EPUB navigation only.
    #[serde(default)]
    pub epub_volume_toc: bool,
    /// Optional whole-book note section in PDF, only with local Typst.
    #[serde(default)]
    pub pdf_book_endnotes: bool,
    #[serde(default)]
    pub local_quality: bool,
    /// 排版预设：simple / literary / business / classic。
    #[serde(default = "default_preset")]
    pub preset: String,
    /// 内容品类：novel / textbook / poetry / academic / children（叠加品类模板包）。
    #[serde(default)]
    pub category: String,
    /// 精排模板 id（40 套内置模板之一）；为空或未设置时使用品类默认模板包。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// 输出格式：`epub` / `pdf` 子集。
    #[serde(default = "default_formats")]
    pub formats: Vec<String>,
    #[serde(default)]
    pub base_font_size: Option<u16>,
    #[serde(default)]
    pub vertical: bool,
    #[serde(default = "default_true")]
    pub enable_ruby: bool,
    #[serde(default)]
    pub enable_bilingual: bool,
    /// 封面配色索引 0..=5。
    #[serde(default)]
    pub palette: usize,
    /// 美术指导题材提示（仙侠 / 言情 / 悬疑 / 诗词 / 商务）。
    #[serde(default)]
    pub art_direction: Option<String>,
    /// 成本档位 L0 / L1 / L2。
    #[serde(default = "default_tier")]
    pub cost_tier: String,
    #[serde(default)]
    pub commercial: bool,
    #[serde(default)]
    pub allow_noncommercial: bool,
    #[serde(default = "default_true")]
    pub emit_artwork: bool,
    /// 输出目录。
    #[serde(default = "default_out")]
    pub out_dir: String,
    /// 是否生成标准版权页（需填写出版社 / ISBN 等扩展元数据）。
    #[serde(default)]
    pub colophon: bool,
    /// 是否生成扉页；缺省沿用品类模板的默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_page: Option<bool>,
    /// 发行渠道预设：kdp / apple-books / wechat-read / jd-read / dangdang / publisher。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// 试读样章：仅导出前 N 章并追加试读尾页；`None` 为完整导出。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_chapters: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioSampleMode { Chapters, Percent }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudioSampleOptions {
    pub mode: StudioSampleMode,
    pub amount: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_url: Option<String>,
    /// Explicitly public text for the trial only; never inherited from the master synopsis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_synopsis: Option<String>,
}

struct ExplicitStudioSample {
    options: abf_pipeline::SampleOptions,
    public_synopsis: Option<String>,
}

fn project_public_trial_metadata(source: &BookMeta, synopsis: Option<String>) -> BookMeta {
    BookMeta {
        title: source.title.clone(),
        author: source.author.clone(),
        language: source.language.clone(),
        rights: source.rights.clone(),
        description: synopsis,
        ..Default::default()
    }
}

impl ExplicitStudioSample {
    fn apply_metadata(&self, req: &mut BuildRequest) -> Result<(), String> {
        req.book.meta = project_public_trial_metadata(&req.book.meta, self.public_synopsis.clone());
        if let Some(channel) = req.channel {
            if let Some(issue) = abf_export::check_channel(&req.book, channel).into_iter()
                .find(|item| item.field != "chapters" && item.severity == abf_export::IssueSeverity::Error)
            {
                return Err(format!("Trial cannot satisfy the offline channel with public metadata: {}", issue.message));
            }
        }
        Ok(())
    }
}

impl BuildOptions {
    fn explicit_sample(&self) -> Result<Option<ExplicitStudioSample>, String> {
        let Some(sample) = self.studio_sample.as_ref() else { return Ok(None); };
        if self.sample_chapters.is_some() {
            return Err("Choose one sample limit; legacy chapters and explicit sample mode cannot be combined.".into());
        }
        let raw = sample.amount.as_str();
        if raw.is_empty() || raw.len() > 8 || !raw.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Sample export stopped: enter a valid whole-number limit.".into());
        }
        let count: usize = raw.parse().map_err(|_| "Invalid sample limit.")?;
        let limit = match sample.mode {
            StudioSampleMode::Chapters if count > 0 => abf_pipeline::SampleLimit::Chapters(count),
            StudioSampleMode::Percent if (1..=99).contains(&count) => abf_pipeline::SampleLimit::Percent(count as u8),
            _ => return Err("Sample export stopped: use at least one chapter or 1–99 percent.".into()),
        };
        let purchase_url = sample.purchase_url.as_ref().filter(|s| !s.trim().is_empty()).cloned();
        if purchase_url.as_ref().is_some_and(|url| url.len() > 2048) {
            return Err("Sample purchase URL exceeds 2048 bytes.".into());
        }
        let public_synopsis = match sample.public_synopsis.as_deref() {
            Some(raw) => {
                if raw.len() > 2400 || raw.chars().count() > 800
                    || raw.chars().any(|c| c.is_control() || (c as u32 & 0xffff) >= 0xfffe
                        || matches!(c, '<' | '>' | '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
                {
                    return Err("Public trial synopsis must be plain text, at most 800 characters and 2400 UTF-8 bytes.".into());
                }
                let clean = raw.trim();
                (!clean.is_empty()).then(|| clean.to_owned())
            }
            None => None,
        };
        if self.channel.as_deref().is_some_and(|c| abf_export::Channel::parse(c).is_none()) {
            return Err("Unknown offline channel for this trial; choose a supported channel or the default.".into());
        }
        Ok(Some(ExplicitStudioSample {
            options: abf_pipeline::SampleOptions { limit, purchase_url, author_bio: None }, public_synopsis,
        }))
    }
}

fn default_preset() -> String {
    "simple".into()
}
fn default_formats() -> Vec<String> {
    vec!["epub".into()]
}
fn default_true() -> bool {
    true
}
fn default_tier() -> String {
    "L0".into()
}
fn default_out() -> String {
    "AutoBookForge".into()
}

/// 用户的产出根目录：优先「文档」，不存在时退回用户主目录。
fn user_output_base() -> Option<std::path::PathBuf> {
    let home = std::path::PathBuf::from(
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?,
    );
    let docs = home.join("Documents");
    Some(if docs.is_dir() { docs } else { home })
}

/// 输出目录解析：绝对路径原样使用；相对路径以用户产出根目录为基准
/// （桌面端的当前工作目录随启动方式变化，不能作为落盘基准）。
fn resolve_out_dir(out_dir: &str) -> std::path::PathBuf {
    let p = std::path::PathBuf::from(out_dir);
    if p.is_absolute() {
        return p;
    }
    user_output_base()
        .map(|base| base.join(&p))
        .unwrap_or(p)
}

fn default_lang() -> String {
    "zh-CN".into()
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            studio_sample: None,
            epub_volume_toc: false,
            pdf_book_endnotes: false,
            local_quality: false,
            preset: default_preset(),
            category: Category::default().id().to_string(),
            formats: default_formats(),
            base_font_size: None,
            vertical: false,
            enable_ruby: true,
            enable_bilingual: false,
            palette: 0,
            art_direction: None,
            cost_tier: default_tier(),
            commercial: false,
            allow_noncommercial: false,
            emit_artwork: true,
            out_dir: default_out(),
            colophon: false,
            title_page: None,
            template: None,
            channel: None,
            sample_chapters: None,
        }
    }
}

/// 构建报告 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildReportDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_copy_id: Option<u32>,
    pub book_title: String,
    pub chapters: usize,
    pub blocks: usize,
    pub cache_hit: bool,
    pub changed_chapters: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub artworks: Vec<String>,
    pub cost_tier: String,
    pub estimated_cost_micros: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epub: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<String>,
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_quality: Option<LocalQualityDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalQualityDto {
    pub workflow_version: String,
    pub bounded_skips: usize,
    pub normalization_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<LocalReviewDto>,
    pub preflight_warning_count: usize,
    pub designed_chapters: usize,
    pub epub_editorial: bool,
    pub pdf_standard_layout: bool,
    pub audit_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalReviewDto {
    pub total: usize,
    pub scanned_blocks: usize,
    pub non_paragraph: usize,
    pub source_protection: usize,
    pub structured_or_ambiguous: usize,
    pub budget: usize,
    pub coverage_limited: bool,
    pub items_truncated: bool,
}

impl From<BuildReport> for BuildReportDto {
    fn from(r: BuildReport) -> Self {
        Self {
            trial_copy_id: None,
            book_title: r.book_title,
            chapters: r.chapters,
            blocks: r.blocks,
            cache_hit: r.cache_hit,
            changed_chapters: r.changed_chapters,
            cover: r.cover.map(|p| p.display().to_string()),
            artworks: r.artworks.into_iter().map(|p| p.display().to_string()).collect(),
            cost_tier: r.cost_tier,
            estimated_cost_micros: r.estimated_cost_micros,
            epub: r.epub.map(|p| p.display().to_string()),
            pdf: r.pdf.map(|p| p.display().to_string()),
            elapsed_ms: r.elapsed_ms.min(u64::MAX as u128) as u64,
            output_dir: Some(r.output_dir.display().to_string()),
            local_quality: r.local_quality.map(|audit| LocalQualityDto {
                workflow_version: audit.version.into(),
                bounded_skips: audit.mechanical.skipped_at_limit,
                normalization_count: audit.mechanical.changes.len(),
                review: Some(LocalReviewDto {
                    total: audit.review.total,
                    scanned_blocks: audit.review.scanned_blocks,
                    non_paragraph: audit.review.skipped.non_paragraph,
                    source_protection: audit.review.skipped.source_protection,
                    structured_or_ambiguous: audit.review.skipped.structured_or_ambiguous,
                    budget: audit.review.skipped.budget,
                    coverage_limited: audit.review.coverage_limited,
                    items_truncated: audit.review.items_truncated,
                }),
                preflight_warning_count: audit.preflight_warning_count,
                designed_chapters: audit.presentation.chapters.len(),
                epub_editorial: audit.presentation.epub_editorial,
                pdf_standard_layout: audit.presentation.pdf_standard_layout,
                audit_path: r.quality_audit.map(|p| p.display().to_string()),
            }),
        }
    }
}

// ============================================================================
// AST <-> IR 转换
// ============================================================================

fn block_kind_str(kind: &BlockKind) -> (&'static str, Option<u8>) {
    match kind {
        BlockKind::Heading { level } => ("heading", Some(*level)),
        BlockKind::Paragraph => ("paragraph", None),
        BlockKind::Quote => ("quote", None),
        BlockKind::Separator => ("separator", None),
        BlockKind::Verse => ("verse", None),
        BlockKind::Dialogue => ("dialogue", None),
        BlockKind::StageDirection => ("stage_direction", None),
        BlockKind::Exercise => ("exercise", None),
        BlockKind::KnowledgeBox => ("knowledge", None),
        BlockKind::Sidebar => ("sidebar", None),
    }
}

fn block_dto(block: &Block) -> BlockDto {
    let (kind, level) = block_kind_str(&block.kind);
    BlockDto {
        kind: kind.into(),
        level,
        text: block.text.clone(),
        translation: block.translation.clone(),
    }
}

fn book_to_ast(book: &Book, source_kind: &str, enc: Option<String>, conf: Option<f32>) -> BookAst {
    let chapters = book
        .chapters
        .iter()
        .map(|ch| ChapterDto {
            id: ch.id.clone(),
            title: ch.title.clone(),
            blocks: ch.blocks.iter().map(block_dto).collect(),
            word_count: ch.word_count(),
        })
        .collect();
    BookAst {
        title: book.meta.title.clone(),
        author: book.meta.author.clone(),
        language: book.meta.language.clone(),
        chapters,
        total_blocks: book.total_blocks(),
        word_count: book.word_count(),
        studio_volumes: Vec::new(),
        source_kind: source_kind.into(),
        source_encoding: enc,
        encoding_confidence: conf,
        description: book.meta.description.clone(),
        subtitle: book.meta.subtitle.clone(),
        publisher: book.meta.publisher.clone(),
        isbn: book.meta.isbn.clone(),
        publish_date: book.meta.publish_date.clone(),
        rights: book.meta.rights.clone(),
        subject: book.meta.subject.clone(),
        series_name: book.meta.series_name.clone(),
        series_index: book.meta.series_index.clone(),
    }
}

fn block_from_dto(dto: &BlockDto) -> Block {
    let mut b = match dto.kind.as_str() {
        "heading" => Block::heading(dto.level.unwrap_or(1), dto.text.clone()),
        "quote" => {
            let mut q = Block::paragraph(dto.text.clone());
            q.kind = BlockKind::Quote;
            q
        }
        "separator" => {
            let mut s = Block::paragraph(dto.text.clone());
            s.kind = BlockKind::Separator;
            s
        }
        "verse" => Block::verse(dto.text.lines()),
        "dialogue" => Block::dialogue(dto.text.clone()),
        "stage_direction" => Block::stage_direction(dto.text.clone()),
        "exercise" => Block::exercise(dto.text.clone()),
        "knowledge" => Block::knowledge(dto.text.clone()),
        "sidebar" => Block::sidebar(dto.text.clone()),
        _ => Block::paragraph(dto.text.clone()),
    };
    if let Some(t) = &dto.translation {
        b = b.with_translation(t.clone());
    }
    b
}

/// 把（可能被 Studio 编辑过的）AST 还原为内部 Book IR。
pub fn ast_to_book(ast: &BookAst) -> Book {
    let mut book = Book::new(BookMeta {
        title: if ast.title.trim().is_empty() {
            "未命名".into()
        } else {
            ast.title.clone()
        },
        author: ast.author.clone().filter(|s| !s.trim().is_empty()),
        language: ast.language.clone().or_else(|| Some(default_lang())),
        description: ast.description.clone(),
        subtitle: ast.subtitle.clone(),
        publisher: ast.publisher.clone(),
        isbn: ast.isbn.clone(),
        publish_date: ast.publish_date.clone(),
        rights: ast.rights.clone(),
        subject: ast.subject.clone(),
        series_name: ast.series_name.clone(),
        series_index: ast.series_index.clone(),
    });
    for ch in &ast.chapters {
        let mut chapter = Chapter::new(ch.id.clone(), ch.title.clone());
        for b in &ch.blocks {
            chapter.push(block_from_dto(b));
        }
        book.push(chapter);
    }
    book
}

// ============================================================================
// 服务：摄取 / 构建
// ============================================================================

pub use abf_layout::print_proof::{PrintSpec, PrintSpread};
pub use abf_skills::{PlaygroundReport, PlaygroundRequest};

/// Run the offline sandbox. This neither invokes a model nor applies an overlay.
pub fn skill_playground(request: &PlaygroundRequest) -> Result<PlaygroundReport, String> {
    abf_skills::SkillEngine::with_builtins()
        .playground(request)
        .map_err(|error| error.to_string())
}

/// Millimetre-based print guide geometry for the layout workstation.
pub fn print_proof(spec: &PrintSpec, index: u32) -> Result<PrintSpread, String> {
    spec.spread(index).map_err(|error| error.to_string())
}

fn source_kind_str(kind: abf_ingest::SourceKind) -> &'static str {
    match kind {
        abf_ingest::SourceKind::Txt => "txt",
        abf_ingest::SourceKind::Markdown => "markdown",
        abf_ingest::SourceKind::Epub => "epub",
    }
}

/// 摄取一个文件为可编辑 AST。
pub fn ingest_book(path: &str) -> Result<BookAst, String> {
    let out = ingest(path).map_err(|e| e.to_string())?;
    let enc = out.encoding.as_ref().map(|g| g.label.to_string());
    let conf = out.encoding.as_ref().map(|g| g.confidence);
    Ok(book_to_ast(&out.book, source_kind_str(out.source), enc, conf))
}

/// 内置示例书稿：随 Studio 编译进二进制，离线即可导入体验。
struct Sample {
    id: &'static str,
    text: &'static str,
    meta: fn() -> BookMeta,
}

const SAMPLES: &[Sample] = &[
    Sample {
        id: "shanhai",
        text: include_str!("../../../samples/shanhai-yiwenlu.txt"),
        meta: || BookMeta {
            title: "山海异闻录".into(),
            author: Some("青梧".into()),
            language: Some("zh-CN".into()),
            description: Some(
                "少年背着行囊走进常年云雾不散的山海之间，循着一卷古图寻找镇压千年的异兽，却在山雨欲来之际撞破了族老守了一生的秘密。".into(),
            ),
            subject: Some("志怪 · 奇幻".into()),
            series_name: Some("山海异闻".into()),
            series_index: Some("1".into()),
            ..Default::default()
        },
    },
    Sample {
        id: "fanren",
        text: include_str!("../../../samples/fanren-xiaozhuan.txt"),
        meta: || BookMeta {
            title: "凡人小传".into(),
            author: Some("沈遇".into()),
            language: Some("zh-CN".into()),
            description: Some(
                "镇上唯一还在替人挑水的陈阿四，用两只木桶和一眼只有他找得到的山泉，在修志人的水费簿上留下了四个字。".into(),
            ),
            subject: Some("短篇 · 世情".into()),
            ..Default::default()
        },
    },
    Sample {
        id: "shici",
        text: include_str!("../../../samples/shanxing-xiaoji.txt"),
        meta: || BookMeta {
            title: "山行小集".into(),
            author: Some("临溪".into()),
            language: Some("zh-CN".into()),
            description: Some(
                "一位旅人在山路与灯下写下的短诗小集：山雨、夜泊、灯花，与一路的风声。".into(),
            ),
            subject: Some("诗集 · 原创示例".into()),
            ..Default::default()
        },
    },
    Sample {
        id: "kewen",
        text: include_str!("../../../samples/shanxing-jiangyi.txt"),
        meta: || BookMeta {
            title: "山行讲义".into(),
            author: Some("讲义编写组".into()),
            language: Some("zh-CN".into()),
            description: Some(
                "一页课堂讲义示例：知识点框、例题与习题、舞台指示与师生对白，演示教材与剧本语义块。".into(),
            ),
            subject: Some("教材 · 讲义示例".into()),
            ..Default::default()
        },
    },
];

/// 示例书稿目录项（供 Studio「样本书架」展示）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SampleInfo {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
}

/// 列出全部内置示例。
pub fn sample_catalog() -> Vec<SampleInfo> {
    SAMPLES
        .iter()
        .map(|s| SampleInfo {
            id: s.id.to_string(),
            title: (s.meta)().title,
            author: (s.meta)().author,
        })
        .collect()
}

/// 品类 / 模板目录项（供 Studio 选择器展示）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TemplateInfoDto {
    pub id: String,
    /// 模板家族 id（classic / academic / genre / practical）；品类目录为空串。
    #[serde(default)]
    pub family: String,
    /// 所属品类 id（novel / textbook / poetry / academic / children）。
    #[serde(default)]
    pub category: String,
    /// 名称（中文, English）。
    pub name: [String; 2],
    /// 版式说明（中文, English）。
    pub blurb: [String; 2],
    /// 字号比例。
    pub font_scale: f32,
    /// 是否默认生成扉页。
    pub title_page: bool,
    /// 是否默认竖排。
    #[serde(default)]
    pub vertical: bool,
}

/// 列出内置精排模板（40 套，按家族分组顺序）。
pub fn template_catalog() -> Vec<TemplateInfoDto> {
    TemplateDef::all()
        .iter()
        .map(|t| TemplateInfoDto {
            id: t.id.to_string(),
            family: t.family.id().to_string(),
            category: t.category.id().to_string(),
            name: [t.name.0.into(), t.name.1.into()],
            blurb: [t.blurb.0.into(), t.blurb.1.into()],
            font_scale: t.tokens.font_scale,
            title_page: t.title_page,
            vertical: t.vertical,
        })
        .collect()
}

/// 列出内置品类默认模板包（5 个品类，顺序即展示顺序）。
pub fn category_catalog() -> Vec<TemplateInfoDto> {
    Category::ALL
        .iter()
        .map(|c| {
            let bundle = c.bundle();
            let (zh, en) = c.name();
            let (blurb_zh, blurb_en) = c.blurb();
            TemplateInfoDto {
                id: c.id().to_string(),
                family: String::new(),
                category: c.id().to_string(),
                name: [zh.into(), en.into()],
                blurb: [blurb_zh.into(), blurb_en.into()],
                font_scale: bundle.tokens.font_scale,
                title_page: bundle.title_page,
                vertical: bundle.vertical,
            }
        })
        .collect()
}

/// 导入内置示例为可编辑 AST。
pub fn ingest_sample(id: &str) -> Result<BookAst, String> {
    let sample = SAMPLES
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("未知示例：{id}"))?;
    let (book, _) = abf_ingest::structure::reconstruct_with_meta(sample.text, (sample.meta)());
    Ok(book_to_ast(&book, "txt", Some("utf-8".into()), Some(1.0)))
}

fn parse_formats(formats: &[String]) -> Vec<abf_export::ExportFormat> {
    let mut v: Vec<abf_export::ExportFormat> = formats
        .iter()
        .map(|f| {
            if f.trim().eq_ignore_ascii_case("pdf") {
                abf_export::ExportFormat::Pdf
            } else {
                abf_export::ExportFormat::Epub
            }
        })
        .collect();
    if v.is_empty() {
        v.push(abf_export::ExportFormat::Epub);
    }
    v
}

fn pattern_from_str(s: &str) -> PatternKind {
    match s.trim().to_ascii_lowercase().as_str() {
        "shanshui" => PatternKind::ShanShui,
        "rough" => PatternKind::Rough,
        _ => PatternKind::Geo,
    }
}

fn make_request(book: Book, opts: &BuildOptions) -> BuildRequest {
    let language = book.meta.language.clone().filter(|v| !v.trim().is_empty()).unwrap_or_else(default_lang);
    BuildRequest {
        book,
        preset: opts.preset.clone(),
        base_font_size: opts.base_font_size,
        category: Category::parse(&opts.category).unwrap_or_default(),
        template: opts
            .template
            .clone()
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.trim().to_string()),
        title_page: opts.title_page,
        language,
        vertical: opts.vertical,
        enable_ruby: opts.enable_ruby,
        enable_bilingual: opts.enable_bilingual,
        formats: parse_formats(&opts.formats),
        out_dir: resolve_out_dir(&opts.out_dir),
        cache_dir: None,
        palette: opts.palette,
        cover_w: 1600,
        cover_h: 2560,
        pattern: pattern_from_str("geo"),
        art_direction: opts.art_direction.clone(),
        cost_tier: opts.cost_tier.clone(),
        commercial: opts.commercial,
        allow_noncommercial: opts.allow_noncommercial,
        emit_artwork: opts.emit_artwork,
        inject_typography: true,
        colophon: opts.colophon,
        channel: opts
            .channel
            .as_deref()
            .and_then(abf_export::Channel::parse),
        sample_chapters: opts.sample_chapters,
        citations: Vec::new(),
        source_encoding: None,
        chapters_ingested: 0,
        heading_policy: abf_ingest::HeadingPolicy::Legacy,
        section_navigation: false,
    }
}

/// 单文件构建（Quick Mode 生成步骤）。
pub fn build_from_input(input: &str, opts: &BuildOptions) -> Result<BuildReportDto, String> {
    let sample = opts.explicit_sample()?;
    let out = ingest(input).map_err(|e| e.to_string())?;
    let mut req = make_request(out.book, opts);
    req.source_encoding = out.encoding.as_ref().map(|g| g.label.to_string());
    req.chapters_ingested = 1;
    let result = match &sample {
        Some(sample) => {
            sample.apply_metadata(&mut req)?;
            abf_pipeline::build_book_with_studio_sample(&req, &Default::default(), opts.local_quality, &sample.options)
        }
        None => build_book(&req),
    };
    result.map(BuildReportDto::from).map_err(|e| e.to_string())
}

/// 从 Bookfile.toml 构建。
pub fn build_from_bookfile(path: &str, out_override: Option<String>) -> Result<BuildReportDto, String> {
    let p = std::path::PathBuf::from(path);
    if let Some(out) = out_override {
        // 覆写出目录：读取 Bookfile 后改写给 build_book 的语义由管线决定；
        // 这里仅当未指定时使用 Bookfile 相对目录。
        let _ = out;
    }
    pipe_build_from_bookfile(&p)
        .map(BuildReportDto::from)
        .map_err(|e| e.to_string())
}

/// 从（编辑后的）AST 构建 —— Studio Mode 的「重新生成」。
pub fn build_from_ast(ast: &BookAst, opts: &BuildOptions) -> Result<BuildReportDto, String> {
    let sample = opts.explicit_sample()?;
    // The native entry point must enforce the same gate as the Studio UI before
    // the pipeline can create an output directory or write an artifact.
    let checked = preflight(ast, opts);
    if let Some(blocker) = checked
        .checks
        .iter()
        .find(|check| matches!(&check.severity, Severity::Error))
    {
        return Err(format!(
            "未通过预检 [{}]：{} — {}",
            blocker.id, blocker.label, blocker.detail
        ));
    }
    let book = ast_to_book(ast);
    let mut req = make_request(book, opts);
    let volumes = if opts.epub_volume_toc {
        ast.studio_volumes.iter().map(|v| abf_export::EpubVolume {
            id: v.id.clone(), name: v.name.clone(), chapter_ids: v.chapter_ids.clone(),
        }).collect::<Vec<_>>()
    } else { Vec::new() };
    let presentation = abf_pipeline::BuildPresentation {
        epub_volumes: &volumes,
        pdf_annotations: if opts.pdf_book_endnotes { abf_export::AnnotationPlacement::BookEndnotes }
            else { abf_export::AnnotationPlacement::ChapterNotes },
    };
    let result = match &sample {
        Some(sample) => {
            sample.apply_metadata(&mut req)?;
            abf_pipeline::build_book_with_studio_sample(&req, &presentation, opts.local_quality, &sample.options)
        }
        None if opts.local_quality => abf_pipeline::build_book_with_local_quality(&req, &presentation),
        None => abf_pipeline::build_book_with_presentation(&req, &presentation),
    };
    result.map(BuildReportDto::from).map_err(|e| e.to_string())
}

// ============================================================================
// 服务：资产 / 视觉 / 预览
// ============================================================================

/// 单个槽位的路由计划 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotPlanDto {
    pub slot: String,
    pub mode: String,
    pub est_cost_micros: u64,
}

/// 博物馆藏品 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuseumItemDto {
    pub id: String,
    pub title: String,
    pub provider: String,
    pub license: String,
    pub tags: Vec<String>,
}

/// 35 字族登记摘要 DTO（供 Studio Assets 视图渲染）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontFamilyDto {
    pub number: u32,
    pub id: String,
    pub family: String,
    pub chinese_name: Option<String>,
    pub group: String,
    pub plan: String,
    pub state: String,
    pub license: Option<String>,
}

/// 13 官方开源资产源 DTO（PRD §5.1–5.2）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfficialAssetSourceDto {
    pub id: String,
    pub name: String,
    pub group: String,
    pub url: String,
    pub license: String,
    pub commercial_ok: bool,
    pub delivery: String,
    pub description: String,
}

/// 资产路由报告 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetsReportDto {
    pub tier: String,
    pub notes: String,
    pub total_cost_micros: u64,
    pub plans: Vec<SlotPlanDto>,
    /// 可用（许可安全）开源资产数。
    pub allowed: usize,
    /// 被 CC BY-NC 红线隔离的资产数。
    pub isolated: usize,
    /// 被隔离资产 id 清单。
    pub isolated_ids: Vec<String>,
    pub museum: Vec<MuseumItemDto>,
    pub curated_count: usize,
    /// PRD §5.3 全部 35 字族状态（向后兼容默认空）。
    #[serde(default)]
    pub fonts: Vec<FontFamilyDto>,
    /// PRD §5.1–5.2 全部 13 官方开源资产源（向后兼容默认空）。
    #[serde(default)]
    pub official_sources: Vec<OfficialAssetSourceDto>,
    /// 个人/团队跨项目素材库条目数（向后兼容默认 0）。
    #[serde(default)]
    pub library_count: usize,
}

fn mode_str(m: abf_assets::routing::GenerationMode) -> &'static str {
    use abf_assets::routing::GenerationMode::*;
    match m {
        Procedural => "procedural",
        Curated => "curated",
        AiGenerated => "ai",
    }
}

/// 检视三级视觉成本路由 + 许可红线 + 博物馆 CC0 精选。
pub fn plan_assets(tier: &str, chapter_count: usize, commercial: bool) -> Result<AssetsReportDto, String> {
    let t = CostTier::parse(tier).unwrap_or(CostTier::L0);
    let req = RouteRequest {
        tier: t,
        chapter_count: chapter_count.max(1),
        commercial,
        allow_noncommercial: false,
    };
    let route = route_plan(&req);
    let plans = route
        .plans
        .iter()
        .map(|p| SlotPlanDto {
            slot: p.slot.label().into(),
            mode: mode_str(p.mode).into(),
            est_cost_micros: p.est_cost_micros,
        })
        .collect();

    let cat = GenreCatalog::curated();
    let policy = if commercial {
        LicensePolicy::commercial()
    } else {
        LicensePolicy {
            allow_noncommercial: true,
            require_attribution: true,
        }
    };
    let (allowed, isolated) = policy.partition(cat.all());
    let isolated_ids = isolated.iter().map(|a| a.id.clone()).collect();

    let prov = StaticMuseumProvider::new();
    let museum = prov
        .search("", 100)
        .iter()
        .map(|m| MuseumItemDto {
            id: m.id.clone(),
            title: m.title.clone(),
            provider: m.provider.clone(),
            license: m.license.label().to_string(),
            tags: m.tags.clone(),
        })
        .collect();
    let curated = CuratedIndex::curated();

    let fonts = {
        const CATALOG_JSON: &str = include_str!("../../../tools/font-registry/catalog.json");
        let manifest_path = std::path::Path::new("assets/fonts/staged-manifest.json");
        let root = std::path::Path::new("assets/fonts");
        match (
            abf_assets::FontCatalog::from_json(CATALOG_JSON),
            abf_assets::StagedFontManifest::load(manifest_path),
        ) {
            (Ok(catalog), Ok(manifest)) => {
                abf_assets::inspect_font_registry(&catalog, &manifest, root)
                    .into_iter()
                    .map(|s| FontFamilyDto {
                        number: s.number,
                        id: s.id,
                        family: s.family,
                        chinese_name: s.chinese_name,
                        group: s.group,
                        plan: match s.plan {
                            abf_assets::FontPlanMode::Builtin => "builtin".into(),
                            abf_assets::FontPlanMode::Sync => "sync".into(),
                        },
                        state: match s.state {
                            abf_assets::FontStageState::Verified => "verified".into(),
                            abf_assets::FontStageState::MissingFiles => "missing_files".into(),
                            abf_assets::FontStageState::ChecksumMismatch => "checksum_mismatch".into(),
                            abf_assets::FontStageState::NotStaged => "not_staged".into(),
                        },
                        license: s.license,
                    })
                    .collect()
            }
            (Ok(catalog), Err(_)) => catalog
                .fonts
                .into_iter()
                .map(|f| FontFamilyDto {
                    number: f.number,
                    id: f.id,
                    family: f.family,
                    chinese_name: f.chinese_name,
                    group: f.group,
                    plan: match f.plan {
                        abf_assets::FontPlanMode::Builtin => "builtin".into(),
                        abf_assets::FontPlanMode::Sync => "sync".into(),
                    },
                    state: "not_staged".into(),
                    license: None,
                })
                .collect(),
            _ => Vec::new(),
        }
    };

    let official_sources = abf_assets::official_asset_sources()
        .iter()
        .map(|s| OfficialAssetSourceDto {
            id: s.id.into(),
            name: s.name.into(),
            group: match s.group {
                abf_assets::AssetSourceGroup::PatternAndProcedural => "pattern_procedural".into(),
                abf_assets::AssetSourceGroup::IllustrationAndMuseum => "illustration_museum".into(),
            },
            url: s.url.into(),
            license: s.license_label.into(),
            commercial_ok: s.commercial_ok(),
            delivery: match s.delivery {
                abf_assets::AssetDeliveryMode::Builtin => "builtin".into(),
                abf_assets::AssetDeliveryMode::RegistrySync => "registry_sync".into(),
            },
            description: s.description.into(),
        })
        .collect();

    let library_count = abf_assets::PersonalAssetLibrary::load(
        &abf_assets::PersonalAssetLibrary::default_path(),
    )
    .map(|l| l.list().len())
    .unwrap_or(0);

    Ok(AssetsReportDto {
        tier: route.tier.as_str().into(),
        notes: route.notes,
        total_cost_micros: route.total_cost_micros,
        plans,
        allowed: allowed.len(),
        isolated: isolated.len(),
        isolated_ids,
        museum,
        curated_count: curated.all().len(),
        fonts,
        official_sources,
        library_count,
    })
}

/// 视觉样式表摘要 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleSheetDto {
    pub name: String,
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub display_family: String,
    pub body_family: String,
    pub motif: String,
    pub line_weight: f32,
    pub density: f32,
}

fn motif_str(m: abf_visual::Motif) -> &'static str {
    use abf_visual::Motif::*;
    match m {
        Geometric => "geometric",
        Floral => "floral",
        Landscape => "landscape",
        Botanical => "botanical",
        Minimal => "minimal",
    }
}

fn sheet_dto(s: &VisualStyleSheet) -> StyleSheetDto {
    StyleSheetDto {
        name: s.name.clone(),
        background: s.background().to_string(),
        foreground: s.foreground().to_string(),
        accent: s.accent().to_string(),
        display_family: s.typography.display_family.clone(),
        body_family: s.typography.body_family.clone(),
        motif: motif_str(s.motif).into(),
        line_weight: s.line_weight,
        density: s.density,
    }
}

/// 视觉预览 DTO：美术指导摘要 + 封面 / 卷首 SVG 字符串。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualPreviewDto {
    pub sheet: StyleSheetDto,
    pub cover_svg: String,
    pub volume_opening_svg: String,
    pub chapter_banner_svg: String,
}

/// 生成封面 + 卷首 + 章头 SVG（供「封面成品」页与预览器引用）。
pub fn visual_preview(title: &str, genre: Option<String>, palette: usize) -> VisualPreviewDto {
    let brief = ArtBrief {
        title: title.to_string(),
        author: None,
        genre,
        palette_index: palette,
    };
    let sheet = style_sheet(&brief);
    let cover = render_cover(
        &BookMeta {
            title: title.to_string(),
            author: None,
            language: Some(default_lang()),
            ..Default::default()
        },
        &CoverOptions {
            width: 1600,
            height: 2560,
            palette: CoverPalette::from_index(palette),
            pattern: PatternKind::Geo,
            title_wrap: 7,
        },
    );
    let titles = vec!["第一章".to_string()];
    let art = abf_visual::render_book_artwork(&sheet, None, None, &titles);
    VisualPreviewDto {
        sheet: sheet_dto(&sheet),
        cover_svg: cover,
        volume_opening_svg: art.volume_opening,
        chapter_banner_svg: art.banners.first().cloned().unwrap_or_default(),
    }
}

fn preview_styles(opts: &BuildOptions, bundle: &abf_layout::TemplateBundle)
    -> Result<(LayoutSettings, abf_layout::CompiledStyles), String>
{
    let mut tokens = DesignTokens::from_preset(&opts.preset);
    if let Some(bs) = opts.base_font_size {
        tokens.base_font_size = bs;
    }
    let tokens = tokens.with_overrides(&bundle.tokens);
    let settings = LayoutSettings {
        vertical: opts.vertical || bundle.vertical,
        enable_ruby: opts.enable_ruby,
        enable_bilingual: opts.enable_bilingual,
    };
    let compiled = StyleCompiler
        .compile_with(&tokens, &settings, bundle)
        .map_err(|e| format!("{e:?}"))?;
    Ok((settings, compiled))
}

/// 渲染与导出同源的 Reflowable HTML（预览器若用 iframe 可注入）。
pub fn render_preview_html(ast: &BookAst, opts: &BuildOptions) -> Result<String, String> {
    let book = ast_to_book(ast);
    let bundle = resolve_bundle(opts.template.as_deref(), Category::parse(&opts.category).unwrap_or_default());
    let (settings, compiled) = preview_styles(opts, &bundle)?;
    Ok(render_print_html_with(
        &book,
        &compiled.css,
        &settings,
        &compiled.body_class,
        book.meta.language.as_deref().unwrap_or("zh-CN"),
        opts.title_page.unwrap_or(bundle.title_page),
    ))
}

/// The EPUB copyright-page renderer with export styles embedded for a sandboxed preview.
pub fn render_colophon_preview(ast: &BookAst, opts: &BuildOptions) -> Result<Option<String>, String> {
    let book = ast_to_book(ast);
    let lang = book.meta.language.as_deref().unwrap_or("zh-CN");
    let Some(document) = abf_export::render_colophon(&book, lang) else { return Ok(None); };
    let bundle = resolve_bundle(opts.template.as_deref(), Category::parse(&opts.category).unwrap_or_default());
    let (_, compiled) = preview_styles(opts, &bundle)?;
    let inline = format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"/><style>{}</style>",
        compiled.css
    );
    Ok(Some(document.content.replace("<link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>", &inline)))
}

#[cfg(test)]
#[test]
fn colophon_preview_reuses_escaped_export_page_and_blocks_external_resources() {
    let mut metadata = BookAst { title: "Example".into(), ..Default::default() };
    assert!(render_colophon_preview(&metadata, &BuildOptions::default()).unwrap().is_none());
    metadata.rights = Some("<script>sample</script>".into());
    metadata.language = Some("en-GB".into());
    let html = render_colophon_preview(&metadata, &BuildOptions::default()).unwrap().unwrap();
    assert!(html.contains("xml:lang=\"en-GB\""));
    assert!(html.contains("&lt;script&gt;sample&lt;/script&gt;"));
    assert!(html.contains("Content-Security-Policy"));
    assert!(html.contains(".abf-colophon-rights"));
    assert!(!html.contains("href=\"../style.css\""));
}

/// 无障碍合规报告（EAA / WCAG 2.1）与可归档 Markdown。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A11yReportDto {
    pub report: abf_export::A11yReport,
    pub markdown: String,
}

/// 生成无障碍合规报告（与构建同源的令牌：预设 → 字号 → 模板/品类覆盖）。
pub fn a11y_report(ast: &BookAst, opts: &BuildOptions) -> A11yReportDto {
    let book = ast_to_book(ast);
    let bundle = resolve_bundle(opts.template.as_deref(), Category::parse(&opts.category).unwrap_or_default());
    let mut tokens = DesignTokens::from_preset(&opts.preset);
    if let Some(bs) = opts.base_font_size {
        tokens.base_font_size = bs;
    }
    let tokens = tokens.with_overrides(&bundle.tokens);
    let lang = book.meta.language.clone().unwrap_or_else(|| "zh-CN".into());
    let report = abf_export::accessibility_report(&book, &tokens, &lang);
    let markdown = abf_export::render_a11y_markdown(&book.meta.title, &report);
    A11yReportDto { report, markdown }
}

/// 生成审阅交付包（自包含 HTML）：运行精校得到批注并映射到块坐标后渲染。
pub fn export_review_package(ast: &BookAst, opts: &editing::ProofreadOptionsDto) -> String {    let dto = editing::run_proofread(ast, opts);
    let book = ast_to_book(ast);
    let notes: Vec<abf_export::ReviewNote> = dto
        .patches
        .iter()
        .map(|p| abf_export::ReviewNote {
            chapter_index: p.chapter_index,
            block_index: p.block_index,
            original: p.original.clone(),
            replacement: p.replacement.clone(),
            reason: p.reason.clone(),
            level: p.level.clone(),
        })
        .collect();
    let lang = book.meta.language.clone().unwrap_or_else(|| "zh-CN".into());
    abf_export::render_review_package(&book, &notes, &lang)
}

/// Compare two intentionally selected drafts without writing to either manuscript.
pub fn project_semantic_diff(before: &BookAst, after: &BookAst) -> Result<BookSemanticDiff, String> {
    abf_bi::compare_book_versions(&ast_to_book(before), &ast_to_book(after))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[test]
fn studio_semantic_diff_lifts_metadata_and_chapter_changes_from_selected_asts() {
    let before = BookAst {
        title: "Before".into(),
        chapters: vec![ChapterDto {
            id: "stable".into(), title: "Old title".into(), word_count: 3,
            blocks: vec![BlockDto { kind: "paragraph".into(), level: None, text: "old".into(), translation: None }],
        }],
        ..Default::default()
    };
    let mut after = before.clone();
    after.title = "After".into();
    after.chapters[0].title = "New title".into();
    after.chapters[0].blocks[0].text = "new".into();
    let report = project_semantic_diff(&before, &after).unwrap();
    assert!(report.metadata.iter().any(|change| change.field == "title"));
    assert_eq!(report.chapters[0].id, "stable");
    assert!(report.chapters[0].renamed);
    assert_eq!(report.chapters[0].blocks[0].before.as_ref().unwrap().excerpt, "old");
    assert_eq!(report.chapters[0].blocks[0].after.as_ref().unwrap().excerpt, "new");
    assert!(report.ambiguous_chapters.is_empty());
    assert_eq!(before.chapters[0].title, "Old title");
}

/// Local internal dossier only; never writes, certifies, or performs hardware checks.
pub fn internal_quality_review(input_json: &str) -> Result<QualityDossier, String> {
    if input_json.len() > 2 * 1024 * 1024 {
        return Err("internal quality evidence input exceeds 2 MiB".into());
    }
    let input: abf_preflight::QualityReviewInput = serde_json::from_str(input_json)
        .map_err(|error| format!("invalid internal evidence JSON: {error}"))?;
    abf_preflight::evaluate_quality_review(&input).map_err(|error| error.to_string())
}

#[cfg(test)]
#[test]
fn internal_quality_review_uses_canonical_schema_and_reports_missing_evidence() {
    let fixture = serde_json::json!({
        "subject": {
            "kind":"template", "item_id":"fixture-template", "item_revision":"1",
            "sample_id":"fixture-document", "sample_revision":"1"
        },
        "submitted_by": "test-author",
        "reader_targets": [{"reader_id":"kindle","version":"test","platform":"synthetic","workflow":"converted_epub"}],
        "required_features": ["epub3"]
    });
    let dossier = internal_quality_review(&fixture.to_string()).unwrap();
    assert_eq!(dossier.readiness, abf_preflight::InternalReviewReadiness::PendingEvidence);
    assert!(dossier.scope.contains("No certification"));
    assert!(!dossier.criteria.is_empty());
    let mut invalid = fixture;
    invalid["invented_badge"] = serde_json::json!(true);
    assert!(internal_quality_review(&invalid.to_string()).is_err());
    assert!(internal_quality_review(&" ".repeat(2 * 1024 * 1024 + 1)).is_err());
}

/// 书稿体检 BI 报告（确定性统计 + 非侵入式结构建议）。
pub fn book_bi(ast: &BookAst) -> abf_bi::BookBiReport {
    let book = ast_to_book(ast);
    abf_bi::analyze(&book)
}

// ============================================================================
// 服务：结构编辑（PRD #08）—— 章节重排 / 合并 / 拆分 / 重命名
// ============================================================================

/// Single row of a previously reviewed batch of outline-only chapter title edits.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChapterRenameEntry {
    pub chapter_id: String,
    pub expected_title: String,
    pub title: String,
}

/// 结构编辑操作。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StructureOp {
    /// 把 `from` 章移动到 `to` 位置（0 基索引）。
    Move { from: usize, to: usize },
    /// Atomically reorder the entire outline by stable chapter IDs.
    Reorder { chapter_ids: Vec<String> },
    /// 把 `index + 1` 章并入 `index` 章（保留前者标题，块追加在后）。
    Merge { index: usize },
    /// 在 `at_block`（1..blocks.len()）处把 `index` 章拆为两章（后半章标题加「（续）」）。
    Split { index: usize, at_block: usize },
    /// 重命名 `index` 章。
    Rename { index: usize, title: String },
    RenameBatch { entries: Vec<ChapterRenameEntry> },
}

#[cfg(test)]
#[test]
fn outline_batch_rename_checks_all_entries_before_changing_titles_by_stable_id() {
    let original = BookAst {
        chapters: ["a", "b", "c"].into_iter().map(|id| ChapterDto {
            id: id.into(), title: format!("Title {id}"),
            blocks: vec![BlockDto { kind: "heading".into(), level: Some(2), text: format!("Body {id}"), translation: None }],
            word_count: 6,
        }).collect(),
        studio_volumes: vec![StudioVolume { id: "vol-1".into(), name: "Original grouping".into(), chapter_ids: vec!["a".into(), "c".into()] }],
        ..Default::default()
    };
    let one = |id: &str, title: &str| ChapterRenameEntry { chapter_id: id.into(), expected_title: format!("Title {id}"), title: title.into() };
    let rename = |entries: Vec<_>| structure_edit(&original, &StructureOp::RenameBatch { entries });
    let valid = vec![one("c", "第三章"), one("a", "第一章")];
    let edited = rename(valid.clone()).unwrap();
    assert_eq!(edited.chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    assert_eq!(edited.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["第一章", "Title b", "第三章"]);
    assert_eq!(edited.studio_volumes, original.studio_volumes);
    for (after, before) in edited.chapters.iter().zip(&original.chapters) { assert_eq!(after.blocks, before.blocks); }
    let bases = [
        one("c", ""), one("c", " Raw "), one("c", "B\u{7f}ad"), one("c", &"字".repeat(200)),
        one("a", "Duplicate"), one("unknown", "Unknown"), ChapterRenameEntry { expected_title: "Stale".into(), ..one("c", "Current proposal") },
    ];
    for bad in bases {
        assert!(rename(vec![valid[1].clone(), bad]).is_err());
        assert_eq!(original.chapters[0].title, "Title a");
    }
    assert!(rename(vec![one("a", "Title a"), one("c", "Title c")]).is_err());
}

#[cfg(test)]
#[test]
fn outline_bulk_reorder_preserves_chapter_ids_and_blocks() {
    let original = BookAst {
        chapters: ["a", "b", "c"].into_iter().map(|id| ChapterDto {
            id: id.into(),
            title: format!("Chapter {id}"),
            blocks: vec![BlockDto { kind: "paragraph".into(), level: None, text: id.into(), translation: None }],
            word_count: 1,
        }).collect(),
        ..Default::default()
    };
    let reorder = |ids: &[&str]| structure_edit(&original, &StructureOp::Reorder {
        chapter_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    });
    let reordered = reorder(&["b", "c", "a"]).unwrap();
    assert_eq!(reordered.chapters[0], original.chapters[1]);
    assert_eq!(reordered.chapters[2], original.chapters[0]);
    assert_eq!(reordered.total_blocks, 3);
    assert!(reorder(&["a", "a", "c"]).is_err());
    assert!(reorder(&["a", "b"]).is_err());
    assert!(reorder(&["b", "x", "a"]).is_err());
}

fn recount_ast(ast: &mut BookAst) {
    for ch in &mut ast.chapters {
        ch.word_count = ch.blocks.iter().map(|b| b.text.chars().count()).sum();
    }
    ast.total_blocks = ast.chapters.iter().map(|c| c.blocks.len()).sum();
    ast.word_count = ast.chapters.iter().map(|c| c.word_count).sum();
}

/// 对 AST 执行一次结构编辑，返回新 AST（不修改入参）。
pub fn structure_edit(ast: &BookAst, op: &StructureOp) -> Result<BookAst, String> {
    let mut next = ast.clone();
    let n = next.chapters.len();
    match op {
        StructureOp::Move { from, to } => {
            if *from >= n || *to >= n {
                return Err(format!("章节索引越界：from={from} to={to}（共 {n} 章）"));
            }
            if from != to {
                let ch = next.chapters.remove(*from);
                next.chapters.insert(*to, ch);
            }
        }
        StructureOp::Reorder { chapter_ids } => {
            let mut by_id: std::collections::BTreeMap<_, _> = std::mem::take(&mut next.chapters)
                .into_iter()
                .map(|chapter| (chapter.id.clone(), chapter))
                .collect();
            if chapter_ids.len() != n || by_id.len() != n {
                return Err("大纲顺序须包含每一章且不得重复".into());
            }
            next.chapters = chapter_ids.iter()
                .map(|id| by_id.remove(id).ok_or_else(|| format!("无效或重复的章节标识：{id}")))
                .collect::<Result<Vec<_>, _>>()?;
        }
        StructureOp::Merge { index } => {
            if *index + 1 >= n {
                return Err("最后一章没有可合并的下一章".into());
            }
            let tail = next.chapters.remove(*index + 1);
            for volume in &mut next.studio_volumes { volume.chapter_ids.retain(|id| id != &tail.id); }
            next.chapters[*index].blocks.extend(tail.blocks);
        }
        StructureOp::Split { index, at_block } => {
            if *index >= n {
                return Err(format!("章节索引越界：{index}（共 {n} 章）"));
            }
            let blocks_len = next.chapters[*index].blocks.len();
            if *at_block == 0 || *at_block >= blocks_len {
                return Err(format!(
                    "拆分位置无效：{at_block}（该章共 {blocks_len} 块，需 1..{blocks_len}）"
                ));
            }
            let tail = next.chapters[*index].blocks.split_off(*at_block);
            let base_id = next.chapters[*index].id.clone();
            let mut id = format!("{base_id}b");
            let mut k = 2;
            while next.chapters.iter().any(|c| c.id == id) {
                id = format!("{base_id}b{k}");
                k += 1;
            }
            let title = format!("{}（续）", next.chapters[*index].title);
            for volume in &mut next.studio_volumes {
                if let Some(position) = volume.chapter_ids.iter().position(|member| member == &base_id) {
                    volume.chapter_ids.insert(position + 1, id.clone());
                }
            }
            next.chapters.insert(
                *index + 1,
                ChapterDto {
                    id,
                    title,
                    blocks: tail,
                    word_count: 0,
                },
            );
        }
        StructureOp::RenameBatch { entries } => {
            if !(2..=200).contains(&entries.len()) {
                return Err("Select 2 to 200 chapters for batch renaming.".into());
            }
            let indices: std::collections::BTreeMap<_, _> = next.chapters.iter().enumerate()
                .map(|(index, chapter)| (chapter.id.as_str(), index)).collect();
            if indices.len() != n || indices.contains_key("") {
                return Err("Chapter IDs must be unique and nonempty.".into());
            }
            let mut validated = std::collections::BTreeMap::new();
            let mut changes = false;
            for entry in entries {
                let index = *indices.get(entry.chapter_id.as_str()).ok_or("Unknown chapter in rename preview.")?;
                if next.chapters[index].title != entry.expected_title {
                    return Err("Outline changed; preview titles again.".into());
                }
                let title = &entry.title;
                if title.is_empty() || title.as_str() != title.trim() || title.len() > 512 || title.chars().any(char::is_control) {
                    return Err("Invalid proposed chapter title.".into());
                }
                if validated.insert(index, title).is_some() {
                    return Err("A chapter appears twice in the rename preview.".into());
                }
                changes |= title != &entry.expected_title;
            }
            if !changes { return Err("Rename preview makes no changes.".into()); }
            for (index, title) in validated { next.chapters[index].title.clone_from(title); }
        }
        StructureOp::Rename { index, title } => {
            if *index >= n {
                return Err(format!("章节索引越界：{index}（共 {n} 章）"));
            }
            let t = title.trim();
            if t.is_empty() {
                return Err("章节标题不能为空".into());
            }
            next.chapters[*index].title = t.to_string();
        }
    }
    recount_ast(&mut next);
    Ok(next)
}

// ============================================================================
// 服务：出版前体检 Preflight
// ============================================================================

/// 体检项级别。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Ok,
    Info,
    Warn,
    Error,
}

/// 单个体检项。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckDto {
    pub id: String,
    pub label: String,
    pub severity: Severity,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// 体检汇总。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreflightSummary {
    pub errors: usize,
    pub warns: usize,
    pub ok: usize,
}

/// 体检报告。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightReport {
    #[serde(default)]
    pub pdf_typst_on_path: bool,
    pub checks: Vec<CheckDto>,
    pub summary: PreflightSummary,
    pub ready: bool,
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

#[cfg(test)]
#[test]
fn studio_pdf_endnotes_preflight_and_real_build_select_same_local_capability() {
    let title = "Studio PDF endnotes fixture";
    let ast = BookAst {
        title: title.into(), language: Some("en".into()),
        chapters: vec![ChapterDto { id: "stable".into(), title: "Fixture chapter".into(),
            blocks: ["Published body [^1].", "[^1]: Book note."]
                .into_iter().map(|text| BlockDto { kind: "paragraph".into(), text: text.into(), level: None, translation: None }).collect(),
            word_count: 4 }],
        total_blocks: 2, word_count: 4, ..Default::default()
    };
    let root = std::env::temp_dir().join(format!("abf-studio-pdf-notes-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let folder = Cleanup(root);
    let mut opts = BuildOptions { emit_artwork: false, out_dir: folder.0.to_string_lossy().into_owned(),
        formats: vec!["pdf".into()], ..Default::default() };
    assert!(preflight(&ast, &opts).ready);
    opts.pdf_book_endnotes = true;
    let report = preflight(&ast, &opts);
    assert_eq!(report.pdf_typst_on_path, abf_export::typst_on_path());
    assert_eq!(report.ready, report.pdf_typst_on_path);
    if report.pdf_typst_on_path {
        let output = build_from_ast(&ast, &opts).unwrap();
        let bytes = std::fs::read(output.pdf.unwrap()).unwrap();
        let tail = &bytes[bytes.len().saturating_sub(1024)..];
        assert!(bytes.starts_with(b"%PDF-") && tail.windows(5).any(|w| w == b"%%EOF"));
    } else {
        assert!(report.checks.iter().any(|check| check.id == "pdf.endnotes_typst" && check.severity == Severity::Error));
        assert!(build_from_ast(&ast, &opts).is_err());
        assert!(!folder.0.exists());
    }
}

/// 出版前体检：结构 / 编码 / 排印 / 许可四类检查。
pub fn preflight(ast: &BookAst, opts: &BuildOptions) -> PreflightReport {
    let mut checks: Vec<CheckDto> = Vec::new();
    let push = |checks: &mut Vec<CheckDto>, id: &str, label: &str, sev: Severity, detail: String, fix: Option<&str>| {
        checks.push(CheckDto {
            id: id.into(),
            label: label.into(),
            severity: sev,
            detail,
            fix: fix.map(|s| s.to_string()),
        });
    };

    // 1. 书稿非空。
    if ast.chapters.is_empty() {
        push(&mut checks, "book.empty", "书稿非空", Severity::Error,
            "没有任何章节，无法导出。".into(), Some("确认源文件已正确分章，或在 Studio 中新建章节。"));
    } else {
        push(&mut checks, "book.empty", "书稿非空", Severity::Ok,
            format!("共 {} 章 / {} 块 / {} 字。", ast.chapters.len(), ast.total_blocks, ast.word_count), None);
    }

    // 2. 书名。
    if ast.title.trim().is_empty() {
        push(&mut checks, "meta.title", "书名", Severity::Error,
            "书名为空。".into(), Some("在元信息中填写书名。"));
    } else {
        push(&mut checks, "meta.title", "书名", Severity::Ok, format!("《{}》", ast.title), None);
    }

    // 3. 作者。
    let has_author = ast.author.as_ref().map(|a| !a.trim().is_empty()).unwrap_or(false);
    push(&mut checks, "meta.author", "作者",
        if has_author { Severity::Ok } else { Severity::Info },
        if has_author { ast.author.clone().unwrap_or_default().to_string() } else { "未填写作者（非阻断）。".into() },
        if has_author { None } else { Some("建议补充作者署名。") });

    // 4. 替换字符（乱码）检测。
    let mut replacement = 0usize;
    let mut halfwidth_punct = 0usize;
    let mut long_paras = 0usize;
    let mut empty_chapters = 0usize;
    let mut heading_level_bad = 0usize;
    for ch in &ast.chapters {
        if ch.blocks.is_empty() {
            empty_chapters += 1;
        }
        for b in &ch.blocks {
            replacement += b.text.chars().filter(|&c| c == '\u{FFFD}').count();
            if b.kind == "paragraph" && b.text.chars().count() > 800 {
                long_paras += 1;
            }
            if b.kind == "heading" {
                let lv = b.level.unwrap_or(0);
                if lv == 0 || lv > 6 {
                    heading_level_bad += 1;
                }
            }
            // 半角标点紧邻 CJK（启发式：CJK 后接 , . ! ? ; :）
            let chars: Vec<char> = b.text.chars().collect();
            for w in chars.windows(2) {
                if is_cjk(w[0]) && matches!(w[1], ',' | '.' | '!' | '?' | ';' | ':') {
                    halfwidth_punct += 1;
                }
            }
        }
    }

    push(&mut checks, "encoding.replacement",
        "编码完整性",
        if replacement > 0 { Severity::Error } else { Severity::Ok },
        if replacement > 0 { format!("发现 {replacement} 个替换字符（U+FFFD），疑似编码识别错误。") }
        else { "未发现替换字符，编码完整。".into() },
        if replacement > 0 { Some("在导入时指定正确编码（UTF-8 / GB18030 / BIG5）后重新摄取。") } else { None });

    push(&mut checks, "structure.empty_chapters",
        "空章节",
        if empty_chapters > 0 { Severity::Warn } else { Severity::Ok },
        if empty_chapters > 0 { format!("{empty_chapters} 个章节没有任何块。") } else { "无空章节。".into() },
        if empty_chapters > 0 { Some("删除空章或补充其正文。") } else { None });

    push(&mut checks, "typography.long_paragraph",
        "超长段落",
        if long_paras > 0 { Severity::Warn } else { Severity::Ok },
        if long_paras > 0 { format!("{long_paras} 个段落超过 800 字，移动端阅读负担较大。") } else { "段落长度在合理范围。".into() },
        if long_paras > 0 { Some("考虑在语义断点处拆分长段。") } else { None });

    push(&mut checks, "typography.heading_level",
        "标题层级",
        if heading_level_bad > 0 { Severity::Warn } else { Severity::Ok },
        if heading_level_bad > 0 { format!("{heading_level_bad} 个标题层级越界（应为 1..6）。") } else { "标题层级合法。".into() },
        None);

    push(&mut checks, "typography.halfwidth_punct",
        "中英标点",
        if halfwidth_punct > 0 { Severity::Info } else { Severity::Ok },
        if halfwidth_punct > 0 { format!("检测到 {halfwidth_punct} 处「中文 + 半角标点」，可考虑统一为全角。") } else { "未发现明显的中英标点混用。".into() },
        if halfwidth_punct > 0 { Some("在 Studio 校对台逐条替换为全角标点。") } else { None });

    // 5. 成本档位与许可。
    let tier_valid = CostTier::parse(&opts.cost_tier).is_some();
    push(&mut checks, "license.tier",
        "成本档位",
        if tier_valid { Severity::Ok } else { Severity::Warn },
        if tier_valid { format!("档位 {}（{}）", opts.cost_tier, if opts.commercial { "商用" } else { "非商用" }) }
        else { format!("未知档位「{}」，将回退 L0。", opts.cost_tier) },
        if tier_valid { None } else { Some("使用 L0 / L1 / L2。") });

    if opts.commercial {
        let cat = GenreCatalog::curated();
        let (_, isolated) = LicensePolicy::commercial().partition(cat.all());
        push(&mut checks, "license.redline",
            "CC BY-NC 红线",
            Severity::Ok,
            format!("商用模式：已隔离 {} 项 CC BY-NC 资产，产出不含非商用素材。", isolated.len()),
            None);
    }

    if opts.studio_sample.is_some() {
        let selected = (|| -> Result<abf_pipeline::SampleSelectionSummary, String> {
            let sample = opts.explicit_sample()?.ok_or("Explicit trial settings are required.")?;
            let mut request = make_request(ast_to_book(ast), opts);
            sample.apply_metadata(&mut request)?;
            abf_pipeline::preview_studio_sample(&request, opts.local_quality, &sample.options)
                .map_err(|error| error.to_string())
        })();
        match selected {
            Ok(selection) => push(&mut checks, "sample.selection", "Trial export scope", Severity::Ok,
                format!("{} source chapter(s), {} retained content block(s). Trial markers and the generated final page are not counted. No artifact was written.",
                    selection.chapters, selection.blocks), None),
            Err(error) => push(&mut checks, "sample.selection", "Trial export scope", Severity::Error,
                error, Some("Correct the trial settings before exporting. Full book export is never selected automatically.")),
        }
    }

    let pdf_requested = parse_formats(&opts.formats).contains(&abf_export::ExportFormat::Pdf);
    let pdf_typst_on_path = pdf_requested && abf_export::typst_on_path();
    if pdf_requested && opts.pdf_book_endnotes && !pdf_typst_on_path {
        push(&mut checks, "pdf.endnotes_typst", "PDF 全书尾注", Severity::Error,
            "未在 PATH 找到本地 Typst；不会回退到其他渲染方式。".into(),
            Some("将 Typst 加入 PATH 后重启 Studio，或关闭 PDF 全书尾注。"));
    }

    // 汇总。
    let mut summary = PreflightSummary::default();
    for c in &checks {
        match c.severity {
            Severity::Error => summary.errors += 1,
            Severity::Warn => summary.warns += 1,
            Severity::Ok => summary.ok += 1,
            Severity::Info => {}
        }
    }
    let ready = summary.errors == 0;
    PreflightReport { checks, summary, ready, pdf_typst_on_path }
}

// ============================================================================
// 服务：字符级 LCS Diff（Git 风格校对）
// ============================================================================

/// 单段 diff 片段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffPart {
    /// `equal` / `insert` / `delete`。
    pub op: String,
    pub text: String,
}

/// 字符级 LCS diff：返回以 `equal/insert/delete` 标记的片段序列。
pub fn diff_text(original: &str, revised: &str) -> Vec<DiffPart> {
    let a: Vec<char> = original.chars().collect();
    let b: Vec<char> = revised.chars().collect();
    let n = a.len();
    let m = b.len();

    // LCS 长度表。
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    // 回溯生成编辑脚本。
    let mut raw: Vec<(char, char)> = Vec::new(); // (op, char): op in {'=','+','-'}
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            raw.push(('=', a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            raw.push(('-', a[i]));
            i += 1;
        } else {
            raw.push(('+', b[j]));
            j += 1;
        }
    }
    while i < n {
        raw.push(('-', a[i]));
        i += 1;
    }
    while j < m {
        raw.push(('+', b[j]));
        j += 1;
    }

    // 合并相邻同类片段。
    let mut parts: Vec<DiffPart> = Vec::new();
    for (op, ch) in raw {
        let op_s = match op {
            '=' => "equal",
            '+' => "insert",
            _ => "delete",
        };
        if let Some(last) = parts.last_mut() {
            if last.op == op_s {
                last.text.push(ch);
                continue;
            }
        }
        parts.push(DiffPart {
            op: op_s.into(),
            text: ch.to_string(),
        });
    }
    parts
}

// ============================================================================
// 测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ast() -> BookAst {
        BookAst {
            title: "测试书".into(),
            author: Some("某作者".into()),
            language: Some("zh-CN".into()),
            chapters: vec![
                ChapterDto {
                    id: "ch0".into(),
                    title: "第一章".into(),
                    blocks: vec![
                        BlockDto { kind: "heading".into(), level: Some(1), text: "第一章".into(), translation: None },
                        BlockDto { kind: "paragraph".into(), level: None, text: "这是第一段。".into(), translation: None },
                    ],
                    word_count: 12,
                },
                ChapterDto {
                    id: "ch1".into(),
                    title: "第二章".into(),
                    blocks: vec![BlockDto { kind: "paragraph".into(), level: None, text: "第二章正文。".into(), translation: None }],
                    word_count: 6,
                },
            ],
            total_blocks: 3,
            word_count: 18,
            source_kind: "txt".into(),
            source_encoding: Some("UTF-8".into()),
            encoding_confidence: Some(0.99),
            ..Default::default()
        }
    }

    #[test]
    fn ast_ir_roundtrip() {
        let ast = sample_ast();
        let book = ast_to_book(&ast);
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(book.total_blocks(), 3);
        let back = book_to_ast(&book, "txt", None, None);
        assert_eq!(back.chapters[1].blocks[0].text, "第二章正文。");
        assert_eq!(back.title, "测试书");
    }

    #[test]
    fn build_from_ast_produces_epub() {
        let mut ast = sample_ast();
        // Punctuation advice is informational and must not block a real export.
        ast.chapters[0].blocks[1].text = "这是,第一段。".into();
        let original = ast.clone();
        let out = std::env::temp_dir().join(format!("abf_studio_build_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let opts = BuildOptions {
            out_dir: out.display().to_string(),
            formats: vec!["epub".into()],
            ..Default::default()
        };
        let checked = preflight(&ast, &opts);
        assert!(checked.ready);
        assert!(checked.checks.iter().any(|check| {
            check.id == "typography.halfwidth_punct" && matches!(&check.severity, Severity::Info)
        }));
        let r = build_from_ast(&ast, &opts).expect("应构建");
        assert!(r.epub.is_some());
        assert!(std::path::Path::new(r.epub.as_ref().unwrap()).is_file());
        assert!(!r.artworks.is_empty());
        let standard = std::fs::read(r.epub.unwrap()).unwrap();
        let mut premium = opts;
        premium.local_quality = true;
        let enriched = build_from_ast(&ast, &premium).unwrap();
        let quality = enriched.local_quality.as_ref().unwrap();
        assert!(quality.epub_editorial);
        assert_eq!(quality.designed_chapters, ast.chapters.len());
        assert!(std::path::Path::new(quality.audit_path.as_ref().unwrap()).is_file());
        assert_ne!(standard, std::fs::read(enriched.epub.unwrap()).unwrap());
        assert_eq!(ast, original);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn build_from_ast_blocks_invalid_manuscript_before_output() {
        let mut ast = sample_ast();
        ast.chapters[0].blocks[1].text = "这是有替换字符的书稿。\u{FFFD}".into();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let out = std::env::temp_dir().join(format!(
            "abf_studio_preflight_rejected_{}_{}",
            std::process::id(),
            nonce,
        ));
        assert!(!out.exists());
        let opts = BuildOptions {
            out_dir: out.display().to_string(),
            formats: vec!["epub".into()],
            emit_artwork: false,
            ..Default::default()
        };
        let rejection = build_from_ast(&ast, &opts).expect_err("U+FFFD should block native export");
        assert!(rejection.contains("encoding.replacement"), "{rejection}");
        assert!(!out.exists(), "blocked export must not create the output directory");
    }

    #[test]
    fn plan_assets_isolates_nc_in_commercial() {
        let r = plan_assets("L1", 3, true).expect("应规划");
        assert_eq!(r.tier, "L1");
        assert!(r.isolated >= 1, "商用应隔离 CC BY-NC 资产");
        assert!(r.plans.iter().any(|p| p.slot == "cover"));
        assert_eq!(r.curated_count, 6);
    }

    #[test]
    fn preflight_flags_empty_book() {
        let ast = BookAst {
            title: "".into(),
            author: None,
            language: None,
            chapters: vec![],
            total_blocks: 0,
            word_count: 0,
            source_kind: "txt".into(),
            source_encoding: None,
            encoding_confidence: None,
            ..Default::default()
        };
        let rep = preflight(&ast, &BuildOptions::default());
        assert!(!rep.ready);
        assert!(rep.summary.errors >= 2);
    }

    #[test]
    fn diff_text_reports_edits() {
        let parts = diff_text("今天气很好。", "今天天气很好。");
        assert!(parts.iter().any(|p| p.op == "insert" && p.text.contains('天')));
        assert!(parts.iter().any(|p| p.op == "equal"));

        let same = diff_text("完全一致", "完全一致");
        assert!(same.iter().all(|p| p.op == "equal"));
    }

    #[test]
    fn visual_preview_has_svg() {
        let v = visual_preview("山海异闻", Some("仙侠".into()), 1);
        assert!(v.cover_svg.starts_with("<svg") || v.cover_svg.contains("<svg"));
        assert!(v.volume_opening_svg.contains("<svg"));
    }
}

#[cfg(test)]
mod sample_tests {
    use super::*;

    #[test]
    fn active_trial_settings_fail_closed_and_export_real_marked_epub() {
        let parent = std::env::temp_dir().join(format!("abf-studio-trial-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let mut book = Book::new(BookMeta {
            title: "Trial source".into(), author: Some("Exact public author".into()), language: Some("en".into()),
            rights: Some("Exact authored sample rights".into()), isbn: Some("9781234567897".into()),
            description: Some("withheld-synopsis-559".into()), subtitle: Some("withheld-subtitle-823".into()),
            publisher: Some("withheld-publisher-391".into()), publish_date: Some("1962-04-17".into()),
            subject: Some("withheld-subject-212".into()), series_name: Some("withheld-series-882".into()),
            series_index: Some("19".into()),
        });
        let sample_meta = project_public_trial_metadata(&book.meta, None);
        assert_eq!(sample_meta, BookMeta {
            title: "Trial source".into(), author: Some("Exact public author".into()), language: Some("en".into()),
            rights: Some("Exact authored sample rights".into()), ..Default::default()
        });
        let mut first = Chapter::new("one", "First");
        first.push(Block::paragraph("Approved opening excerpt."));
        let mut second = Chapter::new("two", "Later source chapter");
        second.push(Block::paragraph("excluded-later-prose ".repeat(30)));
        book.push(first);
        book.push(second);
        let ast = book_to_ast(&book, "test", None, None);
        let book_before = serde_json::to_vec(&ast).unwrap();
        let mut opts = BuildOptions { emit_artwork:false, ..Default::default() };

        let too_long = "长".repeat(801);
        for (index, (mode, raw, url, synopsis)) in [
            (StudioSampleMode::Percent, "", None, None),
            (StudioSampleMode::Percent, "100", None, None),
            (StudioSampleMode::Percent, "1.5", None, None),
            (StudioSampleMode::Percent, "1", None, None),
            (StudioSampleMode::Chapters, "0", None, None),
            (StudioSampleMode::Chapters, "2", None, None),
            (StudioSampleMode::Chapters, "1", Some("javascript:alert(1)"), None),
            (StudioSampleMode::Chapters, "1", None, Some("<b>Injected markup</b>")),
            (StudioSampleMode::Chapters, "1", None, Some("control\u{000b}")),
            (StudioSampleMode::Chapters, "1", None, Some("noncharacter\u{ffff}")),
            (StudioSampleMode::Chapters, "1", None, Some(too_long.as_str())),
        ].into_iter().enumerate() {
            let out = parent.join(format!("invalid-{index}"));
            opts.out_dir = out.to_string_lossy().into_owned();
            opts.studio_sample = Some(StudioSampleOptions { mode, amount:raw.into(), purchase_url:url.map(str::to_owned),
                public_synopsis:synopsis.map(str::to_owned) });
            let check = preflight(&ast, &opts);
            assert!(!check.ready, "invalid active sample incorrectly ready");
            assert!(check.checks.iter().any(|item| item.id == "sample.selection" && item.severity == Severity::Error));
            assert!(!out.exists(), "sample preflight created an output");
            assert!(build_from_ast(&ast,&opts).is_err(), "invalid active sample reached export");
            assert!(!out.exists(), "invalid active sample created an output");
        }
        for (index, (mode, raw)) in [(StudioSampleMode::Chapters,"1"),(StudioSampleMode::Percent,"40")].into_iter().enumerate() {
            let out = parent.join(format!("valid-{index}"));
            opts.out_dir = out.to_string_lossy().into_owned();
            opts.studio_sample = Some(StudioSampleOptions {
                mode, amount:raw.into(), purchase_url:Some("https://publisher.example/trial".into()),
                public_synopsis: (index == 1).then(|| "Selected & public trial synopsis.".into()),
            });
            let precheck = preflight(&ast,&opts);
            assert!(precheck.ready, "{:?}", precheck.checks);
            let scope = precheck.checks.iter().find(|item| item.id == "sample.selection").unwrap();
            assert_eq!(scope.severity, Severity::Ok);
            assert!(scope.detail.contains("1 source chapter(s), 1 retained content block(s)"));
            assert!(precheck.checks.iter().any(|item| item.id == "book.empty"));
            assert!(!out.exists(), "sample preflight created an output");
            let report = build_from_ast(&ast,&opts).unwrap();
            let epub = report.epub.as_deref().unwrap();
            assert!(epub.ends_with("-sample.epub"));
            eprintln!("P78 Studio trial proof {}: {}", if index==0 {"default"} else {"public-synopsis"}, epub);
            let sample = abf_ingest::ingest(epub).unwrap().book;
            let text=sample.chapters.iter().flat_map(|ch| ch.blocks.iter()).map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
            assert!(text.contains("Approved opening excerpt."));
            assert!(!text.contains("excluded-later-prose"));
            assert!(text.contains("https://publisher.example/trial"));
            assert!(text.contains("Exact authored sample rights"));
            assert!(text.contains("Exact public author"));
            assert!(text.contains("试读样章"));
            assert!(std::fs::read_to_string(report.cover.as_deref().unwrap()).unwrap().contains("试读样章"));
        }
        opts.channel = Some("publisher".into());
        opts.out_dir = parent.join("incompatible-profile").to_string_lossy().into_owned();
        assert!(build_from_ast(&ast, &opts).unwrap_err().contains("offline channel"));
        assert!(!std::path::Path::new(&opts.out_dir).exists());
        assert_eq!(serde_json::to_vec(&ast).unwrap(),book_before);
    }

    #[test]
    fn catalog_lists_embedded_samples() {
        let cat = sample_catalog();
        assert_eq!(cat.len(), 4);
        assert_eq!(cat[0].title, "山海异闻录");
        assert_eq!(cat[0].author.as_deref(), Some("青梧"));
        assert_eq!(cat[2].id, "shici");
        assert_eq!(cat[3].id, "kewen");
    }

    #[test]
    fn teaching_sample_keeps_semantic_blocks() {
        let ast = ingest_sample("kewen").expect("应导入讲义示例");
        assert_eq!(ast.title, "山行讲义");
        let kinds: Vec<&str> = ast
            .chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .map(|b| b.kind.as_str())
            .collect();
        assert!(kinds.contains(&"knowledge"), "应含知识点框");
        assert!(kinds.contains(&"exercise"), "应含例题/习题");
        assert!(kinds.contains(&"sidebar"), "应含旁注");
        assert!(kinds.contains(&"stage_direction"), "应含舞台指示");
        assert!(kinds.iter().filter(|k| **k == "dialogue").count() >= 3, "应含连续对白块");
        // AST → Book IR 往返后语义块类型保持。
        let book = ast_to_book(&ast);
        let roundtrip = book
            .chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .filter(|b| b.kind == BlockKind::Dialogue)
            .count();
        assert_eq!(roundtrip, kinds.iter().filter(|k| **k == "dialogue").count());
    }

    #[test]
    fn poetry_sample_keeps_verse_blocks() {
        let ast = ingest_sample("shici").expect("应导入诗集示例");
        assert_eq!(ast.title, "山行小集");
        let verses: Vec<&BlockDto> = ast
            .chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .filter(|b| b.kind == "verse")
            .collect();
        assert_eq!(verses.len(), 6, "六首短诗应各成一个诗行组");
        assert_eq!(verses[0].text, "小雨初收石径斜，\n一溪新水绕谁家。\n牧童不管蓑衣湿，\n折得桃花当伞遮。");
        // 诗行组经 AST 还原后仍是 Verse，不会被折行合并成段落。
        let book = ast_to_book(&ast);
        let verse_kinds = book
            .chapters
            .iter()
            .flat_map(|c| c.blocks.iter())
            .filter(|b| b.kind == BlockKind::Verse)
            .count();
        assert_eq!(verse_kinds, 6);
    }

    #[test]
    fn template_catalog_matches_builtin_categories() {
        // 品类默认包目录（5 个）
        let cat = category_catalog();
        assert_eq!(cat.len(), Category::ALL.len());
        assert_eq!(cat[0].id, "novel");
        assert_eq!(cat[0].name, ["小说".to_string(), "Novel".to_string()]);
        assert!(!cat[0].title_page);
        let poetry = cat.iter().find(|t| t.id == "poetry").expect("应含诗集品类");
        assert!(poetry.title_page);
        assert!(poetry.font_scale > 1.0);

        // 精排模板目录（40 套，带家族与品类归属）
        let lib = template_catalog();
        assert_eq!(lib.len(), TemplateDef::all().len());
        assert_eq!(lib.len(), 40);
        let iwanami = lib.iter().find(|t| t.id == "iwanami-vertical").expect("应含竖排模板");
        assert_eq!(iwanami.family, "classic");
        assert_eq!(iwanami.category, "novel");
        assert!(iwanami.vertical);
        assert!(lib.iter().any(|t| t.family == "practical" && t.category == "textbook"));

        // 构建选项里的品类字符串进入构建请求；未知值回退默认品类。
        let req = make_request(Book::new(BookMeta::default()), &BuildOptions {
            category: "POETRY".into(),
            ..BuildOptions::default()
        });
        assert_eq!(req.category, Category::Poetry);
        assert_eq!(req.template, None);
        let fallback = make_request(
            Book::new(BookMeta::default()),
            &BuildOptions {
                category: "comic".into(),
                ..BuildOptions::default()
            },
        );
        assert_eq!(fallback.category, Category::Novel);
        // 模板字段透传到构建请求（空白视为未设置）。
        let tpl = make_request(
            Book::new(BookMeta::default()),
            &BuildOptions {
                template: Some("  poetry-special ".into()),
                ..BuildOptions::default()
            },
        );
        assert_eq!(tpl.template.as_deref(), Some("poetry-special"));
        let blank = make_request(
            Book::new(BookMeta::default()),
            &BuildOptions {
                template: Some("   ".into()),
                ..BuildOptions::default()
            },
        );
        assert_eq!(blank.template, None);
    }

    #[test]
    fn ingest_sample_builds_chapters_with_metadata() {
        let ast = ingest_sample("shanhai").expect("应导入内置示例");
        assert_eq!(ast.title, "山海异闻录");
        assert!(ast.description.is_some());
        assert!(ast.chapters.len() >= 3, "示例应至少含三章");
        assert!(ast.word_count > 300);
        assert_eq!(ast.source_kind, "txt");
        assert!(ingest_sample("nope").is_err());
    }

    #[test]
    fn sample_round_trips_to_book_ir() {
        let ast = ingest_sample("fanren").expect("应导入内置示例");
        let book = ast_to_book(&ast);
        assert_eq!(book.meta.author.as_deref(), Some("沈遇"));
        assert!(book.meta.description.is_some());
    }

    #[test]
    fn relative_out_dir_resolves_against_user_base() {
        let abs = std::env::temp_dir().join("abf-out-test");
        assert_eq!(resolve_out_dir(abs.to_string_lossy().as_ref()), abs);
        let rel = resolve_out_dir("books/demo");
        if user_output_base().is_some() {
            assert!(rel.is_absolute(), "相对输出目录应解析为绝对路径：{}", rel.display());
            assert!(rel.ends_with("books/demo"));
        }
    }

    #[test]
    fn a11y_report_and_review_package_from_ast() {
        let ast = ingest_sample("shanhai").expect("应导入示例");
        let dto = a11y_report(&ast, &BuildOptions::default());
        assert!(dto.report.compliant, "默认示例应通过无障碍检查：{:?}", dto.report.checks);
        assert!(dto.markdown.contains("无障碍合规报告"));
        assert!(dto.markdown.contains("WCAG 2.1"));

        let html = export_review_package(&ast, &editing::ProofreadOptionsDto::default());
        assert!(html.contains("审阅交付包"));
        assert!(html.contains("批注总览"));
        assert!(html.contains("山海异闻录"));

        let bi = book_bi(&ast);
        assert_eq!(bi.chapters.len(), ast.chapters.len());
        assert!(bi.total_chars > 300);
        assert!(bi.readability >= 0.0 && bi.readability <= 100.0);
        assert!(!bi.rhythm.is_empty());
    }

    #[test]
    fn structure_ops_move_merge_split_rename() {
        let ast = ingest_sample("shanhai").expect("应导入示例");
        let titles: Vec<String> = ast.chapters.iter().map(|c| c.title.clone()).collect();
        assert!(titles.len() >= 3);

        // 移动：第 0 章移到末尾
        let moved = structure_edit(&ast, &StructureOp::Move { from: 0, to: 2 }).unwrap();
        assert_eq!(moved.chapters[2].title, titles[0]);
        assert_eq!(moved.chapters[0].title, titles[1]);
        assert_eq!(moved.total_blocks, ast.total_blocks);
        assert!(structure_edit(&ast, &StructureOp::Move { from: 0, to: 9 }).is_err());

        // 重命名
        let renamed = structure_edit(&ast, &StructureOp::Rename { index: 1, title: "  新标题 ".into() }).unwrap();
        assert_eq!(renamed.chapters[1].title, "新标题");
        assert!(structure_edit(&ast, &StructureOp::Rename { index: 1, title: "  ".into() }).is_err());

        // 合并：第 0 章 + 第 1 章
        let blocks_before = ast.chapters[0].blocks.len() + ast.chapters[1].blocks.len();
        let merged = structure_edit(&ast, &StructureOp::Merge { index: 0 }).unwrap();
        assert_eq!(merged.chapters.len(), ast.chapters.len() - 1);
        assert_eq!(merged.chapters[0].blocks.len(), blocks_before);
        assert_eq!(merged.chapters[0].title, titles[0]);
        assert!(structure_edit(&ast, &StructureOp::Merge { index: ast.chapters.len() - 1 }).is_err());

        // 拆分：第 0 章在第 2 块处拆开
        let orig_blocks = ast.chapters[0].blocks.len();
        let split = structure_edit(&ast, &StructureOp::Split { index: 0, at_block: 2 }).unwrap();
        assert_eq!(split.chapters.len(), ast.chapters.len() + 1);
        assert_eq!(split.chapters[0].blocks.len(), 2);
        assert_eq!(split.chapters[1].blocks.len(), orig_blocks - 2);
        assert_eq!(split.chapters[1].title, format!("{}（续）", titles[0]));
        // 新章节 id 唯一
        let mut ids: Vec<&str> = split.chapters.iter().map(|c| c.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), split.chapters.len());
        assert!(structure_edit(&ast, &StructureOp::Split { index: 0, at_block: 0 }).is_err());
        assert!(structure_edit(&ast, &StructureOp::Split { index: 0, at_block: 999 }).is_err());

        // 入参不被修改
        assert_eq!(ast.chapters.len(), titles.len());
    }
}
