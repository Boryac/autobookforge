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

pub use abf_bi::BookBiReport;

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

/// 构建选项（前端「风格选择 / 生成」步骤的入参）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOptions {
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
        language: default_lang(),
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
        sample_chapters: opts.sample_chapters.filter(|n| *n > 0),
        citations: Vec::new(),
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

/// 渲染与导出同源的 Reflowable HTML（预览器若用 iframe 可注入）。
pub fn render_preview_html(ast: &BookAst, opts: &BuildOptions) -> Result<String, String> {
    let book = ast_to_book(ast);
    // 与 build_book 同源：预设令牌 → 用户基准字号 → 品类模板覆盖。
    let bundle = resolve_bundle(opts.template.as_deref(), Category::parse(&opts.category).unwrap_or_default());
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
        .compile_with(&tokens, &settings, &bundle)
        .map_err(|e| format!("{e:?}"))?;
    Ok(render_print_html_with(
        &book,
        &compiled.css,
        &settings,
        &compiled.body_class,
        "zh-CN",
        opts.title_page.unwrap_or(bundle.title_page),
    ))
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

/// 书稿体检 BI 报告（确定性统计 + 非侵入式结构建议）。
pub fn book_bi(ast: &BookAst) -> abf_bi::BookBiReport {
    let book = ast_to_book(ast);
    abf_bi::analyze(&book)
}

// ============================================================================
// 服务：结构编辑（PRD #08）—— 章节重排 / 合并 / 拆分 / 重命名
// ============================================================================

/// 结构编辑操作。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StructureOp {
    /// 把 `from` 章移动到 `to` 位置（0 基索引）。
    Move { from: usize, to: usize },
    /// 把 `index + 1` 章并入 `index` 章（保留前者标题，块追加在后）。
    Merge { index: usize },
    /// 在 `at_block`（1..blocks.len()）处把 `index` 章拆为两章（后半章标题加「（续）」）。
    Split { index: usize, at_block: usize },
    /// 重命名 `index` 章。
    Rename { index: usize, title: String },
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
        StructureOp::Merge { index } => {
            if *index + 1 >= n {
                return Err("最后一章没有可合并的下一章".into());
            }
            let tail = next.chapters.remove(*index + 1);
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
        let ast = sample_ast();
        let out = std::env::temp_dir().join(format!("abf_studio_build_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let opts = BuildOptions {
            out_dir: out.display().to_string(),
            formats: vec!["epub".into()],
            ..Default::default()
        };
        let r = build_from_ast(&ast, &opts).expect("应构建");
        assert!(r.epub.is_some());
        assert!(std::path::Path::new(r.epub.as_ref().unwrap()).is_file());
        assert!(!r.artworks.is_empty());
        let _ = std::fs::remove_dir_all(&out);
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
