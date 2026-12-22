//! # abf-pipeline —— M1 编译管线编排（确定性、无 AI）
//!
//! 串接 ingest → IR → layout → visual → export，并基于 Blake3 章节指纹做增量缓存。
//! 对外提供：
//! - [`build_book`]：以 [`BuildRequest`] 直接构建；
//! - [`build_from_bookfile`]：读取 `Bookfile.toml` 构建；
//! - [`build_from_input`]：单文件（TXT/MD/EPUB）快速构建。

use std::path::{Path, PathBuf};
use std::time::Instant;

pub mod trial_selection;

mod export_cache_key;

use abf_export::{EpubExporter, ExportError, ExportFormat, PdfExporter};
use abf_ingest::{ingest, ingest_with_heading_policy, HeadingPolicy, IngestError};
use abf_ir::{Book, BookMeta};
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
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
}

/// 构建请求。
#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub book: Book,
    pub preset: String,
    pub base_font_size: Option<u16>,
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
    pub source_encoding: Option<String>,
    pub chapters_ingested: usize,
}

impl Default for BuildRequest {
    fn default() -> Self {
        Self {
            book: Book::new(BookMeta::default()),
            preset: "simple".into(),
            base_font_size: None,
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

/// 执行一次构建。
pub fn build_book(req: &BuildRequest) -> Result<BuildReport, PipelineError> {
    build_book_with_heading_policy(req, HeadingPolicy::Legacy, false)
}

fn build_book_with_heading_policy(req: &BuildRequest, policy: HeadingPolicy, section_navigation: bool) -> Result<BuildReport, PipelineError> {
    let start = Instant::now();
    if req.book.chapters.is_empty() {
        return Err(PipelineError::Empty("书籍没有可导出的章节".into()));
    }

    std::fs::create_dir_all(&req.out_dir)?;
    let base = safe_name(&req.book.meta.title);

    let mut tokens = DesignTokens::from_preset(&req.preset);
    if let Some(bs) = req.base_font_size {
        tokens.base_font_size = bs;
    }
    let settings = LayoutSettings {
        vertical: req.vertical,
        enable_ruby: req.enable_ruby,
        enable_bilingual: req.enable_bilingual,
    };
    let compiled = StyleCompiler
        .compile(&tokens, &settings)
        .map_err(|e| PipelineError::Layout(format!("{e:?}")))?;

    let need_epub = req.formats.contains(&ExportFormat::Epub);
    let need_pdf = req.formats.contains(&ExportFormat::Pdf);
    let epub_path = req.out_dir.join(format!("{base}.epub"));
    let pdf_path = req.out_dir.join(format!("{base}.pdf"));

    let cover_svg = render_cover(
        &req.book.meta,
        &CoverOptions {
            width: req.cover_w,
            height: req.cover_h,
            palette: CoverPalette::from_index(req.palette),
            pattern: req.pattern,
            title_wrap: 7,
        },
    );
    let cover_path = req.out_dir.join(format!("{base}.cover.svg"));
    let destination = std::fs::canonicalize(&req.out_dir)?;
    let epub = need_epub.then_some(epub_path.as_path());
    let pdf = need_pdf.then_some(pdf_path.as_path());
    let (cache, fresh) = if let Some(primary) = epub.or(pdf) {
        let cache_dir = req
            .cache_dir
            .clone()
            .unwrap_or_else(|| req.out_dir.join(".abf-cache"));
        let mut cache = IncrementalCache::open(&cache_dir)?;
        let prefix = export_cache_key::request_prefix(
            req, policy, section_navigation, &destination, &compiled, &cover_svg,
            (need_epub, need_pdf),
        );
        let fresh = if cache.entry("book").is_some_and(|entry| entry.fingerprint.starts_with(&prefix)) {
            export_cache_key::receipt(&prefix, epub, pdf)?
                .is_some_and(|fingerprint| cache.is_fresh("book", &fingerprint))
        } else {
            false
        };
        let primary = destination.join(primary.file_name().expect("generated artifact has a name"));
        (Some((cache, prefix, primary)), fresh)
    } else {
        (None, false)
    };
    std::fs::write(&cover_path, &cover_svg)?;

    // 全书美术指导 + 三级成本路由 + 全套外壳视觉资产。
    let sheet = style_sheet(&ArtBrief {
        title: req.book.meta.title.clone(),
        author: req.book.meta.author.clone(),
        genre: req.art_direction.clone(),
        palette_index: req.palette,
    });
    let tier = CostTier::parse(&req.cost_tier).unwrap_or(CostTier::L0);
    let route = route_plan(&RouteRequest {
        tier,
        chapter_count: req.book.chapters.len(),
        commercial: req.commercial,
        allow_noncommercial: req.allow_noncommercial,
    });

    let mut artworks: Vec<PathBuf> = Vec::new();
    if req.emit_artwork {
        let visual_dir = req.out_dir.join("visual");
        std::fs::create_dir_all(&visual_dir)?;
        let titles: Vec<String> = req.book.chapters.iter().map(|c| c.title.clone()).collect();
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
    }

    let mut report = BuildReport {
        book_title: req.book.meta.title.clone(),
        chapters: req.book.chapters.len(),
        blocks: req.book.total_blocks(),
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
    };

    if fresh {
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }

    if need_epub {
        let exp = EpubExporter::new(
            compiled.css.clone(),
            compiled.body_class.clone(),
            settings.clone(),
            req.language.clone(),
        )
        .with_accessibility(abf_export::AccessibilityMetadata::for_book(
            &req.book.meta.title,
        ));
        if section_navigation {
            exp.export_with_section_navigation(&req.book, Some(&cover_svg), &epub_path)?;
        } else {
            exp.export(&req.book, Some(&cover_svg), &epub_path)?;
        }
    }
    if need_pdf {
        let exp = PdfExporter::new(
            tokens.clone(),
            compiled.css.clone(),
            compiled.body_class.clone(),
            settings.clone(),
            req.language.clone(),
        );
        exp.export(&req.book, &pdf_path)?;
    }

    if let Some((mut cache, prefix, primary)) = cache {
        if let Some(fingerprint) = export_cache_key::receipt(&prefix, epub, pdf)? {
            cache.mark("book", fingerprint, primary.display().to_string());
            cache.save()?;
        }
    }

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

    let req = BuildRequest {
        book,
        preset: preset_name(bf.style.preset).to_string(),
        base_font_size: Some(bf.style.base_font_size),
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
        source_encoding: encoding,
        chapters_ingested: ingested,
    };
    build_book(&req)
}

/// 单文件快速构建。
pub fn build_from_input(
    input: &Path,
    out_dir: &Path,
    formats: Vec<ExportFormat>,
    preset: &str,
) -> Result<BuildReport, PipelineError> {
    build_from_input_with_heading_policy(input, out_dir, formats, preset, HeadingPolicy::Legacy)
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
        preset: preset.to_string(),
        language: "zh-CN".into(),
        formats,
        out_dir,
        source_encoding: encoding,
        chapters_ingested: 1,
        ..BuildRequest::default()
    };
    build_book_with_heading_policy(&req, policy, section_navigation)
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
        let r = build_from_input(&input, &out, vec![ExportFormat::Epub], "simple").expect("应构建");
        assert_eq!(r.chapters, 2);
        assert!(r.epub.unwrap().is_file());
        let _ = std::fs::remove_file(&input);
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
