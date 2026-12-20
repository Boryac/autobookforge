//! # abf-pipeline —— M1 编译管线编排（确定性、无 AI）
//!
//! 串接 ingest → IR → layout → visual → export，并基于 Blake3 章节指纹做增量缓存。
//! 对外提供：
//! - [`build_book`]：以 [`BuildRequest`] 直接构建；
//! - [`build_from_bookfile`]：读取 `Bookfile.toml` 构建；
//! - [`build_from_input`]：单文件（TXT/MD/EPUB）快速构建。

use std::path::{Path, PathBuf};
use std::time::Instant;

use abf_export::{Channel, EpubExporter, ExportError, ExportFormat, PdfExporter};
use abf_ingest::{ingest, IngestError};
use abf_ir::{Book, BookMeta};
use abf_layout::{resolve_bundle, Category, DesignTokens, LayoutSettings, StyleCompiler};
use abf_project::{Bookfile, IncrementalCache, ProjectError, StylePreset};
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
}

/// 构建请求。
#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub book: Book,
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

/// 试读样章切片：仅取前 N 章并追加「试读结束」尾页（不修改原书）。
fn sample_slice(req: &BuildRequest) -> Option<Book> {
    let n = req.sample_chapters?;
    if n == 0 || n >= req.book.chapters.len() {
        return None;
    }
    let mut book = Book::new(req.book.meta.clone());
    for ch in req.book.chapters.iter().take(n) {
        book.push(ch.clone());
    }
    let mut tail = abf_ir::Chapter::new("sample-tail", "试读结束");
    tail.push(abf_ir::Block::heading(2, "试读结束"));
    tail.push(abf_ir::Block::paragraph(format!(
        "以上为《{}》试读样章（前 {} 章）。完整版共 {} 章，敬请阅读正版。",
        req.book.meta.title,
        n,
        req.book.chapters.len()
    )));
    book.push(tail);
    Some(book)
}

/// 执行一次构建。
pub fn build_book(req: &BuildRequest) -> Result<BuildReport, PipelineError> {
    let start = Instant::now();
    if req.book.chapters.is_empty() {
        return Err(PipelineError::Empty("书籍没有可导出的章节".into()));
    }

    std::fs::create_dir_all(&req.out_dir)?;

    // 试读样章切片：仅前 N 章 + 试读尾页，产物名加 `-sample` 后缀。
    let is_sample = req.sample_chapters.map(|n| n > 0 && n < req.book.chapters.len()).unwrap_or(false);
    let mut work: Option<Book> = sample_slice(req);
    // 学术引用：替换 `[@key]` 并追加「参考文献」章（不修改调用方的书稿）。
    if !req.citations.is_empty() {
        let mut cited = work.take().unwrap_or_else(|| req.book.clone());
        abf_layout::apply_citations(&mut cited, &req.citations);
        work = Some(cited);
    }
    let book: &Book = work.as_ref().unwrap_or(&req.book);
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
    let tokens = tokens.with_overrides(&bundle.tokens);
    let settings = LayoutSettings {
        vertical: req.vertical || bundle.vertical,
        enable_ruby: req.enable_ruby,
        enable_bilingual: req.enable_bilingual,
    };
    let compiled = StyleCompiler
        .compile_with(&tokens, &settings, &bundle)
        .map_err(|e| PipelineError::Layout(format!("{e:?}")))?;
    let title_page = req.title_page.unwrap_or(bundle.title_page);
    // `inject_typography = false` 时导出原始内容（不注入任何排版 CSS）。
    let export_css = if req.inject_typography {
        compiled.css.clone()
    } else {
        String::new()
    };

    let need_epub = req.formats.contains(&ExportFormat::Epub);
    let need_pdf = req.formats.contains(&ExportFormat::Pdf);
    let epub_path = req.out_dir.join(format!("{base}.epub"));
    let pdf_path = req.out_dir.join(format!("{base}.pdf"));

    // 章节级指纹与聚合指纹：正文 + 编译后的样式（涵盖预设 / 字号 / 品类 / 模板 / 版面）+
    // 影响产物的开关，任一变化都不命中旧缓存。
    let fps: Vec<String> = book.chapters.iter().map(chapter_fingerprint).collect();
    let ty_tag = if req.inject_typography { "ty1" } else { "ty0" };
    let style_fp = abf_ir::content_fingerprint(compiled.css.as_bytes());
    let channel_tag = req.channel.map(|c| c.id()).unwrap_or("none");
    let sample_tag = req.sample_chapters.unwrap_or(0);
    let combined = abf_ir::content_fingerprint(
        format!(
            "{ty_tag}|{style_fp}|{}|{}|{}|{channel_tag}|{sample_tag}|{}",
            req.colophon, title_page, req.language, fps.join("|")
        )
        .as_bytes(),
    );

    let cache_dir = req
        .cache_dir
        .clone()
        .unwrap_or_else(|| req.out_dir.join(".abf-cache"));
    let mut cache = IncrementalCache::open(&cache_dir)?;

    let outputs_ok = (!need_epub || epub_path.is_file()) && (!need_pdf || pdf_path.is_file());
    let fresh = cache.is_fresh("book", &combined) && outputs_ok;

    let cover_svg = render_cover(
        &book.meta,
        &CoverOptions {
            width: req.cover_w,
            height: req.cover_h,
            palette: CoverPalette::from_index(req.palette),
            pattern: req.pattern,
            title_wrap: 7,
        },
    );
    let cover_path = req.out_dir.join(format!("{base}.cover.svg"));
    std::fs::write(&cover_path, &cover_svg)?;

    // 全书美术指导 + 三级成本路由 + 全套外壳视觉资产。
    let sheet = style_sheet(&ArtBrief {
        title: book.meta.title.clone(),
        author: book.meta.author.clone(),
        genre: req.art_direction.clone(),
        palette_index: req.palette,
    });
    let tier = CostTier::parse(&req.cost_tier).unwrap_or(CostTier::L0);
    let route = route_plan(&RouteRequest {
        tier,
        chapter_count: book.chapters.len(),
        commercial: req.commercial,
        allow_noncommercial: req.allow_noncommercial,
    });

    let mut artworks: Vec<PathBuf> = Vec::new();
    if req.emit_artwork {
        let visual_dir = req.out_dir.join("visual");
        std::fs::create_dir_all(&visual_dir)?;
        let titles: Vec<String> = book.chapters.iter().map(|c| c.title.clone()).collect();
        let art = render_book_artwork(&sheet, None, None, &titles);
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
        let promo_dir = req.out_dir.join("promo");
        std::fs::create_dir_all(&promo_dir)?;
        let kit = abf_visual::render_promo_kit(&book.meta, &sheet);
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
        changed_chapters: if fresh { 0 } else { fps.len() },
        cover: Some(cover_path.clone()),
        artworks,
        cost_tier: tier.as_str().to_string(),
        estimated_cost_micros: route.total_cost_micros,
        epub: need_epub.then(|| epub_path.clone()),
        pdf: need_pdf.then(|| pdf_path.clone()),
        elapsed_ms: 0,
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
        exp.with_colophon(req.colophon)
            .with_title_page(title_page)
            .with_channel(req.channel)
            .export(book, Some(&cover_svg), &epub_path)?;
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
        exp.export(book, &pdf_path)?;
    }

    // 记录章节级与聚合指纹（幂等）。
    for (i, fp) in fps.iter().enumerate() {
        cache.mark(format!("chapter-{i}"), fp, "");
    }
    let primary = if need_epub {
        epub_path.display().to_string()
    } else {
        pdf_path.display().to_string()
    };
    cache.mark("book", &combined, primary);
    cache.save()?;

    // 导出历史 + 不可变快照（失败不影响构建结果）。
    let mut files: Vec<PathBuf> = vec![cover_path.clone()];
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
    let _ = abf_project::history::record_export(&req.out_dir, entry, &files);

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
    let bf = Bookfile::load_validated(path)?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));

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
        let p = base_dir.join(entry.source.trim());
        let out = ingest(&p)?;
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
    if book.chapters.is_empty() {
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
            let bib_path = base_dir.join(rel.trim());
            let src = std::fs::read_to_string(&bib_path).map_err(|e| {
                PipelineError::Citation(format!("读取 BibTeX 失败 {}: {e}", bib_path.display()))
            })?;
            abf_layout::parse_bibtex(&src)
        }
        _ => Vec::new(),
    };

    let req = BuildRequest {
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
        out_dir: base_dir.join("output"),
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
    };
    build_book(&req)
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
    let out = ingest(input)?;
    let encoding = out.encoding.as_ref().map(|g| g.label.to_string());
    let req = BuildRequest {
        book: out.book,
        preset: preset.to_string(),
        category,
        template: template.map(str::to_string),
        language: "zh-CN".into(),
        formats,
        out_dir: out_dir.to_path_buf(),
        channel,
        sample_chapters,
        citations,
        source_encoding: encoding,
        chapters_ingested: 1,
        ..BuildRequest::default()
    };
    build_book(&req)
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
