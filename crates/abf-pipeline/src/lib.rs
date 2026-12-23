//! # abf-pipeline —— M1 编译管线编排（确定性、无 AI）
//!
//! 串接 ingest → IR → layout → visual → export，并基于 Blake3 章节指纹做增量缓存。
//! 对外提供：
//! - [`build_book`]：以 [`BuildRequest`] 直接构建；
//! - [`build_from_bookfile`]：读取 `Bookfile.toml` 构建；
//! - [`build_from_input`]：单文件（TXT/MD/EPUB）快速构建。

mod package_publication;
mod sample;
mod visual_build;
mod workspace_build;
mod local_quality;
pub mod whole_book_plan;
pub mod batch_release;
#[cfg(test)]
mod local_quality_tests;
#[cfg(test)]
mod whole_book_frost_tests;
pub use local_quality::{LocalQualityChapter, LocalQualityPresentation, LocalQualityReport, WholeBookAudit};
#[cfg(test)]
mod epub_volume_tests;

use visual_build::BuildVisualTheme;
use package_publication::PackageAttribution;
pub use abf_assets::packages::{LocalPackageLibrary, PackageFileKey, PackageKey};
pub use abf_visual::{Motif, ThemeOverrides};

pub use sample::{SampleAuthorBio, SampleError, SampleLimit, SampleOptions, SampleSelectionSummary, MAX_SAMPLE_BIO_BYTES};

use std::path::{Path, PathBuf};
use std::time::Instant;
pub mod trial_selection;
mod export_cache_key;

use abf_export::{AnnotationPlacement, Channel, EpubExporter, EpubVolume, EpubVolumeNav, ExportError, ExportFormat, PdfExporter, WholeBookEdition};
use abf_ingest::{ingest, ingest_with_heading_policy, HeadingPolicy, IngestError};
use abf_ir::{Book, BookMeta};
use abf_layout::{resolve_bundle, Category, DesignTokens, LayoutSettings, StyleCompiler};
use abf_layout::textbook::{compile_textbook_edition, TextbookError};
pub use abf_layout::textbook::TextbookEdition;
use abf_project::{Bookfile, IncrementalCache, ProjectError, StylePreset, Workspace, WorkspaceError};
use abf_visual::{
    render_book_artwork, render_cover, style_sheet, ArtBrief, CoverOptions, CoverPalette,
    PatternKind,
};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use thiserror::Error;

/// 管线错误。
#[derive(Debug, Error)]
pub enum PipelineError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Ingest(#[from] IngestError),
    #[error(transparent)]
    Export(#[from] ExportError),
    #[error("布局错误: {0}")]
    Layout(String),
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
    #[error("空输入: {0}")]
    Empty(String),
    #[error("引用错误: {0}")]
    Citation(String),
    #[error(transparent)]
    Textbook(#[from] TextbookError),
    #[error(transparent)]
    Sample(#[from] SampleError),
    #[error(transparent)]
    VisualTheme(#[from] abf_visual::ThemeError),
    #[error("视觉主题 {field} 与底色对比度 {ratio:.2}:1，低于 4.5:1")]
    VisualContrast { field: &'static str, ratio: f64 },
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error("unsafe workspace input or output path: {0}")]
    UnsafeWorkspacePath(PathBuf),
    #[error(transparent)]
    Package(#[from] abf_assets::packages::PackageError),
    #[error("publication package credits: {0}")]
    Attribution(&'static str),
    #[error(transparent)]
    BatchContent(#[from] batch_release::BatchContentError),
}

/// 构建请求。
#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub book: Book,
    pub heading_policy: HeadingPolicy,
    pub section_navigation: bool,
    pub preset: String,
    pub base_font_size: Option<u16>,
    /// 内容品类：在预设令牌之上叠加品类模板包（令牌覆盖 + 专属块样式）。
    pub category: Category,
    /// 精排模板 id（40 套内置模板之一）；`None` 使用品类默认模板包。
    pub template: Option<String>,
    /// 是否生成扉页；`None` 沿用品类模板的默认值。
    pub title_page: Option<bool>,
    pub language: String,
    pub vertical: bool,
    pub enable_ruby: bool,
    pub enable_bilingual: bool,
    pub formats: Vec<ExportFormat>,
    pub out_dir: PathBuf,
    pub cache_dir: Option<PathBuf>,
    pub palette: usize,
    pub cover_w: u32,
    pub cover_h: u32,
    pub pattern: PatternKind,
    /// 美术指导题材提示（驱动 Visual Style Sheet）。
    pub art_direction: Option<String>,
    /// 视觉成本档位（L0 / L1 / L2）。
    pub cost_tier: String,
    /// 是否商用（强制排除 CC BY-NC 资产）。
    pub commercial: bool,
    /// 是否允许 CC BY-NC 资产。
    pub allow_noncommercial: bool,
    /// 是否输出全套视觉外壳资产。
    pub emit_artwork: bool,
    pub inject_typography: bool,
    /// 是否生成标准版权页（EPUB 正文末尾，元数据驱动）。
    pub colophon: bool,
    /// 发行渠道预设（注入渠道专属 OPF 元数据）；`None` 为通用输出。
    pub channel: Option<Channel>,
    /// 试读样章：仅导出前 N 章并追加试读尾页；`None` 为完整导出。
    pub sample_chapters: Option<usize>,
    /// 学术引用文献库（BibTeX 解析结果）：替换 `[@key]` 并在书末生成参考文献章。
    pub citations: Vec<abf_layout::BibEntry>,
    pub source_encoding: Option<String>,
    pub chapters_ingested: usize,
}

impl Default for BuildRequest {
    fn default() -> Self {
        Self {
            book: Book::new(BookMeta::default()),
            heading_policy: HeadingPolicy::Legacy,
            section_navigation: false,
            preset: "simple".into(),
            base_font_size: None,
            category: Category::Novel,
            template: None,
            title_page: None,
            language: "zh-CN".into(),
            vertical: false,
            enable_ruby: true,
            enable_bilingual: false,
            formats: vec![ExportFormat::Epub],
            out_dir: PathBuf::from("output"),
            cache_dir: None,
            palette: 0,
            cover_w: 1600,
            cover_h: 2560,
            pattern: PatternKind::Geo,
            art_direction: None,
            cost_tier: "L0".into(),
            commercial: false,
            allow_noncommercial: false,
            emit_artwork: true,
            inject_typography: true,
            colophon: false,
            channel: None,
            sample_chapters: None,
            citations: Vec::new(),
            source_encoding: None,
            chapters_ingested: 0,
        }
    }
}

/// 构建报告。
#[derive(Debug, Clone)]
pub struct BuildReport {
    pub book_title: String,
    pub chapters: usize,
    pub blocks: usize,
    pub chapters_ingested: usize,
    pub source_encoding: Option<String>,
    pub cache_hit: bool,
    pub changed_chapters: usize,
    pub cover: Option<PathBuf>,
    /// 全套视觉外壳资产路径（卷首 / 章头 / 分隔 / 尾花）。
    pub artworks: Vec<PathBuf>,
    /// 生效的成本档位。
    pub cost_tier: String,
    /// 视觉成本估算（微单位）。
    pub estimated_cost_micros: u64,
    pub epub: Option<PathBuf>,
    pub pdf: Option<PathBuf>,
    pub elapsed_ms: u128,
    pub output_dir: PathBuf,
    pub local_quality: Option<LocalQualityReport>,
    pub quality_audit: Option<PathBuf>,
}

fn safe_name(title: &str) -> String {
    let mut s: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.trim_matches('_').is_empty() {
        s = "book".into();
    }
    s
}

fn write_svg(dir: &Path, name: &str, svg: &str) -> std::io::Result<PathBuf> {
    let path = dir.join(name);
    std::fs::write(&path, svg)?;
    Ok(path)
}

fn chapter_fingerprint(ch: &abf_ir::Chapter) -> String {
    let mut s = String::new();
    s.push_str(&ch.title);
    for b in &ch.blocks {
        s.push('\u{1}');
        s.push_str(&b.text);
    }
    abf_ir::text_fingerprint(&s)
}

/// 执行一次构建；既有构建不自动过滤教材文字。
pub fn build_book(req: &BuildRequest) -> Result<BuildReport, PipelineError> {
    build_book_selected(req, &BuildSelection::default())
}

/// Adds authored volume runs only to the EPUB navigation. Other formats are unchanged.
pub fn build_book_with_epub_volumes(req: &BuildRequest, volumes: &[EpubVolume]) -> Result<BuildReport, PipelineError> {
    build_book_with_presentation(req, &BuildPresentation { epub_volumes: volumes, ..Default::default() })
}

/// Per-format opt-in presentation without modifying the canonical book or Bookfile.
#[derive(Debug, Default)]
pub struct BuildPresentation<'a> {
    pub epub_volumes: &'a [EpubVolume],
    pub pdf_annotations: AnnotationPlacement,
}

pub fn build_book_with_presentation(req: &BuildRequest, presentation: &BuildPresentation<'_>) -> Result<BuildReport, PipelineError> {
    build_presented(req, presentation, false, None, None)
}

/// Offline quality floor with isolated new output; never mutates author source.
pub fn build_book_with_local_quality(req: &BuildRequest, presentation: &BuildPresentation<'_>) -> Result<BuildReport, PipelineError> {
    build_presented(req, presentation, true, None, None)
}

/// Opt-in whole-book reflowable EPUB in a new immutable output run. Print/default paths stay separate.
pub fn build_whole_book(req: &BuildRequest, presentation: &BuildPresentation<'_>, edition: &WholeBookEdition<'_>) -> Result<BuildReport, PipelineError> {
    if !req.formats.contains(&ExportFormat::Epub) || req.formats.contains(&ExportFormat::Pdf)
        || !req.inject_typography || req.sample_chapters.is_some()
        || presentation.pdf_annotations != AnnotationPlacement::ChapterNotes
    {
        return Err(PipelineError::Layout("Whole-book candidate requires a complete styled EPUB; PDF and samples are separate.".into()));
    }
    build_presented(req, presentation, true, Some(edition), None)
}

/// Explicit Studio trial selection using the same native sample and presentation engines.
pub fn build_book_with_studio_sample(
    req: &BuildRequest, presentation: &BuildPresentation<'_>, local_quality: bool, sample: &SampleOptions,
) -> Result<BuildReport, PipelineError> {
    sample::ensure_studio_bound(&req.book)?;
    build_presented(req, presentation, local_quality, None, Some(sample))
}

/// Read-only selection proof for the Studio trial. It does not render, stage
/// output, approve publication or claim device/layout compatibility.
pub fn preview_studio_sample(
    req: &BuildRequest, local_quality: bool, options: &SampleOptions,
) -> Result<SampleSelectionSummary, PipelineError> {
    sample::ensure_studio_bound(&req.book)?;
    let purchase = sample_purchase(Some(options))?;
    let prepared = local_quality.then(|| local_quality::prepare_author(&req.book));
    let author_copy = prepared.as_ref().map_or(&req.book, |edition| &edition.book);
    let (_, selection) = sample::slice(author_copy, options, purchase.as_ref())?;
    Ok(selection)
}

fn sample_purchase(options: Option<&SampleOptions>) -> Result<Option<abf_export::PublisherLink>, SampleError> {
    options.and_then(|opts| opts.purchase_url.as_deref()).map(sample::purchase_link).transpose()
}

fn build_presented(
    req: &BuildRequest, presentation: &BuildPresentation<'_>, local_quality: bool,
    whole: Option<&WholeBookEdition<'_>>, sample: Option<&SampleOptions>,
) -> Result<BuildReport, PipelineError> {
    let volumes = (!presentation.epub_volumes.is_empty() && req.formats.contains(&ExportFormat::Epub))
        .then_some(presentation.epub_volumes);
    let pdf_annotations = if req.formats.contains(&ExportFormat::Pdf) { presentation.pdf_annotations }
        else { AnnotationPlacement::ChapterNotes };
    if !local_quality && sample.is_none() && pdf_annotations == AnnotationPlacement::ChapterNotes && volumes.is_none() { return build_book(req); }
    if let Some(volumes) = volumes { let _ = EpubVolumeNav::new(&req.book, volumes)?; }
    build_book_internal(req, None, sample, None, None, None, volumes, pdf_annotations, local_quality, whole)
}

/// 显式生成正文版、教师版或答案分册。
pub fn build_with_textbook_edition(
    req: &BuildRequest,
    edition: TextbookEdition,
) -> Result<BuildReport, PipelineError> {
    build_book_selected(req, &BuildSelection {
        textbook_edition: Some(edition), sample: None,
    })
}

/// Per-invocation overrides; ordinary builds remain unchanged unless requested.
#[derive(Debug, Clone, Default)]
pub struct BuildSelection {
    pub textbook_edition: Option<TextbookEdition>,
    pub sample: Option<SampleOptions>,
}

/// An explicitly attributed publication and its independently packaged rights page.
#[derive(Debug, Clone)]
pub struct AttributedPublication {
    pub publication: BuildReport,
    pub rights_page: PathBuf,
}

/// Build with credits for only the selected, already used files in an imported
/// local package library. Does not import or render any package payload.
pub fn build_book_with_package_credits(
    req: &BuildRequest,
    library: &LocalPackageLibrary,
    selected: &[PackageFileKey],
) -> Result<AttributedPublication, PipelineError> {
    let attribution = PackageAttribution::prepare(req, library, selected)?;
    let isolated = |root: &Path| root.join("package-credits").join(&attribution.key);
    let scoped = BuildRequest {
        out_dir: isolated(&req.out_dir),
        cache_dir: req.cache_dir.as_deref().map(isolated),
        ..req.clone()
    };
    let publication = build_book_internal(&scoped, None, None, None, None, Some(&attribution), None, AnnotationPlacement::ChapterNotes, false, None)?;
    let cover = publication.cover.as_ref().expect("pipeline writes a cover on success");
    let rights_page = cover.with_extension("").with_extension("rights.html");
    Ok(AttributedPublication { publication, rights_page })
}

/// Execute a build with optional textbook and sample controls.
pub fn build_book_selected(
    req: &BuildRequest,
    selection: &BuildSelection,
) -> Result<BuildReport, PipelineError> {
    build_selected_with_theme(req, selection, None, None)
}

/// Opt into shared palette/fonts/motif. Artifacts and cache live in a separate
/// deterministic `visual-theme/<key>` tree. No change to legacy builds.
pub fn build_book_with_visual_theme(
    req: &BuildRequest,
    selection: &BuildSelection,
    overrides: &ThemeOverrides,
) -> Result<BuildReport, PipelineError> {
    build_selected_with_theme(req, selection, Some(overrides), None)
}

fn build_selected_with_theme(
    req: &BuildRequest,
    selection: &BuildSelection,
    overrides: Option<&ThemeOverrides>,
    workspace_fingerprint: Option<&str>,
) -> Result<BuildReport, PipelineError> {
    let Some(edition) = selection.textbook_edition else {
        return build_optionally_themed(req, None, selection.sample.as_ref(), overrides, workspace_fingerprint);
    };
    let compiled = compile_textbook_edition(&req.book, edition)?;
    let id = match edition {
        TextbookEdition::Student => "student",
        TextbookEdition::Teacher => "teacher",
        TextbookEdition::AnswerBooklet => "answer-booklet",
    };
    let isolated = |root: &Path| root.join("textbook").join(id);
    let scoped = BuildRequest {
        book: compiled.book,
        out_dir: isolated(&req.out_dir),
        cache_dir: req.cache_dir.as_deref().map(isolated),
        ..req.clone()
    };
    build_optionally_themed(&scoped, Some(id), selection.sample.as_ref(), overrides, workspace_fingerprint)
}

fn build_optionally_themed(
    req: &BuildRequest,
    edition_id: Option<&str>,
    sample_override: Option<&SampleOptions>,
    overrides: Option<&ThemeOverrides>,
    workspace_fingerprint: Option<&str>,
) -> Result<BuildReport, PipelineError> {
    let Some(overrides) = overrides else {
        return build_book_internal(req, edition_id, sample_override, None, workspace_fingerprint, None, None, AnnotationPlacement::ChapterNotes, false, None);
    };
    let theme = BuildVisualTheme::resolve(req, overrides)?;
    let isolated = |root: &Path| root.join("visual-theme").join(&theme.key);
    let scoped = BuildRequest {
        out_dir: isolated(&req.out_dir),
        cache_dir: req.cache_dir.as_deref().map(isolated),
        ..req.clone()
    };
    build_book_internal(&scoped, edition_id, sample_override, Some(&theme), workspace_fingerprint, None, None, AnnotationPlacement::ChapterNotes, false, None)
}

fn build_book_internal(
    req: &BuildRequest,
    edition_id: Option<&str>,
    sample_override: Option<&SampleOptions>,
    visual_theme: Option<&BuildVisualTheme>,
    workspace_fingerprint: Option<&str>,
    attribution: Option<&PackageAttribution>,
    epub_volumes: Option<&[EpubVolume]>,
    pdf_annotations: AnnotationPlacement,
    local_quality: bool,
    whole: Option<&WholeBookEdition<'_>>,
) -> Result<BuildReport, PipelineError> {
    let start = Instant::now();
    if req.book.chapters.is_empty() {
        return Err(PipelineError::Empty("书籍没有可导出的章节".into()));
    }

    if pdf_annotations == AnnotationPlacement::BookEndnotes && !abf_export::typst_on_path() {
        return Err(ExportError::Layout("PDF book endnotes require a local Typst executable on PATH".into()).into());
    }

    // 切片须于所有产物、缓存和目录写入前成功。无效样章不能降级成整书。
    let legacy_sample = req.sample_chapters.map(|n| SampleOptions {
        limit: SampleLimit::Chapters(n), purchase_url: None, author_bio: None,
    });
    let sample_options = sample_override.or(legacy_sample.as_ref());
    let is_sample = sample_options.is_some();
    let purchase = sample_purchase(sample_options)?;
    let prepared = local_quality.then(|| local_quality::prepare_author(&req.book));
    let author_copy = prepared.as_ref().map_or(&req.book, |edition| &edition.book);
    let mut work = sample_options
        .map(|opts| sample::slice(author_copy, opts, purchase.as_ref()).map(|(book, _)| book))
        .transpose()?;
    // 学术引用：替换 `[@key]` 并追加「参考文献」章（不修改调用方的书稿）。
    if !req.citations.is_empty() {
        let mut cited = work.take().unwrap_or_else(|| author_copy.clone());
        abf_layout::apply_citations(&mut cited, &req.citations);
        work = Some(cited);
    }
    if let Some(attribution) = attribution {
        let mut attributed = work.take().unwrap_or_else(|| author_copy.clone());
        attribution.append_summary(&mut attributed);
        work = Some(attributed);
    }
    let book: &Book = work.as_ref().unwrap_or(author_copy);
    // First validate on the original in the public entry point above; only known
    // targets excluded by an explicit sample may disappear. Generated docs are flat.
    let epub_volumes = epub_volumes.map(|volumes| {
        let mut effective = volumes.to_vec();
        if is_sample {
            let ids: std::collections::BTreeSet<_> = book.chapters.iter().map(|c| c.id.as_str()).collect();
            for volume in &mut effective { volume.chapter_ids.retain(|id| ids.contains(id.as_str())); }
        }
        effective
    });
    if let Some(v) = &epub_volumes { let _ = EpubVolumeNav::new(book, v)?; }
    let base = if is_sample {
        format!("{}-sample", safe_name(&book.meta.title))
    } else {
        safe_name(&book.meta.title)
    };

    // 预设令牌 → 用户基准字号 → （精排模板或品类）模板覆盖；默认品类（novel）不改变任何产物。
    let bundle = resolve_bundle(req.template.as_deref(), req.category);
    let mut tokens = DesignTokens::from_preset(&req.preset);
    if let Some(bs) = req.base_font_size {
        tokens.base_font_size = bs;
    }
    let mut tokens = tokens.with_overrides(&bundle.tokens);
    if let Some(visual) = visual_theme {
        visual.apply(&mut tokens);
    }
    let settings = LayoutSettings {
        vertical: req.vertical || bundle.vertical,
        enable_ruby: req.enable_ruby,
        enable_bilingual: req.enable_bilingual,
    };
    let mut compiled = StyleCompiler
        .compile_with(&tokens, &settings, &bundle)
        .map_err(|e| PipelineError::Layout(format!("{e:?}")))?;
    if visual_theme.is_some() {
        // Static rule: user text is strictly validated and stored only as font-family tokens.
        compiled.css.push_str("\nbody h1, body h2, body h3, body h4, body h5, body h6 { font-family: var(--abf-font-sans); }\n");
    }
    let title_page = req.title_page.unwrap_or(bundle.title_page);
    // `inject_typography = false` 时导出原始内容（不注入任何排版 CSS）。
    let export_css = if req.inject_typography {
        compiled.css.clone()
    } else {
        String::new()
    };

    let need_epub = req.formats.contains(&ExportFormat::Epub);
    // Audience filtering already precedes this path. Citation appendices and
    // promotional samples retain their existing projections and cache identities.
    let answer_booklet_layout = need_epub && edition_id == Some("answer-booklet")
        && !is_sample && req.citations.is_empty();
    let need_pdf = req.formats.contains(&ExportFormat::Pdf);
    // Bind figures to the exact derived publication IR after the conservative NFC pass.
    // A stale anchor never moves to another paragraph or generates a placeholder.
    let whole_audit = if let Some(edition) = whole {
        abf_export::validate_whole_book_edition(book, &settings, edition, true)?;
        Some(local_quality::whole_book_audit(edition).map_err(|error| PipelineError::Layout(error.to_string()))?)
    } else { None };
    let (quality, editorial) = if let Some(prepared) = &prepared {
        if !(need_epub || need_pdf) {
            return Err(PipelineError::Layout("Local quality needs an EPUB or PDF output format.".into()));
        }
        let (presentation, editorial) = local_quality::make_plan(book, need_epub && req.inject_typography && whole.is_none(), need_pdf);
        let mut report = local_quality::make_report(&req.book, book, prepared.audit.clone(), presentation, req.commercial)
            .map_err(|error| PipelineError::Layout(error.to_string()))?;
        report.whole_book = whole_audit;
        if !report.preflight_errors.is_empty() {
            return Err(PipelineError::Layout(format!("Local quality preflight: {}", report.preflight_errors.join(", "))));
        }
        (Some(report), editorial)
    } else { (None, None) };
    // No output directory, renderer or shared cache is touched until plan and gates succeed.
    let quality_dir = quality.as_ref().map(|r| local_quality::create_fresh_output(&req.out_dir, &r.source_fingerprint)).transpose()?;
    let out_dir = quality_dir.as_deref().unwrap_or(&req.out_dir);
    if quality_dir.is_none() { std::fs::create_dir_all(out_dir)?; }
    let incomplete = quality.as_ref().map(|_| out_dir.join("INCOMPLETE"));
    if let Some(path) = &incomplete {
        use std::io::Write;
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)?
            .write_all(b"Publication build did not complete. Do not distribute artifacts in this folder.\n")?;
    }
    let quality_audit = quality.as_ref().map(|_| out_dir.join("quality-audit.json"));
    let epub_path = out_dir.join(format!("{base}.epub"));
    let pdf_path = out_dir.join(format!("{base}.pdf"));
    let rights_path = attribution.map(|_| out_dir.join(format!("{base}.rights.html")));

    // 章节级指纹与聚合指纹：正文 + 编译后的样式（涵盖预设 / 字号 / 品类 / 模板 / 版面）+
    // 影响产物的开关，任一变化都不命中旧缓存。
    let fps: Vec<String> = book.chapters.iter().map(chapter_fingerprint).collect();
    let ty_tag = if req.inject_typography { "ty1" } else { "ty0" };
    let style_fp = abf_ir::content_fingerprint(compiled.css.as_bytes());
    let channel_tag = req.channel.map(|c| c.id()).unwrap_or("none");
    let sample_tag = req.sample_chapters.unwrap_or(0);
    let mut cache_input = format!(
        "{ty_tag}|{style_fp}|{}|{}|{}|{channel_tag}|{sample_tag}|{}",
        req.colophon, title_page, req.language, fps.join("|")
    );
    if let Some(id) = edition_id {
        // 版次标识和完整的过滤后 IR（包括译文、块类型、元数据）分别参与缓存。
        // 不把完整原稿/被移除的内容写入缓存。
        let ir = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|textbook-edition|");
        cache_input.push_str(id);
        cache_input.push('|');
        cache_input.push_str(&abf_ir::content_fingerprint(&ir));
    }
    if answer_booklet_layout { cache_input.push_str("|answer-booklet-layout-v1"); }
    if let Some(opts) = sample_options {
        let fingerprint = serde_json::to_vec(&(opts, book))
            .map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|publication-sample-v1|");
        if purchase.is_some() {
            cache_input.push_str("|publisher-purchase-link-v1|");
        }
        cache_input.push_str(&abf_ir::content_fingerprint(&fingerprint));
    }
    if let Some(visual) = visual_theme {
        let ir = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|visual-theme-v1|");
        cache_input.push_str(&visual.key);
        cache_input.push('|');
        cache_input.push_str(&abf_ir::content_fingerprint(&ir));
    }
    if let Some(effective_config) = workspace_fingerprint {
        let ir = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|workspace-member-v1|");
        cache_input.push_str(effective_config);
        cache_input.push('|');
        cache_input.push_str(&abf_ir::content_fingerprint(&ir));
    }
    if let Some(attribution) = attribution {
        let ir = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|package-credit-v1|");
        cache_input.push_str(&attribution.key);
        cache_input.push('|');
        cache_input.push_str(&abf_ir::content_fingerprint(&ir));
    }
    if let Some(volumes) = &epub_volumes {
        let chapter_ids: Vec<_> = book.chapters.iter().map(|chapter| chapter.id.as_str()).collect();
        let grouping = serde_json::to_vec(&(volumes, chapter_ids)).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|epub-volume-nav-v1|");
        cache_input.push_str(&abf_ir::content_fingerprint(&grouping));
    }
    if pdf_annotations == AnnotationPlacement::BookEndnotes {
        let publication = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|pdf-book-endnotes-v1|");
        cache_input.push_str(&abf_ir::content_fingerprint(&publication));
    }
    if let Some(report) = &quality {
        let formats: Vec<_> = req.formats.iter().map(ExportFormat::extension).collect();
        let data = serde_json::to_vec(&(report, book, &editorial, formats, req.commercial))
            .map_err(|error| PipelineError::Layout(error.to_string()))?;
        cache_input.push_str("|local-quality|");
        cache_input.push_str(report.version);
        cache_input.push('|');
        cache_input.push_str(&abf_ir::content_fingerprint(&data));
    }
    if req.heading_policy == HeadingPolicy::MarkdownAtxHierarchy {
        let ir = serde_json::to_vec(book).map_err(|e| PipelineError::Layout(e.to_string()))?;
        cache_input.push_str("|markdown-atx-v1|");
        cache_input.push_str(&abf_ir::content_fingerprint(&ir));
    }
    if req.section_navigation {
        cache_input.push_str("|section-navigation-v1");
    }
    let cover_options = CoverOptions {
        width: req.cover_w,
        height: req.cover_h,
        palette: CoverPalette::from_index(req.palette),
        pattern: req.pattern,
        title_wrap: 7,
    };
    let mut cover_svg = match visual_theme {
        Some(visual) => visual.variables.cover(&book.meta, &cover_options),
        None => render_cover(&book.meta, &cover_options),
    };
    if is_sample {
        sample::watermark_cover(&mut cover_svg, req.cover_w, req.cover_h);
    }
    let cover_path = out_dir.join(format!("{base}.cover.svg"));
    // 每次精校的缓存已按运行目录隔离，快照标识只绑定稳定的导出根目录。
    let destination = std::fs::canonicalize(&req.out_dir)?;
    let epub = need_epub.then_some(epub_path.as_path());
    let pdf = need_pdf.then_some(pdf_path.as_path());
    let prefix = export_cache_key::request_prefix(
        req, req.heading_policy, req.section_navigation, &destination, &compiled, &cover_svg,
        (need_epub, need_pdf),
    );
    cache_input.push_str(&prefix);
    let combined = abf_ir::content_fingerprint(cache_input.as_bytes());
    let (cache, fresh) = if let Some(primary) = epub.or(pdf) {
        let cache_dir = if local_quality { out_dir.join(".abf-cache") }
            else { req.cache_dir.clone().unwrap_or_else(|| out_dir.join(".abf-cache")) };
        let mut cache = IncrementalCache::open(&cache_dir)?;
        let prefix = format!("{combined}:");
        let observed = match cache.entry("book") {
            Some(entry) if rights_path.as_ref().is_none_or(|p| p.is_file()) =>
                export_cache_key::receipt(&prefix, epub, pdf, Some(&entry.fingerprint))?,
            _ => None,
        };
        let fresh = observed.is_some_and(|fingerprint| cache.is_fresh("book", &fingerprint));
        let primary = destination.join(primary.file_name().expect("generated artifact has a name"));
        (Some((cache, prefix, primary)), fresh)
    } else {
        (None, false)
    };
    std::fs::write(&cover_path, &cover_svg)?;
    if let (Some(credits), Some(path)) = (attribution, rights_path.as_ref()) {
        std::fs::write(path, credits.rights_page(&book.meta.title))?;
    }

    // 全书美术指导 + 三级成本路由 + 全套外壳视觉资产。
    let unthemed_sheet;
    let sheet = if let Some(visual) = visual_theme {
        visual.variables.stylesheet()
    } else {
        unthemed_sheet = style_sheet(&ArtBrief {
            title: book.meta.title.clone(),
            author: book.meta.author.clone(),
            genre: req.art_direction.clone(),
            palette_index: req.palette,
        });
        &unthemed_sheet
    };
    let tier = CostTier::parse(&req.cost_tier).unwrap_or(CostTier::L0);
    let route = route_plan(&RouteRequest {
        tier,
        chapter_count: book.chapters.len(),
        commercial: req.commercial,
        allow_noncommercial: req.allow_noncommercial,
    });

    let mut artworks: Vec<PathBuf> = Vec::new();
    if req.emit_artwork {
        let artwork_root = if is_sample {
            out_dir.join(format!("{base}.assets"))
        } else {
            out_dir.to_path_buf()
        };
        let visual_dir = artwork_root.join("visual");
        std::fs::create_dir_all(&visual_dir)?;
        let titles: Vec<String> = book.chapters.iter().map(|c| c.title.clone()).collect();
        let art = match visual_theme {
            Some(visual) => visual.variables.artwork(None, None, &titles),
            None => render_book_artwork(sheet, None, None, &titles),
        };
        artworks.push(write_svg(&visual_dir, "volume-opening.svg", &art.volume_opening)?);
        for (i, svg) in art.banners.iter().enumerate() {
            artworks.push(write_svg(&visual_dir, &format!("banner-{i:03}.svg"), svg)?);
        }
        for (i, svg) in art.dividers.iter().enumerate() {
            artworks.push(write_svg(&visual_dir, &format!("divider-{i}.svg"), svg)?);
        }
        for (i, svg) in art.endpieces.iter().enumerate() {
            artworks.push(write_svg(&visual_dir, &format!("endpiece-{i}.svg"), svg)?);
        }
        // 宣发物料五件套（电商主图 / 详情长图 / 社媒分享 / 有声书方图 / Banner）。
        let promo_dir = artwork_root.join("promo");
        std::fs::create_dir_all(&promo_dir)?;
        let kit = match visual_theme {
            Some(visual) => visual.variables.promo(&book.meta),
            None => abf_visual::render_promo_kit(&book.meta, sheet),
        };
        for item in &kit.items {
            artworks.push(write_svg(&promo_dir, &format!("{}.svg", item.id), &item.svg)?);
        }
    }

    let mut report = BuildReport {
        book_title: book.meta.title.clone(),
        chapters: book.chapters.len(),
        blocks: book.total_blocks(),
        chapters_ingested: req.chapters_ingested,
        source_encoding: req.source_encoding.clone(),
        cache_hit: fresh,
        changed_chapters: if fresh { 0 } else { req.book.chapters.len() },
        cover: Some(cover_path.clone()),
        artworks,
        cost_tier: tier.as_str().to_string(),
        estimated_cost_micros: route.total_cost_micros,
        epub: need_epub.then(|| epub_path.clone()),
        pdf: need_pdf.then(|| pdf_path.clone()),
        elapsed_ms: 0,
        output_dir: out_dir.to_path_buf(),
        local_quality: quality.clone(),
        quality_audit: quality_audit.clone(),
    };

    if fresh {
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }

    if need_epub {
        let exp = EpubExporter::new(
            export_css.clone(),
            compiled.body_class.clone(),
            settings.clone(),
            req.language.clone(),
        );
        let exp = exp
            .with_colophon(req.colophon)
            .with_title_page(title_page)
            .with_channel(req.channel)
            .with_accessibility(abf_export::AccessibilityMetadata::for_book(
                &req.book.meta.title,
            ));
        if req.section_navigation {
            exp.export_with_section_navigation(book, Some(&cover_svg), &epub_path)?;
        } else if let Some(edition) = whole {
            exp.export_with_whole_book_edition(book, Some(&cover_svg), purchase.as_slice(),
                epub_volumes.as_deref().unwrap_or(&[]), edition, &epub_path)?;
        } else if let Some(edition) = &editorial {
            exp.export_with_editorial_presentation(book, Some(&cover_svg), purchase.as_slice(), edition,
                epub_volumes.as_deref().unwrap_or(&[]), &epub_path)?;
        } else if answer_booklet_layout {
            exp.export_answer_booklet(book, Some(&cover_svg), purchase.as_slice(), req.inject_typography, &epub_path)?;
        } else if let Some(volumes) = &epub_volumes {
            exp.export_with_volumes(book, Some(&cover_svg), purchase.as_slice(), volumes, &epub_path)?;
        } else {
            exp.export_with_links(book, Some(&cover_svg), purchase.as_slice(), &epub_path)?;
        }
    }
    if need_pdf {
        let exp = PdfExporter::new(
            tokens.clone(),
            export_css,
            compiled.body_class.clone(),
            settings.clone(),
            req.language.clone(),
        )
        .with_title_page(title_page);
        exp.export_with_annotations(book, &pdf_path, pdf_annotations)?;
    }

    if let (Some(path), Some(report)) = (quality_audit.as_ref(), quality.as_ref()) {
        use std::io::Write;
        let bytes = serde_json::to_vec_pretty(report).map_err(|error| PipelineError::Layout(error.to_string()))?;
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(&bytes)?;
    }

    if let Some((mut cache, prefix, primary)) = cache {
        if let Some(fingerprint) = export_cache_key::receipt(&prefix, epub, pdf, None)? {
            for (i, fp) in fps.iter().enumerate() {
                cache.mark(format!("chapter-{i}"), fp, "");
            }
            cache.mark("book", fingerprint, primary.display().to_string());
            cache.save()?;
        }
    }

    // 导出历史 + 不可变快照（失败不影响构建结果）。
    let mut files: Vec<PathBuf> = vec![cover_path.clone()];
    if let Some(path) = rights_path {
        files.push(path);
    }
    let mut formats: Vec<String> = Vec::new();
    if need_epub {
        files.push(epub_path.clone());
        formats.push("epub".into());
    }
    if need_pdf {
        files.push(pdf_path.clone());
        formats.push("pdf".into());
    }
    let entry = abf_project::history::HistoryEntry {
        snapshot: combined.clone(),
        timestamp: 0,
        title: book.meta.title.clone(),
        formats,
        files: files
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect(),
        chapters: book.chapters.len(),
        blocks: book.total_blocks(),
        elapsed_ms: start.elapsed().as_millis() as u64,
    };
    let _ = abf_project::history::record_export(out_dir, entry, &files);
    // Remove only our freshly allocated sentinel, after outputs, audit and cache succeed.
    if let Some(marker) = incomplete { std::fs::remove_file(marker)?; }

    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

fn preset_name(p: StylePreset) -> &'static str {
    match p {
        StylePreset::Simple => "simple",
        StylePreset::Literary => "literary",
        StylePreset::Business => "business",
        StylePreset::Classic => "classic",
    }
}

fn parse_pattern(s: &str) -> PatternKind {
    match s.to_ascii_lowercase().as_str() {
        "shanshui" => PatternKind::ShanShui,
        "rough" => PatternKind::Rough,
        _ => PatternKind::Geo,
    }
}

/// 从 Bookfile 构建。
pub fn build_from_bookfile(path: &Path) -> Result<BuildReport, PipelineError> {
    build_from_bookfile_selected(path, &BuildSelection::default())
}

/// 从同一 Bookfile 显式导出一个教材版本；无需改变既有工程文件。
pub fn build_from_bookfile_with_textbook_edition(
    path: &Path,
    edition: TextbookEdition,
) -> Result<BuildReport, PipelineError> {
    build_from_bookfile_selected(path, &BuildSelection {
        textbook_edition: Some(edition), sample: None,
    })
}

/// 从 Bookfile 读取工程，按调用方显式选择覆盖样章或教材版次。
pub fn build_from_bookfile_selected(
    path: &Path,
    selection: &BuildSelection,
) -> Result<BuildReport, PipelineError> {
    load_bookfile_with_theme(path, selection, None)
}

/// Use the existing Bookfile; the caller supplies a theme without changing its schema.
pub fn build_from_bookfile_with_visual_theme(
    path: &Path,
    selection: &BuildSelection,
    overrides: &ThemeOverrides,
) -> Result<BuildReport, PipelineError> {
    load_bookfile_with_theme(path, selection, Some(overrides))
}

/// Build a registered member using Workspace defaults, Series defaults, then
/// explicit Bookfile values. Does not write either configuration file.
pub fn build_from_workspace(workspace_path: &Path, book_id: &str) -> Result<BuildReport, PipelineError> {
    build_from_workspace_selected(workspace_path, book_id, &BuildSelection::default())
}

/// Same as build_from_workspace, with optional edition/sample controls.
pub fn build_from_workspace_selected(
    workspace_path: &Path,
    book_id: &str,
    selection: &BuildSelection,
) -> Result<BuildReport, PipelineError> {
    let workspace_path = std::fs::canonicalize(workspace_path)?;
    let workspace = Workspace::load(&workspace_path)?;
    let member = workspace.resolve_book(book_id)?;
    let root = workspace_path.parent().ok_or_else(|| PipelineError::UnsafeWorkspacePath(workspace_path.clone()))?;
    let base = member.bookfile_path.parent().ok_or_else(|| PipelineError::UnsafeWorkspacePath(member.bookfile_path.clone()))?;
    let output = workspace_build::output(base, book_id)?;
    let effective_config = serde_json::to_vec(&member.bookfile).map_err(|e| PipelineError::Layout(e.to_string()))?;
    let fingerprint = abf_ir::content_fingerprint(&effective_config);
    build_effective_bookfile(&member.bookfile, base, BookfileBuildScope {
        output, workspace_root: Some(root), workspace_fingerprint: Some(&fingerprint),
    }, selection, None)
}

fn load_bookfile_with_theme(
    path: &Path,
    selection: &BuildSelection,
    visual_theme: Option<&ThemeOverrides>,
) -> Result<BuildReport, PipelineError> {
    let bf = Bookfile::load_validated(path)?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    build_effective_bookfile(&bf, base, BookfileBuildScope {
        output: base.join("output"), workspace_root: None, workspace_fingerprint: None,
    }, selection, visual_theme)
}

struct BookfileBuildScope<'a> {
    output: PathBuf,
    workspace_root: Option<&'a Path>,
    workspace_fingerprint: Option<&'a str>,
}

fn build_effective_bookfile(
    bf: &Bookfile,
    base_dir: &Path,
    scope: BookfileBuildScope<'_>,
    selection: &BuildSelection,
    visual_theme: Option<&ThemeOverrides>,
) -> Result<BuildReport, PipelineError> {
    let req = prepare_bookfile_request(bf, base_dir, &scope, None)?;
    build_selected_with_theme(&req, selection, visual_theme, scope.workspace_fingerprint)
}

fn prepare_bookfile_request(
    bf: &Bookfile,
    base_dir: &Path,
    scope: &BookfileBuildScope<'_>,
    mut bounded: Option<&mut batch_release::EditionInputs>,
) -> Result<BuildRequest, PipelineError> {
    let mut book = Book::new(BookMeta {
        title: bf.book.title.clone(),
        author: bf.book.author.clone(),
        language: bf.book.language.clone(),
        description: bf.book.description.clone(),
        subtitle: bf.book.subtitle.clone(),
        publisher: bf.book.publisher.clone(),
        isbn: bf.book.isbn.clone(),
        publish_date: bf.book.publish_date.clone(),
        rights: bf.book.rights.clone(),
        subject: bf.book.subject.clone(),
        series_name: bf.book.series_name.clone(),
        series_index: bf.book.series_index.clone(),
    });

    let mut ingested = 0usize;
    let mut encoding = None;
    for entry in &bf.chapters {
        let out = if let Some(inputs) = bounded.as_deref_mut() {
            inputs.chapter(base_dir, entry.source.trim())?
        } else {
            let p = workspace_build::input(base_dir, scope.workspace_root, entry.source.trim())?;
            ingest(&p)?
        };
        if encoding.is_none() {
            encoding = out.encoding.as_ref().map(|g| g.label.to_string());
        }
        for mut ch in out.book.chapters {
            if let Some(t) = &entry.title {
                if ch.title.is_empty() || ch.title == "正文" {
                    ch.title = t.clone();
                }
            }
            book.push(ch);
        }
        ingested += 1;
    }
    if book.chapters.is_empty() && bounded.is_none() {
        return Err(PipelineError::Empty("Bookfile 未配置有效章节来源".into()));
    }
    // 双语对照开启时做原文/译文段配对（保守启发式，未配对的保持原样）。
    if bf.layout.enable_bilingual {
        abf_ingest::pair_bilingual(&mut book);
    }

    let formats = bf
        .export
        .formats
        .iter()
        .map(|f| {
            if f.eq_ignore_ascii_case("pdf") {
                ExportFormat::Pdf
            } else {
                ExportFormat::Epub
            }
        })
        .collect();

    // 学术引用：读取 `[assets] bibliography` 指向的 BibTeX 文件（可选）。
    let citations = match &bf.assets.bibliography {
        Some(rel) if !rel.trim().is_empty() => {
            let src = if let Some(inputs) = bounded.as_deref_mut() {
                inputs.bibliography(base_dir, rel.trim())?
            } else {
                let bib_path = workspace_build::input(base_dir, scope.workspace_root, rel.trim())?;
                std::fs::read_to_string(&bib_path).map_err(|e| {
                    PipelineError::Citation(format!("读取 BibTeX 失败 {}: {e}", bib_path.display()))
                })?
            };
            abf_layout::parse_bibtex(&src)
        }
        _ => Vec::new(),
    };

    Ok(BuildRequest {
        book,
        preset: preset_name(bf.style.preset).to_string(),
        base_font_size: Some(bf.style.base_font_size),
        category: bf.style.category,
        template: bf.style.template.clone(),
        title_page: bf.style.title_page,
        language: bf.book.language.clone().unwrap_or_else(|| "zh-CN".into()),
        vertical: bf.layout.vertical,
        enable_ruby: bf.layout.enable_ruby,
        enable_bilingual: bf.layout.enable_bilingual,
        formats,
        out_dir: scope.output.clone(),
        cache_dir: None,
        palette: bf.visual.palette,
        cover_w: bf.visual.width,
        cover_h: bf.visual.height,
        pattern: parse_pattern(&bf.visual.pattern),
        art_direction: bf.visual.art_direction.clone(),
        cost_tier: bf.visual.cost_tier.clone(),
        commercial: bf.visual.commercial,
        allow_noncommercial: bf.visual.allow_noncommercial,
        emit_artwork: bf.visual.emit_artwork,
        inject_typography: bf.export.inject_typography,
        colophon: bf.export.colophon,
        channel: bf
            .export
            .channel
            .as_deref()
            .and_then(Channel::parse),
        sample_chapters: bf.export.sample_chapters,
        citations,
        source_encoding: encoding,
        chapters_ingested: ingested,
        heading_policy: HeadingPolicy::Legacy,
        section_navigation: false,
    })
}

/// 单文件快速构建。
#[allow(clippy::too_many_arguments)]
pub fn build_from_input(
    input: &Path,
    out_dir: &Path,
    formats: Vec<ExportFormat>,
    preset: &str,
    category: Category,
    template: Option<&str>,
    channel: Option<Channel>,
    sample_chapters: Option<usize>,
    citations: Vec<abf_layout::BibEntry>,
) -> Result<BuildReport, PipelineError> {
    build_from_input_selected(
        input, out_dir, formats, preset, category, template, channel, sample_chapters,
        citations, &BuildSelection::default(),
    )
}

/// 单文件转换并显式选择样章或教材版次。
#[allow(clippy::too_many_arguments)]
pub fn build_from_input_selected(
    input: &Path,
    out_dir: &Path,
    formats: Vec<ExportFormat>,
    preset: &str,
    category: Category,
    template: Option<&str>,
    channel: Option<Channel>,
    sample_chapters: Option<usize>,
    citations: Vec<abf_layout::BibEntry>,
    selection: &BuildSelection,
) -> Result<BuildReport, PipelineError> {
    build_from_input_selected_with_headings(
        input, out_dir, formats, preset, category, template, channel, sample_chapters,
        citations, selection, HeadingPolicy::Legacy, false,
    )
}

pub fn build_from_input_with_heading_policy(
    input: &Path, out_dir: &Path, formats: Vec<ExportFormat>, preset: &str, policy: HeadingPolicy,
) -> Result<BuildReport, PipelineError> {
    build_from_input_with_heading_options(input, out_dir, formats, preset, policy, false)
}

pub fn build_from_input_with_heading_options(
    input: &Path, out_dir: &Path, formats: Vec<ExportFormat>, preset: &str,
    policy: HeadingPolicy, section_navigation: bool,
) -> Result<BuildReport, PipelineError> {
    build_from_input_selected_with_headings(
        input, out_dir, formats, preset, Category::Novel, None, None, None, Vec::new(),
        &BuildSelection::default(), policy, section_navigation,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_from_input_selected_with_headings(
    input: &Path, out_dir: &Path, formats: Vec<ExportFormat>, preset: &str,
    category: Category, template: Option<&str>, channel: Option<Channel>,
    sample_chapters: Option<usize>, citations: Vec<abf_layout::BibEntry>,
    selection: &BuildSelection, policy: HeadingPolicy, section_navigation: bool,
) -> Result<BuildReport, PipelineError> {
    if section_navigation && (policy != HeadingPolicy::MarkdownAtxHierarchy || formats.as_slice() != [ExportFormat::Epub]) {
        return Err(PipelineError::Layout("Section navigation requires --heading-policy markdown-atx-hierarchy and EPUB-only output".into()));
    }
    let out = ingest_with_heading_policy(input, policy)?;
    if section_navigation { EpubExporter::validate_section_navigation(&out.book)?; }
    let out_dir = match policy {
        HeadingPolicy::Legacy => out_dir.to_path_buf(),
        HeadingPolicy::MarkdownAtxHierarchy => out_dir.join("markdown-atx-hierarchy"),
    };
    let out_dir = if section_navigation { out_dir.join("section-navigation") } else { out_dir };
    let encoding = out.encoding.as_ref().map(|g| g.label.to_string());
    let req = BuildRequest {
        book: out.book,
        heading_policy: policy,
        section_navigation,
        preset: preset.to_string(),
        category,
        template: template.map(str::to_string),
        language: "zh-CN".into(),
        formats,
        out_dir,
        channel,
        sample_chapters,
        citations,
        source_encoding: encoding,
        chapters_ingested: 1,
        ..BuildRequest::default()
    };
    build_book_selected(&req, selection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, Chapter};

    fn sample_book() -> Book {
        let mut b = Book::new(BookMeta {
            title: "管线测试".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![Block::heading(2, "第一章"), Block::paragraph("正文。")];
        b.push(ch);
        b
    }

    fn temp_out(tag: &str) -> PathBuf {
        let mut d = std::env::temp_dir();
        d.push(format!("abf_pipe_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn epub_contains(path: &Path, phrase: &str) -> bool {
        use std::io::Read;
        let f = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).unwrap();
            if ![".xhtml", ".svg", ".opf"].iter().any(|extension| file.name().ends_with(extension)) {
                continue;
            }
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            if text.contains(phrase) {
                return true;
            }
        }
        false
    }

    #[test]
    fn textbook_editions_filter_real_epub_and_never_reuse_other_edition_output() {
        let out = temp_out("textbook-editions");
        let mut book = sample_book();
        book.chapters[0].blocks.extend([
            Block::exercise("【习题】student-question"),
            Block::exercise("【答案】private-answer"),
            Block::paragraph("【教师】teacher-note"),
        ]);
        let mut private = Chapter::new("private", "teacher-asset-title");
        private.push(Block::paragraph("【教师用】hidden-chapter"));
        book.push(private);
        let req = BuildRequest {
            book,
            out_dir: out.join("exports"),
            cache_dir: Some(out.join("cache")),
            ..BuildRequest::default()
        };

        let ordinary = build_book(&req).unwrap();
        let ordinary_path = ordinary.epub.as_ref().unwrap();
        assert!(ordinary_path.starts_with(&req.out_dir));
        assert!(epub_contains(ordinary_path, "private-answer"));
        let teacher = build_with_textbook_edition(&req, TextbookEdition::Teacher).unwrap();
        let student = build_with_textbook_edition(&req, TextbookEdition::Student).unwrap();
        let answers = build_with_textbook_edition(&req, TextbookEdition::AnswerBooklet).unwrap();
        let teacher_path = teacher.epub.as_ref().unwrap();
        let student_path = student.epub.as_ref().unwrap();
        let answers_path = answers.epub.as_ref().unwrap();

        assert!(teacher_path.starts_with(req.out_dir.join("textbook/teacher")));
        assert!(student_path.starts_with(req.out_dir.join("textbook/student")));
        assert!(answers_path.starts_with(req.out_dir.join("textbook/answer-booklet")));
        assert!(epub_contains(teacher_path, "teacher-note"));
        assert!(epub_contains(student_path, "student-question"));
        assert!(!epub_contains(student_path, "private-answer"));
        assert!(!epub_contains(student_path, "teacher-note"));
        assert!(!epub_contains(student_path, "teacher-asset-title"));
        assert!(student.artworks.iter().all(|p| !std::fs::read_to_string(p).unwrap().contains("teacher-asset-title")));
        assert!(epub_contains(answers_path, "private-answer"));
        assert!(!epub_contains(answers_path, "student-question"));
        assert!(!epub_contains(answers_path, "teacher-note"));
        assert!(!epub_contains(answers_path, "teacher-asset-title"));
        assert!(epub_contains(answers_path, "abf-answer-opening"));
        assert!(epub_contains(answers_path, "<ul class=\"abf-answer-list\">"));
        assert!(!epub_contains(student_path, "abf-answer-list"));
        assert!(build_with_textbook_edition(&req, TextbookEdition::AnswerBooklet).unwrap().cache_hit);
        assert!(epub_contains(ordinary_path, "teacher-note"));
        assert!(!student.cache_hit);
        assert!(build_with_textbook_edition(&req, TextbookEdition::Student).unwrap().cache_hit);
        assert!(build_with_textbook_edition(&req, TextbookEdition::Teacher).unwrap().cache_hit);
    }

    #[test]
    fn invalid_textbook_marker_does_not_create_an_output_directory() {
        let out = temp_out("textbook-invalid");
        let mut book = sample_book();
        book.chapters[0].blocks.push(Block::paragraph("exercise\n【答案】private-answer"));
        let req = BuildRequest { book, out_dir: out.clone(), ..BuildRequest::default() };
        assert!(matches!(
            build_with_textbook_edition(&req, TextbookEdition::Student),
            Err(PipelineError::Textbook(_))
        ));
        assert!(!out.exists());
    }

    #[test]
    fn percentage_sample_contains_only_fitting_blocks_and_owns_its_output() {
        let out = temp_out("sample-percent");
        let mut book = sample_book();
        book.meta.author = Some("Example Author".into());
        book.meta.rights = Some("Example Rights".into());
        book.meta.isbn = Some("9780306406157".into());
        book.chapters[0].blocks = vec![
            Block::paragraph("sample-content"),
            Block::paragraph("exclusive-unreleased-material-which-must-not-leak"),
        ];
        let req = BuildRequest { book, out_dir: out.clone(), ..BuildRequest::default() };
        let ordinary = build_book(&req).unwrap();
        let selection = BuildSelection {
            sample: Some(SampleOptions {
                limit: SampleLimit::Percent(50),
                purchase_url: Some("https://book.example/buy?one=1&two=2".into()),
                author_bio: None,
            }),
            ..BuildSelection::default()
        };
        let report = build_book_selected(&req, &selection).unwrap();
        let file = report.epub.as_ref().unwrap();
        assert!(file.file_name().unwrap().to_string_lossy().ends_with("-sample.epub"));
        assert_ne!(Some(file), ordinary.epub.as_ref());
        assert!(epub_contains(file, "sample-content"));
        assert!(epub_contains(file, "试读样章"));
        assert!(epub_contains(file, "作者：Example Author"));
        assert!(epub_contains(file, "版权：Example Rights"));
        assert!(epub_contains(file, "购买正版：https://book.example/buy?one=1&amp;two=2"));
        assert!(epub_contains(file, r#"<a href="https://book.example/buy?one=1&amp;two=2" rel="external noreferrer">购买完整版</a>"#));
        assert!(!epub_contains(ordinary.epub.as_ref().unwrap(), "https://book.example/buy"));
        assert!(build_book_selected(&req, &selection).unwrap().cache_hit);
        assert!(!epub_contains(file, "exclusive-unreleased-material"));
        assert!(!epub_contains(file, "9780306406157"));
        assert!(epub_contains(ordinary.epub.as_ref().unwrap(), "exclusive-unreleased-material"));
        assert!(std::fs::read_to_string(report.cover.as_ref().unwrap()).unwrap().contains("试读样章"));
        assert!(report.artworks.iter().all(|p| !p.starts_with(out.join("visual"))));
    }

    #[test]
    fn invalid_sample_never_falls_back_to_a_complete_export() {
        let out = temp_out("sample-invalid");
        let req = BuildRequest {
            book: sample_book(), out_dir: out.clone(), sample_chapters: Some(1),
            ..BuildRequest::default()
        };
        assert!(matches!(build_book(&req), Err(PipelineError::Sample(SampleError::ChapterCount(1)))));
        let unsafe_purchase = BuildSelection {
            sample: Some(SampleOptions {
                limit: SampleLimit::Percent(50),
                purchase_url: Some("javascript:alert(1)".into()),
                author_bio: None,
            }),
            ..BuildSelection::default()
        };
        assert!(matches!(
            build_book_selected(&req, &unsafe_purchase),
            Err(PipelineError::Sample(SampleError::InvalidPurchaseUrl))
        ));
        assert!(!out.exists());
        let selection = BuildSelection {
            sample: Some(SampleOptions { limit: SampleLimit::Percent(1), purchase_url: None, author_bio: None }),
            ..BuildSelection::default()
        };
        assert!(matches!(build_book_selected(&req, &selection), Err(PipelineError::Sample(SampleError::EmptyPreview))));
        assert!(!out.exists());
    }

    #[test]
    fn themed_epub_and_companion_assets_share_palette_and_isolated_cache() {
        use std::io::Read;
        let out = temp_out("visual-theme");
        let mut book = sample_book();
        book.meta.title = "Themed & <sample>".into();
        let req = BuildRequest {
            book, out_dir: out.join("export"), cache_dir: Some(out.join("cache")),
            ..BuildRequest::default()
        };
        let legacy = build_book(&req).unwrap();
        let legacy_path = legacy.epub.as_ref().unwrap();
        let legacy_bytes = std::fs::read(legacy_path).unwrap();
        let legacy_css = read_epub_css(legacy_path);
        let selection = BuildSelection::default();
        let overrides = ThemeOverrides {
            background: Some("#F3EEE0".into()),
            foreground: Some("#282A33".into()),
            accent: Some("#405381".into()),
            display_font: Some("Georgia,serif".into()),
            body_font: Some("Calibri,sans-serif".into()),
            motif: Some(Motif::Floral),
            ..ThemeOverrides::default()
        };
        let themed = build_book_with_visual_theme(&req, &selection, &overrides).unwrap();
        let epub = themed.epub.as_ref().unwrap();
        assert!(epub.starts_with(req.out_dir.join("visual-theme")));
        assert_ne!(epub, legacy_path);
        assert!(!themed.cache_hit);
        let css = read_epub_css(epub);
        for token in [
            "--abf-color-bg: #F3EEE0;", "--abf-color-text: #282A33;",
            "--abf-color-accent: #405381;", "--abf-font-serif: Calibri,sans-serif;",
            "--abf-font-sans: Georgia,serif;",
        ] {
            assert!(css.contains(token), "missing {token}");
        }
        assert!(css.contains("font-family: var(--abf-font-sans)"));
        assert!(!legacy_css.contains("#405381"));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(epub).unwrap()).unwrap();
        let mut packaged_cover = String::new();
        zip.by_name("OEBPS/images/cover.svg").unwrap().read_to_string(&mut packaged_cover).unwrap();
        assert_eq!(packaged_cover, std::fs::read_to_string(themed.cover.as_ref().unwrap()).unwrap());
        assert!(packaged_cover.contains("&amp; &lt;samp") && packaged_cover.contains("le&gt;"));
        assert!(packaged_cover.contains("#F3EEE0") && packaged_cover.contains("#282A33"));
        for file_name in ["volume-opening.svg", "banner-000.svg", "divider-0.svg", "ecommerce-main.svg"] {
            let path = themed.artworks.iter().find(|p| p.file_name().and_then(|n| n.to_str()) == Some(file_name)).unwrap();
            let artwork = std::fs::read_to_string(path).unwrap();
            assert!(artwork.contains("#405381") && artwork.contains("<ellipse"), "{file_name}");
            assert!(!artwork.contains("<script") && !artwork.contains("href="));
        }
        assert!(!packaged_cover.contains("<script") && !packaged_cover.contains("href="));
        let cache_scope = epub.parent().unwrap().file_name().unwrap();
        let cache_file = out.join("cache").join("visual-theme").join(cache_scope).join("abf-cache.json");
        assert!(cache_file.is_file());
        assert!(build_book_with_visual_theme(&req, &selection, &overrides).unwrap().cache_hit);

        let another = ThemeOverrides { accent: Some("#376040".into()), ..overrides };
        let alternate = build_book_with_visual_theme(&req, &selection, &another).unwrap();
        assert_ne!(alternate.epub.as_ref(), Some(epub));
        assert!(!alternate.cache_hit);
        assert!(std::fs::read_to_string(alternate.cover.as_ref().unwrap()).unwrap().contains("#376040"));
        assert_eq!(std::fs::read(legacy_path).unwrap(), legacy_bytes);
        assert!(build_book(&req).unwrap().cache_hit);
    }

    #[test]
    fn unsafe_or_low_contrast_theme_fails_before_any_output() {
        let out = temp_out("unsafe-theme");
        let req = BuildRequest { book: sample_book(), out_dir: out.clone(), ..BuildRequest::default() };
        let selection = BuildSelection::default();
        let injected = ThemeOverrides { accent: Some("url(https://bad.example)".into()), ..ThemeOverrides::default() };
        assert!(matches!(build_book_with_visual_theme(&req, &selection, &injected),
            Err(PipelineError::VisualTheme(_))));
        let unreadable = ThemeOverrides {
            background: Some("#FFFFFF".into()), foreground: Some("#FFFFFF".into()),
            ..ThemeOverrides::default()
        };
        assert!(matches!(build_book_with_visual_theme(&req, &selection, &unreadable),
            Err(PipelineError::VisualContrast { field: "foreground", .. })));
        assert!(!out.exists());
    }

    #[test]
    fn workspace_build_uses_effective_configuration_and_member_source_without_rewriting() {
        let helper = temp_out("workspace-member");
        let workspace = helper.join("Workspace.toml");
        let member = helper.join("books/member");
        std::fs::create_dir_all(&member).unwrap();
        let bookfile = member.join("Bookfile.toml");
        let text = r#"[defaults.book]
author = "Workspace Author"
publisher = "Workspace Publisher"
[defaults.style]
base_font_size = 17
[series.alpha]
name = "Alpha Series"
[series.alpha.defaults.book]
publisher = "Series Publisher"
[series.alpha.defaults.style]
template = "penguin-minimal"
base_font_size = 19
[[books]]
id = "first"
bookfile = "books/member/Bookfile.toml"
series = "alpha"
"#;
        let local = r#"[book]
title = "MemberBook"
[style]
base_font_size = 21
[visual]
emit_artwork = false
[assets]
bibliography = "refs.bib"
[[chapters]]
source = "manuscript.txt"
"#;
        let manuscript = "第一章 开始\n会员稿件独有的内容。参见 [@memberref]。\n";
        std::fs::write(&workspace, text).unwrap();
        std::fs::write(&bookfile, local).unwrap();
        std::fs::write(member.join("manuscript.txt"), manuscript).unwrap();
        std::fs::write(helper.join("manuscript.txt"), "workspace-root-shadow-text").unwrap();
        std::fs::write(member.join("refs.bib"), "@book{memberref, author={Member Reference}, title={Only Inside Member}, year={2020}}").unwrap();
        let build = build_from_workspace(&workspace, "first").unwrap();
        let epub = build.epub.as_ref().unwrap();
        let expected = std::fs::canonicalize(&member).unwrap().join("output/workspace/book-first/MemberBook.epub");
        assert_eq!(epub, &expected);
        assert!(!build.cache_hit);
        assert!(epub_contains(epub, "Workspace Author"));
        assert!(epub_contains(epub, "Series Publisher"));
        assert!(epub_contains(epub, "Alpha Series"));
        assert!(epub_contains(epub, "会员稿件独有的内容"));
        assert!(epub_contains(epub, "Only Inside Member"));
        assert!(!epub_contains(epub, "workspace-root-shadow-text"));
        let css = read_epub_css(epub);
        assert!(css.contains("--abf-base-size: 21px;"));
        assert!(css.contains("abf-tpl-penguin-minimal"));
        assert!(build_from_workspace(&workspace, "first").unwrap().cache_hit);
        assert_eq!(std::fs::read_to_string(&workspace).unwrap(), text);
        assert_eq!(std::fs::read_to_string(&bookfile).unwrap(), local);
        assert_eq!(std::fs::read_to_string(member.join("manuscript.txt")).unwrap(), manuscript);

        let ordinary = build_from_bookfile(&bookfile).unwrap();
        let ordinary_path = ordinary.epub.as_ref().unwrap();
        assert_eq!(ordinary_path, &member.join("output/MemberBook.epub"));
        assert!(!epub_contains(ordinary_path, "Series Publisher"));
        assert!(!read_epub_css(ordinary_path).contains("abf-tpl-penguin-minimal"));
        let base_bytes = std::fs::read(ordinary_path).unwrap();
        std::fs::write(&workspace, text.replace("Series Publisher", "Changed Publisher")).unwrap();
        let changed = build_from_workspace(&workspace, "first").unwrap();
        assert!(!changed.cache_hit);
        assert!(epub_contains(changed.epub.as_ref().unwrap(), "Changed Publisher"));
        std::fs::write(&workspace, text).unwrap();
        let restored = build_from_workspace(&workspace, "first").unwrap();
        assert!(!restored.cache_hit);
        assert!(epub_contains(restored.epub.as_ref().unwrap(), "Series Publisher"));
        assert_eq!(std::fs::read(ordinary_path).unwrap(), base_bytes);
    }

    #[test]
    fn workspace_build_rejects_chapter_outside_catalog_without_creating_output() {
        let helper = temp_out("workspace-outside-member");
        let root = helper.join("catalog");
        let book = root.join("member");
        std::fs::create_dir_all(&book).unwrap();
        let workspace = root.join("Workspace.toml");
        std::fs::write(&workspace, "[[books]]\nid = 'first'\nbookfile = 'member/Bookfile.toml'\n").unwrap();
        std::fs::write(book.join("Bookfile.toml"), "[book]\ntitle = 'MemberBook'\n[[chapters]]\nsource = '../../outside.txt'\n").unwrap();
        std::fs::write(helper.join("outside.txt"), "synthetic external text").unwrap();
        assert!(matches!(build_from_workspace(&workspace, "first"), Err(PipelineError::UnsafeWorkspacePath(_))));
        assert!(!book.join("output").exists());
    }

    fn fake_package_library(root: &Path) -> (LocalPackageLibrary, PackageKey) {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join("used.svg"), "<svg>SELECTED_PAYLOAD_NOT_EMBEDDED</svg>").unwrap();
        std::fs::write(root.join("private-unselected.svg"), "<svg>PRIVATE_PAYLOAD</svg>").unwrap();
        std::fs::write(root.join("nc.svg"), "<svg/>").unwrap();
        std::fs::write(root.join("local.svg"), "<svg/>").unwrap();
        std::fs::write(root.join("LICENSE.txt"), "License line 1\r\nLiteral [^9] <script> & \"quote\"\n  second line.\n").unwrap();
        std::fs::write(root.join("PRIVATE-NOTICE.txt"), "PRIVATE_UNSELECTED_NOTICE").unwrap();
        let manifest = serde_json::json!({
            "schema_version": 1, "id": "example-art", "version": "1.0.0", "kind": "asset",
            "files": [
                {"id":"used","path":"used.svg","kind":"vector","title":"Visible <b>Title</b>","creator":"Author & Team",
                 "source":"https://museum.example/item/42","license":"MIT","notice":"LICENSE.txt"},
                {"id":"private","path":"private-unselected.svg","kind":"vector","title":"UNSELECTED_PRIVATE_TITLE","creator":"Private Artist",
                 "source":"https://private.example/item","license":"MIT","notice":"PRIVATE-NOTICE.txt"},
                {"id":"nc","path":"nc.svg","kind":"vector","title":"Noncommercial item","creator":"Artist",
                 "source":"https://museum.example/item/43","license":"CC-BY-NC-4.0","notice":null},
                {"id":"local","path":"local.svg","kind":"vector","title":"Invalid source item","creator":"Artist",
                 "source":"https://host.example/resource?private-key=DO-NOT-PRINT","license":"CC-BY-4.0","notice":null},
            ]
        });
        std::fs::write(root.join("abf-package.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        let mut library = LocalPackageLibrary::default();
        let key = library.import_folder(root).unwrap();
        (library, key)
    }

    #[test]
    fn attribution_export_includes_only_selected_credits_and_exact_literal_notice() {
        let root = temp_out("package-rights");
        let (library, package) = fake_package_library(&root.join("assets"));
        let selected = PackageFileKey { package, file: "used".into() };
        let req = BuildRequest {
            book: sample_book(), commercial: true, out_dir: root.join("out"), cache_dir: Some(root.join("cache")),
            ..BuildRequest::default()
        };
        let ordinary = build_book(&req).unwrap();
        let ordinary_path = ordinary.epub.as_ref().unwrap();
        let ordinary_bytes = std::fs::read(ordinary_path).unwrap();
        let attributed = build_book_with_package_credits(&req, &library, &[selected.clone(), selected.clone()]).unwrap();
        let epub = attributed.publication.epub.as_ref().unwrap();
        assert!(epub.starts_with(req.out_dir.join("package-credits")));
        assert_ne!(epub, ordinary_path);
        assert!(epub_contains(epub, "素材权利说明"));
        assert!(epub_contains(epub, "Visible &lt;b&gt;Title&lt;/b&gt;"));
        assert!(epub_contains(epub, "https://museum.example/item/42"));
        assert!(epub_contains(epub, "MIT"));

        let rights = std::fs::read_to_string(&attributed.rights_page).unwrap();
        assert!(rights.contains("Literal [^9] &lt;script&gt; &amp; &quot;quote&quot;\n  second line."));
        assert!(rights.contains("License line 1&#13;\n"));
        for private in ["UNSELECTED_PRIVATE_TITLE", "private-unselected.svg", "PRIVATE_UNSELECTED_NOTICE",
            "PRIVATE_PAYLOAD", "https://private.example/item", "SELECTED_PAYLOAD_NOT_EMBEDDED", "<script>"] {
            assert!(!rights.contains(private));
            assert!(!epub_contains(epub, private));
        }
        assert_eq!(rights.matches("Visible &lt;b&gt;Title&lt;/b&gt;").count(), 1);
        assert!(!epub_contains(ordinary_path, "素材权利说明"));
        assert_eq!(std::fs::read(ordinary_path).unwrap(), ordinary_bytes);
        let repeat = build_book_with_package_credits(&req, &library, &[selected]).unwrap();
        assert!(repeat.publication.cache_hit);
        assert_eq!(repeat.rights_page, attributed.rights_page);
        let snapshot = abf_project::history::load_history(epub.parent().unwrap());
        assert_eq!(snapshot.entries.len(), 1);
        assert!(snapshot.entries[0].files.iter().any(|f| f.ends_with(".rights.html")));
        let rights_in_snapshot = epub.parent().unwrap().join(abf_project::history::SNAPSHOT_DIR)
            .join(&snapshot.entries[0].snapshot).join(attributed.rights_page.file_name().unwrap());
        assert_eq!(std::fs::read_to_string(rights_in_snapshot).unwrap(), rights);
    }

    #[test]
    fn attribution_rejects_incompatible_rights_and_private_source_before_output() {
        let root = temp_out("package-rights-reject");
        let (library, package) = fake_package_library(&root.join("assets"));
        let nc = PackageFileKey { package: package.clone(), file: "nc".into() };
        let local = PackageFileKey { package, file: "local".into() };
        let req = BuildRequest {
            book: sample_book(), commercial: true, allow_noncommercial: true, out_dir: root.join("reject"),
            ..BuildRequest::default()
        };
        assert!(matches!(build_book_with_package_credits(&req, &library, &[nc.clone()]), Err(PipelineError::Package(_))));
        assert!(matches!(build_book_with_package_credits(&req, &library, &[local]), Err(PipelineError::Attribution(_))));
        assert!(!req.out_dir.exists());
        let noncommercial = BuildRequest { commercial: false, out_dir: root.join("approved-nc"), ..req };
        let result = build_book_with_package_credits(&noncommercial, &library, &[nc]).unwrap();
        assert!(std::fs::read_to_string(result.rights_page).unwrap().contains("CC-BY-NC-4.0"));
    }

    #[test]
    fn builds_epub_and_caches() {
        let out = temp_out("epub");
        let req = BuildRequest {
            book: sample_book(),
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            ..BuildRequest::default()
        };
        let r1 = build_book(&req).expect("首次构建");
        assert!(!r1.cache_hit);
        assert!(r1.epub.as_ref().unwrap().is_file());
        assert!(r1.cover.as_ref().unwrap().is_file());

        // 第二次：指纹不变且产物存在 → 缓存命中。
        let r2 = build_book(&req).expect("二次构建");
        assert!(r2.cache_hit);

        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn changed_export_inputs_or_artifact_invalidate_cache() {
        let out = temp_out("freshness_options");
        let mut req = BuildRequest {
            book: sample_book(),
            out_dir: out.clone(),
            emit_artwork: false,
            ..BuildRequest::default()
        };
        let first = build_book(&req).unwrap();
        let first_epub = std::fs::read(first.epub.unwrap()).unwrap();
        assert!(build_book(&req).unwrap().cache_hit);

        req.palette = 1;
        let recolored = build_book(&req).unwrap();
        assert!(!recolored.cache_hit);
        assert_ne!(std::fs::read(recolored.epub.unwrap()).unwrap(), first_epub);
        assert!(build_book(&req).unwrap().cache_hit);

        req.preset = "literary".into();
        let restyled = build_book(&req).unwrap();
        assert!(!restyled.cache_hit);

        let epub = restyled.epub.unwrap();
        std::fs::write(&epub, b"interrupted export").unwrap();
        assert!(!build_book(&req).unwrap().cache_hit);
        assert_ne!(std::fs::read(&epub).unwrap(), b"interrupted export".as_slice());
        assert!(build_book(&req).unwrap().cache_hit);

        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn empty_book_errors() {
        let out = temp_out("empty");
        let req = BuildRequest {
            book: Book::new(BookMeta::default()),
            out_dir: out.clone(),
            ..BuildRequest::default()
        };
        assert!(matches!(build_book(&req), Err(PipelineError::Empty(_))));
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn build_from_input_txt() {
        let mut input = std::env::temp_dir();
        input.push(format!("abf_pipe_in_{}.txt", std::process::id()));
        std::fs::write(&input, "第一章 开始\n正文内容。\n第二章 继续\n正文二。\n").unwrap();
        let out = temp_out("input");
        let r = build_from_input(&input, &out, vec![ExportFormat::Epub], "simple", Category::Novel, None, None, None, Vec::new())
            .expect("应构建");
        assert_eq!(r.chapters, 2);
        assert!(r.epub.unwrap().is_file());
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn category_changes_output_and_bypasses_cache() {
        let out = temp_out("category");
        let req = BuildRequest {
            book: sample_book(),
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            category: Category::Poetry,
            ..BuildRequest::default()
        };
        let r1 = build_book(&req).expect("诗集首次构建");
        assert!(!r1.cache_hit);
        let css = read_epub_css(r1.epub.as_ref().unwrap());
        assert!(css.contains("abf-cat-poetry .abf-verse"));

        // 同一目录改回默认品类：样式指纹变化，不命中旧缓存。
        let r2 = build_book(&BuildRequest {
            book: sample_book(),
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            ..BuildRequest::default()
        })
        .expect("默认品类构建");
        assert!(!r2.cache_hit);
        assert!(!read_epub_css(r2.epub.as_ref().unwrap()).contains("abf-cat-poetry"));
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn template_bundle_overrides_preset_and_sets_vertical() {
        let out = temp_out("template");
        let req = BuildRequest {
            book: sample_book(),
            preset: "simple".into(),
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            template: Some("iwanami-vertical".into()),
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("竖排模板构建");
        let f = std::fs::File::open(r.epub.as_ref().unwrap()).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut css = String::new();
        use std::io::Read;
        archive.by_name("OEBPS/style.css").unwrap().read_to_string(&mut css).unwrap();
        let mut ch = String::new();
        archive.by_name("OEBPS/text/chapter-000.xhtml").unwrap().read_to_string(&mut ch).unwrap();
        assert!(css.contains("abf-tpl-iwanami-vertical"));
        assert!(css.contains("#1F4E79"), "模板配色应写入令牌变量");
        assert!(ch.contains("abf-tpl-iwanami-vertical"));
        assert!(ch.contains("abf-vertical"), "竖排模板应启用 vertical-rl");
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn channel_meta_is_injected_and_history_recorded() {
        let out = temp_out("channel");
        let req = BuildRequest {
            book: sample_book(),
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            channel: Some(Channel::Kdp),
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("构建");
        let f = std::fs::File::open(r.epub.unwrap()).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut opf = String::new();
        use std::io::Read;
        archive.by_name("OEBPS/content.opf").unwrap().read_to_string(&mut opf).unwrap();
        assert!(opf.contains("name=\"cover\" content=\"cover\""), "KDP 应注入封面 meta");
        let hist = abf_project::history::load_history(&out);
        assert_eq!(hist.entries.len(), 1);
        assert_eq!(hist.entries[0].title, "管线测试");
        let snap = out
            .join(abf_project::history::SNAPSHOT_DIR)
            .join(&hist.entries[0].snapshot);
        assert!(snap.is_dir(), "应归档快照目录");
        assert!(snap.join("管线测试.epub").is_file(), "快照应包含产物");
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn sample_slicing_truncates_and_appends_tail() {
        let out = temp_out("sample");
        let mut book = sample_book();
        for (id, title) in [("c1", "第二章"), ("c2", "第三章")] {
            let mut ch = Chapter::new(id, title);
            ch.blocks = vec![Block::heading(2, title), Block::paragraph("正文。")];
            book.push(ch);
        }
        let req = BuildRequest {
            book,
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            sample_chapters: Some(2),
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("样章构建");
        assert_eq!(r.chapters, 3, "前 2 章 + 试读结束尾页");
        let epub = r.epub.unwrap();
        assert!(epub.file_name().unwrap().to_string_lossy().contains("-sample"));
        let f = std::fs::File::open(&epub).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut tail = String::new();
        use std::io::Read;
        archive.by_name("OEBPS/text/chapter-002.xhtml").unwrap().read_to_string(&mut tail).unwrap();
        assert!(tail.contains("试读结束"));
        assert!(!archive.by_name("OEBPS/text/chapter-003.xhtml").is_ok(), "第 3 章不应进入样章");
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn citations_are_numbered_and_bibliography_appended() {
        let out = temp_out("cite");
        let mut book = sample_book();
        book.chapters[0].blocks.push(Block::paragraph("方法参见 [@knuth1984] 与 [@lamport1994]。"));
        let bib = "@article{knuth1984, author={Donald E. Knuth}, title={Literate Programming}, journal={The Computer Journal}, year={1984}, volume={27}, number={2}, pages={97--111}}\n@book{lamport1994, author={Leslie Lamport}, title={LaTeX}, publisher={Addison-Wesley}, year={1994}}\n";
        let req = BuildRequest {
            book,
            out_dir: out.clone(),
            formats: vec![ExportFormat::Epub],
            citations: abf_layout::parse_bibtex(bib),
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("引用构建");
        assert_eq!(r.chapters, 2, "原章节 + 参考文献章");
        let f = std::fs::File::open(r.epub.unwrap()).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut ch0 = String::new();
        let mut refs = String::new();
        use std::io::Read;
        archive.by_name("OEBPS/text/chapter-000.xhtml").unwrap().read_to_string(&mut ch0).unwrap();
        archive.by_name("OEBPS/text/chapter-001.xhtml").unwrap().read_to_string(&mut refs).unwrap();
        assert!(ch0.contains("[1]") && ch0.contains("[2]"), "正文引用应替换为编号：{ch0}");
        assert!(!ch0.contains("[@"), "不应残留 [@key] 标记");
        assert!(refs.contains("参考文献"));
        assert!(refs.contains("[1] Donald E. Knuth. Literate Programming[J]."));
        assert!(refs.contains("[2] Leslie Lamport. LaTeX[M]."));
        let _ = std::fs::remove_dir_all(&out);
    }

    fn read_epub_css(path: &Path) -> String {
        let f = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut css = String::new();
        use std::io::Read;
        archive
            .by_name("OEBPS/style.css")
            .unwrap()
            .read_to_string(&mut css)
            .unwrap();
        css
    }

    #[test]
    fn inject_typography_false_emits_raw_css() {
        let out = temp_out("noinject");
        let req = BuildRequest {
            book: sample_book(),
            formats: vec![ExportFormat::Epub],
            out_dir: out.clone(),
            inject_typography: false,
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("应构建");
        let f = std::fs::File::open(r.epub.unwrap()).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut css = String::new();
        use std::io::Read;
        archive
            .by_name("OEBPS/style.css")
            .unwrap()
            .read_to_string(&mut css)
            .unwrap();
        assert!(css.trim().is_empty(), "关闭注入时 style.css 应为空");
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn emits_visual_artwork_and_cost_route() {
        let out = temp_out("artwork");
        let req = BuildRequest {
            book: sample_book(),
            formats: vec![ExportFormat::Epub],
            out_dir: out.clone(),
            cost_tier: "L1".into(),
            art_direction: Some("仙侠".into()),
            ..BuildRequest::default()
        };
        let r = build_book(&req).expect("应构建");
        assert_eq!(r.cost_tier, "L1");
        assert_eq!(r.estimated_cost_micros, 0); // L1 主视觉用 CC0 典藏，零成本
        assert!(!r.artworks.is_empty());
        assert!(r.artworks.iter().all(|p| p.is_file()));
        // 卷首 + 至少一张章头 + 分隔 + 尾花。
        assert!(out.join("visual/volume-opening.svg").is_file());
        assert!(out.join("visual/banner-000.svg").is_file());
        assert!(out.join("visual/divider-0.svg").is_file());
        assert!(out.join("visual/endpiece-0.svg").is_file());
        let _ = std::fs::remove_dir_all(&out);
    }
}
