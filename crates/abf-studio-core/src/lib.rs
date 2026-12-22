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
//! - [`build_from_input`] / [`build_from_bookfile`] / [`build_from_ast`]：调用管线产出 EPUB/PDF + 视觉资产。
//! - [`plan_assets`]：三级视觉成本路由 + 许可红线检视。
//! - [`visual_preview`]：确定性美术指导 + 封面/卷首 SVG，供「封面成品」页。
//! - [`render_preview_html`]：把 AST 编译为与导出同源的 Reflowable HTML（预览与产物一致）。
//! - [`preflight`]：出版前体检（结构 / 编码 / 排印 / 许可）。
//! - [`diff_text`]：字符级 LCS Diff，供 Git 风格校对审校台。

use serde::{Deserialize, Serialize};

use abf_assets::museum::{CuratedIndex, MuseumProvider, StaticMuseumProvider};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use abf_assets::sources::{GenreCatalog, LicensePolicy};
use abf_export::render_print_html;
use abf_ingest::ingest;
use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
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
    /// 类型：`heading` / `paragraph` / `quote` / `separator`。
    pub kind: String,
    /// 标题层级（仅 heading 有意义，1=卷/章级）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// 文本。
    pub text: String,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookAst {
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
}

/// 构建选项（前端「风格选择 / 生成」步骤的入参）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOptions {
    /// 排版预设：simple / literary / business / classic。
    #[serde(default = "default_preset")]
    pub preset: String,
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
    "output".into()
}
fn default_lang() -> String {
    "zh-CN".into()
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            preset: default_preset(),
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
        }
    }
}

/// 构建报告 DTO。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildReportDto {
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
}

impl From<BuildReport> for BuildReportDto {
    fn from(r: BuildReport) -> Self {
        Self {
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
    }
}

fn block_dto(block: &Block) -> BlockDto {
    let (kind, level) = block_kind_str(&block.kind);
    BlockDto {
        kind: kind.into(),
        level,
        text: block.text.clone(),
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
        source_kind: source_kind.into(),
        source_encoding: enc,
        encoding_confidence: conf,
    }
}

fn block_from_dto(dto: &BlockDto) -> Block {
    match dto.kind.as_str() {
        "heading" => Block::heading(dto.level.unwrap_or(1), dto.text.clone()),
        "quote" => Block {
            kind: BlockKind::Quote,
            text: dto.text.clone(),
            span: None,
        },
        "separator" => Block {
            kind: BlockKind::Separator,
            text: dto.text.clone(),
            span: None,
        },
        _ => Block::paragraph(dto.text.clone()),
    }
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
    BuildRequest {
        book,
        preset: opts.preset.clone(),
        base_font_size: opts.base_font_size,
        language: default_lang(),
        vertical: opts.vertical,
        enable_ruby: opts.enable_ruby,
        enable_bilingual: opts.enable_bilingual,
        formats: parse_formats(&opts.formats),
        out_dir: opts.out_dir.clone().into(),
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
        source_encoding: None,
        chapters_ingested: 0,
    }
}

/// 单文件构建（Quick Mode 生成步骤）。
pub fn build_from_input(input: &str, opts: &BuildOptions) -> Result<BuildReportDto, String> {
    let out = ingest(input).map_err(|e| e.to_string())?;
    let mut req = make_request(out.book, opts);
    req.source_encoding = out.encoding.as_ref().map(|g| g.label.to_string());
    req.chapters_ingested = 1;
    build_book(&req).map(BuildReportDto::from).map_err(|e| e.to_string())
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
    let req = make_request(book, opts);
    build_book(&req).map(BuildReportDto::from).map_err(|e| e.to_string())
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

/// 渲染与导出同源的 Reflowable HTML（预览器若用 iframe 可注入）。
pub fn render_preview_html(ast: &BookAst, opts: &BuildOptions) -> Result<String, String> {
    let book = ast_to_book(ast);
    let mut tokens = DesignTokens::from_preset(&opts.preset);
    if let Some(bs) = opts.base_font_size {
        tokens.base_font_size = bs;
    }
    let settings = LayoutSettings {
        vertical: opts.vertical,
        enable_ruby: opts.enable_ruby,
        enable_bilingual: opts.enable_bilingual,
    };
    let compiled = StyleCompiler
        .compile(&tokens, &settings)
        .map_err(|e| format!("{e:?}"))?;
    Ok(render_print_html(
        &book,
        &compiled.css,
        &settings,
        &compiled.body_class,
        "zh-CN",
    ))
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
    pub checks: Vec<CheckDto>,
    pub summary: PreflightSummary,
    pub ready: bool,
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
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
    PreflightReport { checks, summary, ready }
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
                        BlockDto { kind: "heading".into(), level: Some(1), text: "第一章".into() },
                        BlockDto { kind: "paragraph".into(), level: None, text: "这是第一段。".into() },
                    ],
                    word_count: 12,
                },
                ChapterDto {
                    id: "ch1".into(),
                    title: "第二章".into(),
                    blocks: vec![BlockDto { kind: "paragraph".into(), level: None, text: "第二章正文。".into() }],
                    word_count: 6,
                },
            ],
            total_blocks: 3,
            word_count: 18,
            source_kind: "txt".into(),
            source_encoding: Some("UTF-8".into()),
            encoding_confidence: Some(0.99),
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
