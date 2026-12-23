//! EPUB 3.3（Reflowable）导出：合法 ZIP 容器 + OPF 3.0 + Navigation Document。

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Cursor, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use abf_ir::Book;
use abf_layout::LayoutSettings;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::html::{escape_html, render_chapters_with_annotations, render_title_page, AnnotationPlacement, RenderedDoc};
use crate::media_overlay::{NarrationClip, NarrationTrack, PreparedOverlay};
use crate::{EpubVolume, EpubVolumeNav, ExportError};
use crate::epub_sections::SectionNavigation;

const CONTAINER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;

/// Optional embedded font payload bundled into `OEBPS/fonts/` and declared
/// with `@font-face` in `OEBPS/style.css`.
#[derive(Debug, Clone)]
pub struct EmbeddedFont {
    pub family: String,
    pub weight: String,
    pub style: String,
    pub filename: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

impl EmbeddedFont {
    /// Validate non-empty bytes, safe filename, and font container magic bytes.
    pub fn validate(&self) -> Result<(), ExportError> {
        if self.family.trim().is_empty() {
            return Err(ExportError::Layout("embedded font family is empty".into()));
        }
        if self.filename.is_empty()
            || self.filename.contains('/')
            || self.filename.contains('\\')
            || self.filename.contains("..")
        {
            return Err(ExportError::Layout(format!(
                "unsafe embedded font filename: {}",
                self.filename
            )));
        }
        if self.bytes.len() < 12 {
            return Err(ExportError::Layout(format!(
                "embedded font {} is truncated or empty",
                self.filename
            )));
        }
        let head = &self.bytes[..4];
        let ext = Path::new(&self.filename)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let valid = match ext.as_str() {
            "ttf" => head == [0x00, 0x01, 0x00, 0x00] || head == b"true",
            "otf" => head == b"OTTO" || head == [0x00, 0x01, 0x00, 0x00],
            "ttc" | "otc" => head == b"ttcf",
            "woff" => head == b"wOFF",
            "woff2" => head == b"wOF2",
            _ => false,
        };
        if !valid {
            return Err(ExportError::Layout(format!(
                "embedded font {} has invalid magic bytes for .{ext}",
                self.filename
            )));
        }
        Ok(())
    }

    fn font_face_css(&self) -> String {
        let fam = self.family.replace('"', "\\\"");
        let weight = if self.weight.trim().is_empty() {
            "400"
        } else {
            self.weight.trim()
        };
        let style = if self.style.trim().is_empty() {
            "normal"
        } else {
            self.style.trim()
        };
        format!(
            "@font-face {{\n  font-family: \"{fam}\";\n  src: url(\"fonts/{}\");\n  font-weight: {weight};\n  font-style: {style};\n}}\n",
            self.filename
        )
    }
}

/// EPUB 导出选项。
#[derive(Debug, Clone)]
pub struct EpubExporter {
    /// 编译好的 CSS。
    pub css: String,
    /// 文档级 body class。
    pub body_class: String,
    /// 布局设置。
    pub settings: LayoutSettings,
    /// 语言标识。
    pub language: String,
    /// 是否生成标准版权页（元数据驱动）。
    pub colophon: bool,
    /// 是否在正文前生成扉页。
    pub title_page: bool,
    /// 发行渠道（注入渠道专属 OPF 元数据）；`None` 为通用输出。
    pub channel: Option<crate::channel::Channel>,
    /// 可选嵌入字体（默认为空，不改变既有导出）。
    pub embedded_fonts: Vec<EmbeddedFont>,
    /// 可达性发现元数据（EPUB Accessibility 1.1）。
    pub accessibility: crate::a11y_meta::AccessibilityMetadata,
}

/// 导出报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubReport {
    pub path: PathBuf,
    pub chapters: usize,
    pub bytes: u64,
}

fn uuid_from(book: &Book) -> String {
    let mut seed = String::new();
    seed.push_str(&book.meta.title);
    seed.push('|');
    seed.push_str(book.meta.author.as_deref().unwrap_or(""));
    let hash = blake3::hash(seed.as_bytes());
    let b = hash.as_bytes();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&b[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn build_opf(
    book: &Book,
    docs: &[RenderedDoc],
    has_cover: bool,
    lang: &str,
    channel: Option<crate::channel::Channel>,
    fixed_assets: Option<&BTreeMap<String, (&str, &[u8])>>,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    overlays: Option<&PreparedOverlay<'_>>,
    nav_at: Option<usize>,
    has_texture: bool,
    has_crease: bool,
    opener_href: Option<&str>,
    has_half_title_art: bool,
    embedded_fonts: &[EmbeddedFont],
    a11y: &crate::a11y_meta::AccessibilityMetadata,
) -> String {
    let uid = uuid_from(book);
    let channel_meta = channel.map(|c| c.opf_meta()).unwrap_or("");
    let mut manifest = String::new();
    manifest.push_str("    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n");
    let rendition = if let Some(assets) = fixed_assets {
        for (i, (path, (mime, _))) in assets.iter().enumerate() {
            manifest.push_str(&format!(
                "    <item id=\"art{i}\" href=\"{}\" media-type=\"{mime}\"/>\n",
                escape_html(path)
            ));
        }
        "    <meta property=\"rendition:layout\">pre-paginated</meta>\n    <meta property=\"rendition:spread\">none</meta>\n"
    } else {
        manifest.push_str("    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n");
        ""
    };
    if has_cover {
        manifest.push_str("    <item id=\"cover\" href=\"images/cover.svg\" media-type=\"image/svg+xml\" properties=\"cover-image\"/>\n");
    }
    for (i, d) in docs.iter().enumerate() {
        let overlay = overlays.map_or_else(String::new, |o| o.item_attribute(&d.path));
        manifest.push_str(&format!(
            "    <item id=\"ch{i}\" href=\"{}\" media-type=\"application/xhtml+xml\"{overlay}/>\n",
            escape_html(&d.path)
        ));
    }
    if let Some(figures) = figures {
        manifest.push_str(&format!("    <item id=\"editorial-figure\" href=\"{}\" media-type=\"image/jpeg\"/>\n", escape_html(&figures.path)));
    }
    if let Some(path) = opener_href {
        manifest.push_str(&format!("    <item id=\"editorial-opener\" href=\"{}\" media-type=\"image/jpeg\"/>\n", escape_html(path)));
    }
    if has_half_title_art {
        manifest.push_str(&format!("    <item id=\"half-title-art\" href=\"{}\" media-type=\"image/jpeg\"/>\n", crate::whole_book::HALF_TITLE_ART_PATH));
    }
    if has_texture {
        manifest.push_str("    <item id=\"editorial-paper\" href=\"images/editorial-paper.png\" media-type=\"image/png\"/>\n");
    }
    if has_crease {
        manifest.push_str("    <item id=\"editorial-paper-crease\" href=\"images/editorial-paper-crease.png\" media-type=\"image/png\"/>\n");
    }
    for (i, font) in embedded_fonts.iter().enumerate() {
        manifest.push_str(&format!(
            "    <item id=\"font{i}\" href=\"fonts/{}\" media-type=\"{}\"/>\n",
            escape_html(&font.filename),
            escape_html(&font.media_type)
        ));
    }
    let overlay_metadata = overlays.map_or_else(String::new, |o| {
        manifest.push_str(&o.manifest());
        o.metadata()
    });

    let mut spine = String::new();
    for i in 0..docs.len() {
        if nav_at == Some(i) {
            spine.push_str("    <itemref idref=\"nav\"/>\n");
        }
        spine.push_str(&format!("    <itemref idref=\"ch{i}\"/>\n"));
    }

    let title = escape_html(&book.meta.title);
    let author = book.meta.author.as_deref().unwrap_or("");
    let creator = if author.trim().is_empty() {
        String::new()
    } else {
        format!("    <dc:creator>{}</dc:creator>\n", escape_html(author))
    };

    // 扩展元数据（可选，全部来自 BookMeta）。
    let description = book
        .meta
        .description
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:description>{}</dc:description>\n", escape_html(s)))
        .unwrap_or_default();
    let publisher = book
        .meta
        .publisher
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:publisher>{}</dc:publisher>\n", escape_html(s)))
        .unwrap_or_default();
    let date = book
        .meta
        .publish_date
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:date>{}</dc:date>\n", escape_html(s)))
        .unwrap_or_default();
    let subject = book
        .meta
        .subject
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:subject>{}</dc:subject>\n", escape_html(s)))
        .unwrap_or_default();
    let rights = book
        .meta
        .rights
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:rights>{}</dc:rights>\n", escape_html(s)))
        .unwrap_or_default();
    let isbn = book
        .meta
        .isbn
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("    <dc:identifier id=\"isbn\">urn:isbn:{s}</dc:identifier>\n"))
        .unwrap_or_default();
    let series = book
        .meta
        .series_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let idx = book
                .meta
                .series_index
                .as_deref()
                .map(|i| {
                    format!(
                        "    <meta refines=\"#series\" property=\"group-position\">{}</meta>\n",
                        escape_html(i)
                    )
                })
                .unwrap_or_default();
            format!(
                "    <meta property=\"belongs-to-collection\" id=\"series\">{}</meta>\n{idx}",
                escape_html(s)
            )
        })
        .unwrap_or_default();
    let a11y_meta = a11y.to_opf_meta();

    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"pub-id\" xml:lang=\"{lang}\">\n\
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
    <dc:identifier id=\"pub-id\">urn:uuid:{uid}</dc:identifier>\n\
    <dc:title>{title}</dc:title>\n\
    <dc:language>{lang}</dc:language>\n\
{creator}{description}{publisher}{date}{subject}{rights}{isbn}{series}{channel_meta}{rendition}{overlay_metadata}\
    <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta>\n\
{a11y_meta}  </metadata>\n\
  <manifest>\n{manifest}  </manifest>\n\
  <spine>\n{spine}  </spine>\n\
</package>\n",
        lang = escape_html(lang),
        title = title,
        uid = uid,
        creator = creator,
        description = description,
        publisher = publisher,
        date = date,
        subject = subject,
        rights = rights,
        isbn = isbn,
        series = series,
        channel_meta = channel_meta,
        a11y_meta = a11y_meta,
        manifest = manifest,
        spine = spine
    )
}

fn build_nav(book: &Book, docs: &[RenderedDoc], lang: &str, bodymatter_fragment: &str, volumes: Option<&EpubVolumeNav<'_>>, presentation: Option<crate::whole_nav::WholeNavStyle>, sections: Option<&SectionNavigation>) -> String {
    let mut items = String::new();
    if let Some(volumes) = volumes {
        items = volumes.items(docs, lang);
    } else {
      for (index, d) in docs.iter().filter(|d| d.in_toc).enumerate() {
        items.push_str(&format!(
            "      <li><a href=\"{}\">{}</a>",
            escape_html(&d.path),
            escape_html(&d.title)
        ));
        if let Some(sections) = sections { sections.write_children(&mut items, index, &d.path); }
        items.push_str("</li>\n");
    }
    }
    // The landmark target is rendered by render_chapters, not inferred from title content.
    let landmarks = docs.iter().find(|d| d.in_toc && d.path != "text/publisher-links.xhtml").map(|d| {
        format!(
            "  <nav epub:type=\"landmarks\" hidden=\"hidden\">\n    <ol><li><a epub:type=\"bodymatter\" href=\"{}{bodymatter_fragment}\">正文</a></li></ol>\n  </nav>\n",
            escape_html(&d.path)
        )
    }).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
<head><meta charset=\"utf-8\"/><title>目录 · {title}</title>{nav_stylesheet}</head>\n\
<body{nav_body}>\n  <nav epub:type=\"toc\" id=\"toc\">\n    <h1>目录</h1>\n    <ol>\n{items}    </ol>\n  </nav>\n{landmarks}</body>\n</html>\n",
        lang = escape_html(lang),
        title = escape_html(&book.meta.title),
        nav_stylesheet = presentation.map_or("", |_| crate::whole_nav::STYLESHEET_LINK),
        nav_body = presentation.map_or("", crate::whole_nav::WholeNavStyle::body_attribute),
        items = items
    )
}

/// Shared read-only gate. The input book/figures and rendered cover remain caller-owned.
pub fn validate_whole_book_edition(
    book: &Book, settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>, has_cover: bool,
) -> Result<(), ExportError> {
    crate::whole_book::validate_options(book, edition.options, has_cover)?;
    crate::premium_candidate::Candidate::new(edition.profile_id, edition.figures.is_some())?;
    if let Some(figures) = edition.figures {
        crate::editorial_figures::validate_whole_book_figures_for_profile(book, settings, figures, edition.profile_id)?;
    }
    Ok(())
}

/// Shared no-write validation with explicit verified chapter opener art.
pub fn validate_whole_book_opened_edition(
    book: &Book, settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
    has_cover: bool, openers: &crate::MetChapterOpener<'_>,
) -> Result<(), ExportError> {
    crate::whole_book::validate_options(book, edition.options, has_cover)?;
    crate::premium_candidate::Candidate::new(edition.profile_id, true)?;
    if let Some(figures) = edition.figures { crate::editorial_figures::validate_whole_book_figures_for_profile(book, settings, figures, edition.profile_id)?; }
    crate::validate_met_chapter_openers(book, settings, openers)
}

/// Shared no-write validation for the closed opener allowlist, including Getty.
pub fn validate_whole_book_approved_opened_edition(
    book: &Book, settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
    has_cover: bool, openers: &crate::ApprovedChapterOpener<'_>,
) -> Result<(), ExportError> {
    crate::whole_book::validate_options(book, edition.options, has_cover)?;
    crate::premium_candidate::Candidate::new(edition.profile_id, true)?;
    if let Some(figures) = edition.figures {
        crate::editorial_figures::validate_whole_book_figures_for_profile(book, settings, figures, edition.profile_id)?;
    }
    crate::validate_approved_chapter_openers(book, settings, openers)
}

/// The closed additions supported by the process-local whole-book preview.
#[derive(Default)]
pub struct WholeBookMemoryOptions<'a> {
    pub cover_direction: Option<abf_visual::offline_cover::CoverDirection>,
    pub texture: Option<&'a [u8]>,
    pub openers: Option<crate::ApprovedChapterOpener<'a>>,
    pub classical: Option<(&'a abf_layout::classical_plan::ClassicalChapterPlan, &'a [u8])>,
    pub system_message_panels: bool,
}

const MEMORY_EPUB_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Default)]
struct MemoryEpub(Cursor<Vec<u8>>);

impl Write for MemoryEpub {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.position().saturating_add(bytes.len() as u64) > MEMORY_EPUB_SIZE {
            return Err(io::Error::other("in-memory EPUB exceeds 64 MiB"));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Seek for MemoryEpub {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let previous = self.0.position();
        let pos = self.0.seek(to)?;
        if pos > MEMORY_EPUB_SIZE {
            self.0.set_position(previous);
            return Err(io::Error::other("in-memory EPUB exceeds 64 MiB"));
        }
        Ok(pos)
    }
}

fn open_epub_output(path: &Path) -> Result<File, ExportError> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(File::create(path)?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BilingualDirection {
    LeftToRight,
    RightToLeft,
}

impl EpubExporter {
    /// 构造导出器。
    pub fn new(
        css: impl Into<String>,
        body_class: impl Into<String>,
        settings: LayoutSettings,
        language: impl Into<String>,
    ) -> Self {
        Self {
            css: css.into(),
            body_class: body_class.into(),
            settings,
            language: language.into(),
            colophon: false,
            title_page: false,
            channel: None,
            embedded_fonts: Vec::new(),
            accessibility: crate::a11y_meta::AccessibilityMetadata::default(),
        }
    }

    /// 附加可选嵌入字体（导出前校验魔数与文件名安全性）。
    pub fn with_embedded_fonts(mut self, fonts: Vec<EmbeddedFont>) -> Self {
        self.embedded_fonts = fonts;
        self
    }

    /// 设置可达性发现元数据。
    pub fn with_accessibility(mut self, a11y: crate::a11y_meta::AccessibilityMetadata) -> Self {
        self.accessibility = a11y;
        self
    }

    /// 设置发行渠道（注入渠道专属 OPF 元数据）。
    pub fn with_channel(mut self, channel: Option<crate::channel::Channel>) -> Self {
        self.channel = channel;
        self
    }

    /// 开启标准版权页（元数据齐备时生效）。
    pub fn with_colophon(mut self, on: bool) -> Self {
        self.colophon = on;
        self
    }

    /// 开启扉页（正文前，不列入目录）。
    pub fn with_title_page(mut self, on: bool) -> Self {
        self.title_page = on;
        self
    }

    /// 导出 EPUB 到指定路径（`cover_svg` 可选）。
    pub fn export(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_with_links(book, cover_svg, &[], out_path)
    }

    pub fn validate_section_navigation(book: &Book) -> Result<(), ExportError> {
        SectionNavigation::prepare(book).map(|_| ())
    }

    pub fn export_with_section_navigation(
        &self, book: &Book, cover_svg: Option<&str>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let sections = SectionNavigation::prepare(book)?;
        let docs = crate::html::render_chapters_with_sections(book, &self.settings, &self.body_class, &self.language);
        let (_, chapters) = self.package_edition_to(book, cover_svg, &[], docs, None,
            None, None, None, None, Some(&sections), || open_epub_output(out_path))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Optionally append escaped publisher links. The normal EPUB export is unchanged.
    pub fn export_with_links(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        links: &[crate::PublisherLink],
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_edition(book, cover_svg, links, AnnotationPlacement::ChapterNotes, out_path)
    }

    /// Export the already audience-filtered answer booklet with its own
    /// chapter headings and answer rhythm. Reject unfiltered inputs.
    pub fn export_answer_booklet(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        inject_typography: bool, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        use abf_layout::textbook::{compile_textbook_edition, TextbookEdition};
        let filtered = compile_textbook_edition(book, TextbookEdition::AnswerBooklet)
            .map_err(|err| ExportError::Layout(err.to_string()))?;
        if book.chapters.is_empty() || filtered.omitted_blocks != 0 || filtered.omitted_chapters != 0
            || book.chapters.iter().any(|chapter| chapter.title.trim().is_empty())
        {
            return Err(ExportError::Layout("Answer booklet layout requires only explicit answers and their nonempty chapter titles".into()));
        }
        let mut styled = self.clone();
        if inject_typography && !styled.settings.vertical {
            styled.css.push_str(crate::html::ANSWER_BOOKLET_CSS);
        }
        let docs = crate::html::render_answer_booklet_chapters(book, &styled.settings, &styled.body_class, &styled.language);
        styled.package_edition(book, cover_svg, links, docs, None, None, None, None, out_path)
    }

    /// Explicit locale for every translated span in the reviewed bilingual copy.
    /// Source metadata, root direction, chapter notes and default EPUB remain unchanged.
    pub fn export_with_bilingual_span_locale(
        &self, book: &Book, target_language: &str, direction: BilingualDirection,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let mut parts = target_language.split('-');
        let primary = parts.next().unwrap_or_default();
        let valid = target_language.len() <= 64 && (2..=8).contains(&primary.len())
            && primary.bytes().all(|b| b.is_ascii_alphabetic())
            && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()));
        if !self.settings.enable_bilingual || !valid || target_language.eq_ignore_ascii_case(&self.language)
            || !book.chapters.iter().flat_map(|chapter| &chapter.blocks).any(|block| block.translation.is_some()) {
            return Err(ExportError::Layout("bilingual locale requires eligible translations and an explicit distinct valid target language".into()));
        }
        let locale = crate::html::BilingualSpanLocale {
            language: target_language,
            direction: match direction {
                BilingualDirection::LeftToRight => "ltr",
                BilingualDirection::RightToLeft => "rtl",
            },
        };
        let docs = crate::html::render_chapters_with_bilingual_locale(
            book, &self.settings, &self.body_class, &self.language, &locale,
        );
        self.package_edition(book, None, &[], docs, None, None, None, None, out_path)
    }

    /// Opt-in authored chapter groups in the reflowable EPUB TOC only.
    pub fn export_with_volumes(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        links: &[crate::PublisherLink],
        volumes: &[EpubVolume],
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        if volumes.is_empty() { return self.export_with_links(book, cover_svg, links, out_path); }
        let nav = EpubVolumeNav::new(book, volumes)?;
        let docs = render_chapters_with_annotations(book, &self.settings, &self.body_class, &self.language, AnnotationPlacement::ChapterNotes);
        self.package_edition(book, cover_svg, links, docs, None, Some(&nav), None, None, out_path)
    }

    /// Choose annotation placement without modifying the manuscript or default EPUB path.
    pub fn export_with_annotations(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        placement: AnnotationPlacement,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_edition(book, cover_svg, &[], placement, out_path)
    }

    /// Opt in to logical scholarly EPUB references and term index, without changing
    /// the default reflowable/annotation edition. This is not printed-page indexing.
    pub fn export_scholarly(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let docs = crate::scholarly::render_scholarly_xhtml(book, &self.settings, &self.body_class, &self.language)
            .map_err(|err| ExportError::Layout(err.to_string()))?;
        self.package_edition(book, cover_svg, &[], docs, None, None, None, None, out_path)
    }

    /// Package provided local MPEG Layer III narration as EPUB 3 Media Overlays.
    /// Clips reference original zero-based chapter/block indices and must follow
    /// reading order. No speech synthesis or playback verification is performed.
    pub fn export_with_media_overlays(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        tracks: &[NarrationTrack<'_>],
        clips: &[NarrationClip],
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let docs = crate::html::render_chapters_with_media_anchors(
            book, &self.settings, &self.body_class, &self.language,
        );
        let overlay = PreparedOverlay::compile(&docs, tracks, clips)?;
        self.package_edition(book, cover_svg, &[], docs, Some(&overlay), None, None, None, out_path)
    }

    fn export_edition(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        links: &[crate::PublisherLink],
        placement: AnnotationPlacement,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let docs = render_chapters_with_annotations(book, &self.settings, &self.body_class, &self.language, placement);
        self.package_edition(book, cover_svg, links, docs, None, None, None, None, out_path)
    }

    /// Export a closed editorial recipe using the standard EPUB manuscript and note structure.
    pub fn export_with_editorial(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        edition: &crate::EditorialEdition,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_with_editorial_presentation(book, cover_svg, &[], edition, &[], out_path)
    }

    /// Compose closed editorial styling, typed publisher links, and authored volume
    /// TOC grouping in one reflowable EPUB without reordering the manuscript spine.
    pub fn export_with_editorial_presentation(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        links: &[crate::PublisherLink],
        edition: &crate::EditorialEdition,
        volumes: &[EpubVolume],
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let plan = crate::editorial::EditorialPlan::new(book, edition)?;
        let nav = if volumes.is_empty() { None } else { Some(EpubVolumeNav::new(book, volumes)?) };
        let docs = crate::html::render_editorial_chapters(book, &self.settings, &self.body_class, &self.language, &plan);
        let mut styled = self.clone();
        styled.css.push('\n');
        styled.css.push_str(crate::editorial::CSS);
        styled.package_edition(book, cover_svg, links, docs, None, nav.as_ref(), None, None, out_path)
    }

    /// Embed exact verified local art at explicit, accessible block anchors.
    pub fn export_with_editorial_and_figures(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::EditorialEdition,
        selection: &crate::MetFigureEdition<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let figures = crate::editorial_figures::PreparedFigures::new(book, &self.settings, selection)?;
        self.export_illustrated(book, cover_svg, edition, &figures, out_path)
    }

    /// Apply the exact approved local Paper001 fiber tile to chapter headers only.
    pub fn export_with_editorial_figures_and_texture<'a>(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::EditorialEdition,
        selection: &'a crate::MetFigureEdition<'a>, texture_png: &'a [u8], out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        crate::validate_editorial_texture(texture_png)?;
        let mut figures = crate::editorial_figures::PreparedFigures::new(book, &self.settings, selection)?;
        figures.texture = Some(texture_png);
        self.export_illustrated(book, cover_svg, edition, &figures, out_path)
    }

    /// Render an implemented premium preview from the canonical finite profile catalog.
    /// Candidate styling preserves manuscript/notes/figure order and ordinary EPUB fallback.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_premium_candidate(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], profile_id: &str, figures: Option<&crate::MetFigureEdition<'_>>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let candidate = crate::premium_candidate::Candidate::new(profile_id, figures.is_some())?;
        let figures = figures.map(|f| crate::editorial_figures::PreparedFigures::new(book, &self.settings, f)).transpose()?;
        let nav = if volumes.is_empty() { None } else { Some(EpubVolumeNav::new(book, volumes)?) };
        let docs = crate::html::render_candidate_chapters(book, &self.settings, &self.body_class, &self.language, &candidate, figures.as_ref(), AnnotationPlacement::ChapterNotes, false);
        let mut styled = self.clone();
        styled.css.push_str(crate::premium_candidate::BASE);
        if figures.is_some() { styled.css.push_str(crate::editorial_figures::FIGURE_CSS); }
        styled.css.push_str(candidate.css());
        styled.package_edition(book, cover_svg, links, docs, None, nav.as_ref(), figures.as_ref(), None, out_path)
    }

    fn export_illustrated(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::EditorialEdition,
        figures: &crate::editorial_figures::PreparedFigures<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let plan = crate::editorial::EditorialPlan::new(book, edition)?;
        let docs = crate::html::render_illustrated_chapters(book, &self.settings, &self.body_class, &self.language, &plan, figures);
        let mut styled = self.clone();
        styled.css.push('\n');
        styled.css.push_str(crate::editorial::CSS);
        styled.css.push_str(crate::editorial_figures::FIGURE_CSS);
        if figures.texture.is_some() {
            styled.css.push_str("\n/* Paper001 fiber derivative, ambientCG / CC0 1.0 */ .abf-figure-chapter-header { background-image:url(images/editorial-paper.png); background-size:14em 14em; background-blend-mode:multiply; }\n");
        }
        styled.package_edition(book, cover_svg, &[], docs, None, None, Some(figures), None, out_path)
    }

    /// Opt-in sequential EPUB with real front-/body-/backmatter and one official
    /// nav resource in the reading order. The supplied cover is locally rendered.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_edition(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_whole(book, cover_svg, links, volumes, edition, None, None, None, false, out_path)
    }

    /// Linear screen-caption proof for the horizontally laid out specimen catalog only.
    /// The EPUB content, embedded assets, and spine are unchanged.
    pub fn export_with_compact_linear_specimen(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        Self::validate_compact_linear_specimen(&self.settings, edition)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::CompactLinearSpecimen, || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Shared read-only check for an explicit CompactLinear selection.
    pub fn validate_compact_linear_specimen(
        settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
    ) -> Result<(), ExportError> {
        if settings.vertical || edition.profile_id != "specimen-catalog" || edition.figures.is_none() {
            return Err(ExportError::Layout("compact-linear requires a horizontal specimen-catalog whole-book with an approved body figure".into()));
        }
        Ok(())
    }

    /// Choose the reviewed compact on-page credit for exact Waves70033 only.
    /// The full verified figure-credit document and all author content stay unchanged.
    pub fn export_with_compact_waves_caption_credit(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        Self::validate_compact_waves_caption_credit(&self.settings, edition)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::CompactWavesCaptionCredit,
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Check the exact approved asset and eligible whole-book profile before output.
    pub fn validate_compact_waves_caption_credit(
        settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
    ) -> Result<(), ExportError> {
        let invalid = || ExportError::Layout("compact-waves requires horizontal double-caption with the exact approved Met70033 body figure".into());
        if settings.vertical || edition.profile_id != "double-caption" { return Err(invalid()); }
        let figures = edition.figures.ok_or_else(invalid)?;
        if crate::editorial_figures::met_figure_asset_key(figures.bytes).ok() != Some("met-70033") {
            return Err(invalid());
        }
        Ok(())
    }

    /// Short on-page credit for the exact Met 54400 scene plate. The full
    /// verified credit stays in the back matter; authored caption and alt stay live.
    pub fn export_with_compact_scene_caption_credit(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        opening: Option<crate::ApprovedChapterOpener<'_>>, system_message_panels: bool, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        Self::validate_compact_scene_caption_credit(&self.settings, edition, opening.as_ref())?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, opening, None, system_message_panels, None, None, WholeBookFlow::CompactSceneCaptionCredit,
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Exact approved scene and supported reflowable narrative mode; never another image.
    pub fn validate_compact_scene_caption_credit(
        settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
        opening: Option<&crate::ApprovedChapterOpener<'_>>,
    ) -> Result<(), ExportError> {
        let rejected = || ExportError::Layout("compact-scene-met54400 requires a horizontal narrative profile, the exact Met54400 scene plate, and no opener other than the approved Getty photograph".into());
        if settings.vertical || !matches!(edition.profile_id, "illustration-lead" | "manuscript-frame")
            || opening.is_some_and(|selected| selected.asset != crate::ChapterOpenerAsset::Getty104Jbv)
        {
            return Err(rejected());
        }
        let figure = edition.figures.ok_or_else(rejected)?;
        if crate::editorial_figures::met_figure_asset_key(figure.bytes).ok() != Some("met-54400") {
            return Err(rejected());
        }
        Ok(())
    }

    /// Text-only centered-gate EPUB with distinguishable reflow continuations
    /// for longer typed verse; ordinary and short verse retain their current form.
    pub fn export_with_hanging_verse_continuations(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        Self::validate_hanging_verse_continuations(book, &self.settings, edition)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::HangingVerseContinuations,
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    pub fn validate_hanging_verse_continuations(
        book: &Book, settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
    ) -> Result<(), ExportError> {
        if settings.vertical || edition.profile_id != "centered-gate" || edition.figures.is_some()
            || !crate::html::has_hanging_verse(book)
        {
            return Err(ExportError::Layout("hanging-continuations requires horizontal text-only centered-gate with a longer typed stanza".into()));
        }
        Ok(())
    }

    /// A dedicated screen presentation for the one approved archival plate
    /// and its immediately-following authored prose. No print rule is changed.
    pub fn export_editorial_plate_commentary(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        pair: &crate::EditorialPlateCommentary, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        Self::validate_editorial_plate_commentary(book, &self.settings, edition, pair)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::EditorialPlateCommentary(pair),
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    pub fn validate_editorial_plate_commentary(
        book: &Book, settings: &LayoutSettings, edition: &crate::WholeBookEdition<'_>,
        pair: &crate::EditorialPlateCommentary,
    ) -> Result<(), ExportError> {
        if settings.vertical || edition.profile_id != "editorial-spread" {
            return Err(ExportError::Layout("Editorial plate commentary requires horizontal editorial-spread".into()));
        }
        let figures = edition.figures.ok_or_else(|| ExportError::Layout("Editorial plate commentary requires one explicit archival body plate".into()))?;
        crate::editorial_figures::PreparedFigures::new_whole_book(book, settings, figures)?
            .bind_editorial_pair(book, settings, pair)
    }

    /// Explicitly opt in to the approved Paper001 tile on whole-book chapter openers only.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_and_texture(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>, texture_png: &[u8],
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        crate::validate_editorial_texture(texture_png)?;
        self.export_whole(book, cover_svg, links, volumes, edition, Some(texture_png), None, None, false, out_path)
    }

    /// Compose exact explicitly anchored chapter opener art with an optional body plate.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_and_openers(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        openers: &crate::MetChapterOpener<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_whole(book, cover_svg, links, volumes, edition, None, Some(openers.into()), None, false, out_path)
    }

    /// Opt in to both approved opener roles; neither asset is inferred or fetched.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_and_decorations(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        openers: &crate::MetChapterOpener<'_>, texture_png: &[u8], out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        crate::validate_editorial_texture(texture_png)?;
        self.export_whole(book, cover_svg, links, volumes, edition, Some(texture_png), Some(openers.into()), None, false, out_path)
    }

    /// Use one explicitly declared exact allowlisted opener. A separate paper
    /// selection remains optional; no runtime resource acquisition is performed.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_and_approved_openers(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        openers: &crate::ApprovedChapterOpener<'_>, texture_png: Option<&[u8]>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        if let Some(texture) = texture_png {
            crate::validate_editorial_texture(texture)?;
        }
        self.export_whole(book, cover_svg, links, volumes, edition, texture_png, Some(*openers), None, false, out_path)
    }

    /// Apply an exact author-supplied classical chapter layout only to a whole Folio Quiet EPUB.
    #[allow(clippy::too_many_arguments)]
    pub fn export_classical_whole_book(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        plan: &abf_layout::classical_plan::ClassicalChapterPlan, source: &[u8],
        texture: Option<&[u8]>, openers: Option<crate::ApprovedChapterOpener<'_>>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let slots = resolve_classical_whole(book, edition, plan, source)?;
        if let Some(texture) = texture { crate::validate_editorial_texture(texture)?; }
        self.export_whole(book, cover_svg, links, volumes, edition, texture, openers, Some(&slots), false, out_path)
    }

    /// Narrative whole-book EPUB with neutral panels for explicit Chinese system labels.
    /// This does not change the source text, notes, dialogue, or asset permissions.
    #[allow(clippy::too_many_arguments)]
    pub fn export_narrative_whole_book(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        texture: Option<&[u8]>, openers: Option<crate::ApprovedChapterOpener<'_>>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        if let Some(texture) = texture { crate::validate_editorial_texture(texture)?; }
        self.export_whole(book, cover_svg, links, volumes, edition, texture, openers, None, true, out_path)
    }

    /// Explicit source-bound paper choices per chapter, separate from the global Paper001 path.
    /// This exporter does not load assets or infer a pattern for unassigned chapters.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_chapter_papers(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        source: &[u8], plan: &crate::ChapterPaperPlan<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_whole_chapter_papers(book, cover_svg, links, volumes, edition, source, plan, None, out_path)
    }

    /// Compose explicit verified foreground art with per-chapter paper and any authorized body plate.
    /// Art and paper are separately preflighted against the same manuscript; nothing is inferred.
    #[allow(clippy::too_many_arguments)]
    pub fn export_with_whole_book_chapter_papers_and_openers(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        source: &[u8], plan: &crate::ChapterPaperPlan<'_>,
        opener: &crate::ApprovedChapterOpener<'_>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        self.export_whole_chapter_papers(book, cover_svg, links, volumes, edition, source, plan, Some(*opener), out_path)
    }

    /// Render explicitly selected authored turns in the normal reading column.
    pub fn export_with_dialogue_reading_turns(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        turns: &[crate::DialogueReadingTurn], out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::DialogueReadingWidth(turns),
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Add an explicitly authored reader-facing edition history, never private revisions.
    pub fn export_with_public_edition_history(
        &self, book: &Book, cover_svg: Option<&str>, edition: &crate::WholeBookEdition<'_>,
        history: &[crate::PublicEditionHistoryEntry], out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        crate::validate_public_edition_history(history)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, None, WholeBookFlow::EditionHistory(history),
            || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    #[allow(clippy::too_many_arguments)]
    fn export_whole_chapter_papers(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>,
        source: &[u8], plan: &crate::ChapterPaperPlan<'_>,
        opener: Option<crate::ApprovedChapterOpener<'_>>, out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let papers = crate::whole_texture::PreparedChapterPapers::new(book, &self.settings, source, plan)?;
        let (_, chapters) = self.export_whole_to(
            book, cover_svg, links, volumes, edition, None, opener, None, false, Some(&papers), None, WholeBookFlow::Default,
            || open_epub_output(out_path),
        )?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    /// Produce a bounded EPUB from a validated, already ingested local snapshot.
    /// No paths, custom cover XML, publisher links, or volume assignment are accepted.
    pub fn render_whole_book_bytes(
        &self, book: &Book, edition: &crate::WholeBookEdition<'_>,
        options: &WholeBookMemoryOptions<'_>,
    ) -> Result<Vec<u8>, ExportError> {
        self.render_whole_book_bytes_impl(book, edition, options, None)
    }

    /// Render the exact offline Moon Plum half-title in the normal bounded memory sink.
    pub fn render_whole_book_bytes_with_moon_plum(
        &self, book: &Book, edition: &crate::WholeBookEdition<'_>,
        options: &WholeBookMemoryOptions<'_>, image: &[u8],
    ) -> Result<Vec<u8>, ExportError> {
        let art = crate::whole_book::HalfTitleArtwork::checked(edition, image)?;
        if options.texture.is_some() || options.openers.is_some() || options.classical.is_some()
            || options.system_message_panels
        {
            return Err(ExportError::Layout("Moon Plum cannot be combined with chapter openers, paper textures, classical chapters or system messages".into()));
        }
        self.render_whole_book_bytes_impl(book, edition, options, Some(&art))
    }

    fn render_whole_book_bytes_impl(
        &self, book: &Book, edition: &crate::WholeBookEdition<'_>,
        options: &WholeBookMemoryOptions<'_>,
        half_title_art: Option<&crate::whole_book::HalfTitleArtwork<'_>>,
    ) -> Result<Vec<u8>, ExportError> {
        use abf_visual::offline_cover::{render_offline_cover, CoverDirection, NarrativeArtwork};
        let fail = |message: &str| ExportError::Layout(message.into());
        let manuscript_cap = 8 * 1024 * 1024;
        if book.chapters.len() > 4096 || book.total_blocks() > 100_000 {
            return Err(fail("in-memory EPUB exceeds chapter or block bounds"));
        }
        let text_bytes = book.chapters.iter().fold(0usize, |total, chapter| {
            chapter.blocks.iter().fold(total.saturating_add(chapter.title.len()), |count, block| {
                count.saturating_add(block.text.len()).saturating_add(
                    block.translation.as_ref().map_or(0, String::len))
            })
        });
        // Allow bounded chapter titles repeated once from the source IR.
        if text_bytes > 2 * manuscript_cap
            || options.classical.is_some_and(|(_, bytes)| bytes.len() > manuscript_cap)
            || edition.figures.is_some_and(|figures| figures.bytes.len() > 8 * 1024 * 1024)
            || options.openers.is_some_and(|openers| openers.bytes.len() > 8 * 1024 * 1024)
            || options.texture.is_some_and(|image| image.len() > 128 * 1024)
        {
            return Err(fail("in-memory EPUB exceeds text or approved asset bounds"));
        }
        if edition.options.cover_page != options.cover_direction.is_some() {
            return Err(fail("in-memory EPUB requires an explicit cover direction exactly when a cover is requested"));
        }
        if options.system_message_panels
            && (options.cover_direction != Some(CoverDirection::NarrativeWindow) || options.classical.is_some())
        {
            return Err(fail("system_message_panels requires narrative_window and cannot be combined with classical chapters"));
        }
        if let Some(texture) = options.texture { crate::validate_editorial_texture(texture)?; }
        let classical = options.classical.map(|(plan, source)| {
            resolve_classical_whole(book, edition, plan, source)
        }).transpose()?;
        let cover = options.cover_direction.map(|direction| {
            render_offline_cover(&book.meta, direction, NarrativeArtwork::OriginalAbstract)
                .map_err(|error| ExportError::Layout(error.to_string()))
        }).transpose()?;
        let (sink, _) = self.export_whole_to(book, cover.as_ref().map(|cover| cover.svg.as_str()),
            &[], &[], edition, options.texture, options.openers, classical.as_deref(),
            options.system_message_panels, None, half_title_art, WholeBookFlow::Default, || Ok(MemoryEpub::default()))?;
        Ok(sink.0.into_inner())
    }

    /// Upper bound for the single exact local Moon Plum half-title JPEG.
    pub const MOON_PLUM_HALF_TITLE_BYTES: u64 = 169_894;

    /// Check selection and exact asset without writing or creating any output.
    pub fn validate_moon_plum_half_title(
        edition: &crate::WholeBookEdition<'_>, image: &[u8],
    ) -> Result<(), ExportError> {
        crate::whole_book::HalfTitleArtwork::checked(edition, image).map(|_| ())
    }

    /// Opt-in prototype: use only the exact locally verified Moon Plum vignette on
    /// a folio-quiet half-title. No original-sized image or remote resource is loaded.
    pub fn export_with_moon_plum_half_title(
        &self, book: &Book, cover_svg: Option<&str>,
        edition: &crate::WholeBookEdition<'_>, moon_plum_jpeg: &[u8], out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let art = crate::whole_book::HalfTitleArtwork::checked(edition, moon_plum_jpeg)?;
        let (_, chapters) = self.export_whole_to(book, cover_svg, &[], &[], edition,
            None, None, None, false, None, Some(&art), WholeBookFlow::Default, || Ok(File::create_new(out_path)?))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    #[allow(clippy::too_many_arguments)]
    fn export_whole(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>, texture: Option<&[u8]>,
        opening: Option<crate::ApprovedChapterOpener<'_>>,
        classical: Option<&[Option<abf_layout::classical_plan::ResolvedClassicalChapter>]>,
        system_message_panels: bool,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let (_, chapters) = self.export_whole_to(book, cover_svg, links, volumes, edition,
            texture, opening, classical, system_message_panels, None, None, WholeBookFlow::Default, || open_epub_output(out_path))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    #[allow(clippy::too_many_arguments)]
    fn export_whole_to<W: Write + Seek>(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        volumes: &[EpubVolume], edition: &crate::WholeBookEdition<'_>, texture: Option<&[u8]>,
        opening: Option<crate::ApprovedChapterOpener<'_>>,
        classical: Option<&[Option<abf_layout::classical_plan::ResolvedClassicalChapter>]>,
        system_message_panels: bool, chapter_papers: Option<&crate::whole_texture::PreparedChapterPapers<'_>>,
        half_title_art: Option<&crate::whole_book::HalfTitleArtwork<'_>>,
        reading_flow: WholeBookFlow<'_>,
        output: impl FnOnce() -> Result<W, ExportError>,
    ) -> Result<(W, usize), ExportError> {
        crate::whole_book::validate_options(book, edition.options, cover_svg.is_some_and(|s| !s.trim().is_empty()))?;
        let mut candidate = crate::premium_candidate::Candidate::new(edition.profile_id, edition.figures.is_some() || opening.is_some())?;
        candidate.system_message_panels = system_message_panels;
        candidate.compact_waves_credit = reading_flow == WholeBookFlow::CompactWavesCaptionCredit;
        candidate.hanging_verse_lines = reading_flow == WholeBookFlow::HangingVerseContinuations;
        if let WholeBookFlow::DialogueReadingWidth(turns) = reading_flow {
            candidate.dialogue_reading_turns = crate::whole_book::prepare_dialogue_reading_turns(book, &self.settings, edition.profile_id, turns)?;
        }
        let openers = opening.map(|o| crate::html::chapter_openers::PreparedChapterOpeners::new_approved(book, &self.settings, o)).transpose()?;
        let mut figures = edition.figures.map(|f| crate::editorial_figures::PreparedFigures::new_whole_book(book, &self.settings, f)).transpose()?;
        if let Some(figures) = &mut figures {
            figures.validate_profile(edition.profile_id)?;
            if let WholeBookFlow::EditorialPlateCommentary(pair) = reading_flow {
                figures.bind_editorial_pair(book, &self.settings, pair)?;
            }
            if reading_flow == WholeBookFlow::CompactSceneCaptionCredit {
                figures.use_compact_scene_credit();
            }
        }
        let nav = if volumes.is_empty() { None } else { Some(EpubVolumeNav::new(book, volumes)?) };
        let mut styled = self.clone();
        styled.body_class.push_str(" abf-whole-edition");
        if texture.is_some() { styled.body_class.push_str(" abf-whole-textured"); }
        let mut docs = match classical {
            Some(slots) => crate::html::render_classical_chapters(book, &self.settings, &styled.body_class, &self.language, &candidate, figures.as_ref(), edition.options.notes.placement(), openers.as_ref(), slots),
            None => crate::html::render_candidate_chapters_with_openers(book, &self.settings, &styled.body_class, &self.language, &candidate, figures.as_ref(), edition.options.notes.placement(), true, openers.as_ref()),
        };
        if let Some(papers) = chapter_papers {
            papers.mark_chapters(&mut docs, &styled.body_class)?;
        }
        styled.css.push_str(crate::premium_candidate::BASE);
        if figures.is_some() { styled.css.push_str(crate::editorial_figures::FIGURE_CSS); }
        styled.css.push_str(candidate.css());
        styled.css.push_str(crate::whole_book::CSS);
        styled.css.push_str(crate::whole_nav::CSS);
        if half_title_art.is_some() { styled.css.push_str(crate::whole_book::HALF_TITLE_ART_CSS); }
        if figures.as_ref().is_some_and(|f| f.is_archival()) { styled.css.push_str(crate::editorial_figures::ARCHIVAL_CSS); }
        if figures.as_ref().is_some_and(|f| f.is_screen_study()) { styled.css.push_str(crate::editorial_figures::SCREEN_STUDY_CSS); }
        if classical.is_some() { styled.css.push_str(crate::whole_book::CLASSICAL_CSS); }
        if system_message_panels { styled.css.push_str(crate::whole_book::NARRATIVE_SYSTEM_CSS); }
        if texture.is_some() { styled.css.push_str(crate::whole_texture::CSS); }
        if let Some(papers) = chapter_papers { styled.css.push_str(&papers.css()); }
        if let Some(selected) = &openers { selected.append_styles(&mut styled.css); }
        if reading_flow == WholeBookFlow::CompactLinearSpecimen { styled.css.push_str(COMPACT_LINEAR_SPECIMEN_CSS); }
        if candidate.hanging_verse_lines { styled.css.push_str(crate::html::HANGING_VERSE_CSS); }
        if !candidate.dialogue_reading_turns.is_empty() { styled.css.push_str(crate::whole_book::DIALOGUE_READING_CSS); }
        if matches!(reading_flow, WholeBookFlow::EditorialPlateCommentary(_)) {
            styled.css.push_str(crate::editorial_figures::EDITORIAL_PLATE_COMPANION_CSS);
        }
        let edition_history = if let WholeBookFlow::EditionHistory(entries) = reading_flow {
            styled.css.push_str(crate::whole_book::EDITION_HISTORY_CSS);
            Some(entries)
        } else { None };
        let opener_asset = openers.as_ref().map(|o| (o.path.as_str(), o.bytes, o.credit));
        styled.package_edition_to(book, cover_svg, links, docs, None, nav.as_ref(), figures.as_ref(), Some(crate::whole_texture::WholePackage { options: edition.options, edition_history, nav_style: crate::whole_nav::WholeNavStyle::from_profile(edition.profile_id), texture, chapter_papers, opener_asset }), half_title_art, None, output)
    }

    #[allow(clippy::too_many_arguments)]
    fn package_edition(
        &self,
        book: &Book,
        cover_svg: Option<&str>,
        links: &[crate::PublisherLink],
        docs: Vec<RenderedDoc>,
        overlays: Option<&PreparedOverlay<'_>>,
        volumes: Option<&EpubVolumeNav<'_>>,
        figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
        whole: Option<crate::whole_texture::WholePackage<'_>>,
        out_path: &Path,
    ) -> Result<EpubReport, ExportError> {
        let (_, chapters) = self.package_edition_to(book, cover_svg, links, docs, overlays,
            volumes, figures, whole, None, None, || open_epub_output(out_path))?;
        Ok(EpubReport { path: out_path.to_path_buf(), chapters, bytes: std::fs::metadata(out_path)?.len() })
    }

    #[allow(clippy::too_many_arguments)]
    fn package_edition_to<W: Write + Seek>(
        &self, book: &Book, cover_svg: Option<&str>, links: &[crate::PublisherLink],
        mut docs: Vec<RenderedDoc>, overlays: Option<&PreparedOverlay<'_>>,
        volumes: Option<&EpubVolumeNav<'_>>,
        figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
        whole: Option<crate::whole_texture::WholePackage<'_>>,
        half_title_art: Option<&crate::whole_book::HalfTitleArtwork<'_>>,
        sections: Option<&SectionNavigation>,
        output: impl FnOnce() -> Result<W, ExportError>,
    ) -> Result<(W, usize), ExportError> {
        for font in &self.embedded_fonts {
            font.validate()?;
        }
        let mut zw = ZipWriter::new(output()?);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // mimetype 必须为首个条目且不压缩。
        zw.start_file("mimetype", stored)?;
        zw.write_all(b"application/epub+zip")?;

        zw.start_file("META-INF/container.xml", deflate)?;
        zw.write_all(CONTAINER_XML.as_bytes())?;

        if whole.is_none() && self.colophon {
            if let Some(c) = crate::render_colophon(book, &self.language) {
                docs.push(c);
            }
        }
        if whole.is_none() && self.title_page {
            docs.insert(0, render_title_page(book, &self.body_class, &self.language));
        }

        if !links.is_empty() {
            docs.push(RenderedDoc {
                path: "text/publisher-links.xhtml".into(),
                title: "出版信息链接".into(),
                content: crate::html::xhtml_document(
                    "出版信息链接", &self.body_class, &self.language,
                    &crate::render_publisher_links(links, false),
                ),
                in_toc: true,
            });
        }

        let whole_tile = whole.as_ref().and_then(|extra| extra.texture);
        let chapter_papers = whole.as_ref().and_then(|extra| extra.chapter_papers);
        let tile = whole_tile.or_else(|| chapter_papers.and_then(|p| p.paper001))
            .or_else(|| figures.and_then(|f| f.texture));
        let crease = chapter_papers.and_then(|p| p.paper003);
        let opener_asset = whole.as_ref().and_then(|extra| extra.opener_asset);
        // Same path means the exact same allowlisted byte digest/asset identity.
        let opener_only = opener_asset.filter(|(path, _, _)| figures.is_none_or(|f| f.path.as_str() != *path));
        let nav_presentation = whole.as_ref().map(|extra| extra.nav_style);
        let nav_at = whole.map(|extra| {
            let options = extra.options;
                        let credits = figures.map(|f| crate::editorial_figures::VerifiedFigureCredit::from(f.asset)).into_iter()
                .chain(extra.opener_asset.map(|(_, _, asset)| asset))
                .chain(half_title_art.map(|art| art.credit())).collect::<Vec<_>>();
            let mut rear = crate::whole_book::rear(book, &self.body_class, &self.language, options, &credits);
            let paper_credit = if extra.texture.is_some() {
                Some(crate::whole_texture::credits(&self.body_class, &self.language))
            } else {
                extra.chapter_papers.filter(|p| p.has_texture()).map(|p| p.credits(&self.body_class, &self.language))
            };
            if let Some(credit) = paper_credit {
                let at = rear.iter().position(|doc| doc.path == "text/edition.xhtml").unwrap_or(rear.len());
                rear.insert(at, credit);
            }
            if let Some(history) = extra.edition_history {
                rear.push(crate::whole_book::edition_history(&self.body_class, &self.language, history));
            }
            docs.extend(rear);
            let front = crate::whole_book::front_with_artwork(book, &self.body_class, &self.language, options, half_title_art);
            let front_len = front.len();
            docs.splice(0..0, front);
            front_len
        });

        zw.start_file("OEBPS/content.opf", deflate)?;
        zw.write_all(build_opf(book, &docs, cover_svg.is_some(), &self.language, self.channel, None, figures, overlays, nav_at, tile.is_some(), crease.is_some(), opener_only.map(|(path, _, _)| path), half_title_art.is_some(), &self.embedded_fonts, &self.accessibility).as_bytes())?;

        zw.start_file("OEBPS/nav.xhtml", deflate)?;
        zw.write_all(build_nav(book, &docs, &self.language, "#bodymatter", volumes, nav_presentation, sections).as_bytes())?;

        let mut css_out = String::new();
        for font in &self.embedded_fonts {
            css_out.push_str(&font.font_face_css());
        }
        css_out.push_str(&self.css);
        zw.start_file("OEBPS/style.css", deflate)?;
        zw.write_all(css_out.as_bytes())?;

        for font in &self.embedded_fonts {
            zw.start_file(format!("OEBPS/fonts/{}", font.filename), stored)?;
            zw.write_all(&font.bytes)?;
        }

        if let Some(svg) = cover_svg {
            zw.start_file("OEBPS/images/cover.svg", deflate)?;
            zw.write_all(svg.as_bytes())?;
        }

        for d in &docs {
            zw.start_file(format!("OEBPS/{}", d.path), deflate)?;
            zw.write_all(d.content.as_bytes())?;
        }

        if let Some(figures) = figures {
            zw.start_file(format!("OEBPS/{}", figures.path), stored)?;
            zw.write_all(figures.bytes)?;
        }
        if let Some((path, bytes, _)) = opener_only {
            zw.start_file(format!("OEBPS/{path}"), stored)?;
            zw.write_all(bytes)?;
        }
        if let Some(art) = half_title_art {
            zw.start_file(format!("OEBPS/{}", crate::whole_book::HALF_TITLE_ART_PATH), stored)?;
            zw.write_all(art.bytes)?;
        }
        if let Some(texture) = tile {
            zw.start_file("OEBPS/images/editorial-paper.png", stored)?;
            zw.write_all(texture)?;
        }
        if let Some(crease) = crease {
            zw.start_file("OEBPS/images/editorial-paper-crease.png", stored)?;
            zw.write_all(crease)?;
        }
        if let Some(overlay) = overlays {
            for smil in &overlay.smil {
                zw.start_file(format!("OEBPS/{}", smil.path), deflate)?;
                zw.write_all(smil.content.as_bytes())?;
            }
            for (name, data) in &overlay.audio {
                zw.start_file(format!("OEBPS/{name}"), stored)?;
                zw.write_all(data)?;
            }
        }
        Ok((zw.finish()?, docs.len()))
    }
}

// Optional only: keep the original semantic flow and give the caption space
// beside a bounded image in paginated screen readers. No print or device claim.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WholeBookFlow<'a> {
    Default, CompactLinearSpecimen, CompactWavesCaptionCredit, CompactSceneCaptionCredit, HangingVerseContinuations,
    EditorialPlateCommentary(&'a crate::EditorialPlateCommentary),
    EditionHistory(&'a [crate::PublicEditionHistoryEntry]),
    DialogueReadingWidth(&'a [crate::DialogueReadingTurn]),
}

const COMPACT_LINEAR_SPECIMEN_CSS: &str = r#"
@media screen {
 .abf-whole-edition .abf-chapter.abf-candidate-specimen-catalog > .abf-editorial-figure { display:block; width:100%; margin:1.1em auto .88em; }
 .abf-whole-edition .abf-chapter.abf-candidate-specimen-catalog > .abf-editorial-figure + .abf-specimen-label { display:block; width:100%; margin:.52em auto 1.02em; }
 .abf-whole-edition .abf-chapter.abf-candidate-specimen-catalog .abf-editorial-figure img { max-height:55vh; max-height:min(55vh,340px); }
}
@supports selector(:has(+ .abf-specimen-label)) {
 @media screen {
  .abf-whole-edition .abf-chapter.abf-candidate-specimen-catalog > .abf-editorial-figure:has(+ .abf-specimen-label) { display:block; width:100%; margin:1.1em auto .88em; }
 }
}
"#;

fn resolve_classical_whole(
    book: &Book, edition: &crate::WholeBookEdition<'_>,
    plan: &abf_layout::classical_plan::ClassicalChapterPlan, source: &[u8],
) -> Result<Vec<Option<abf_layout::classical_plan::ResolvedClassicalChapter>>, ExportError> {
    if edition.profile_id != "folio-quiet" {
        return Err(ExportError::Layout("classical chapter layout requires the folio-quiet profile".into()));
    }
    plan.resolve(source, book).map_err(|e| ExportError::Layout(e.to_string()))
}

/// 打包已经校验的固定版式绘本。每页是一份独立 XHTML；图片必须是调用方
/// 提供的本地 PNG/JPEG/GIF 字节，以页面声明的相对路径作为键（例如 art/bird.png）。
/// 不读取文件路径、不获取远程资源、不覆盖既有 EPUB；未引用的图片不会写入。
pub fn export_picture_book(
    book: &Book,
    pages: &[abf_layout::picture_book::PictureBookPage],
    illustrations: &BTreeMap<String, Vec<u8>>,
    out_path: &Path,
) -> Result<EpubReport, ExportError> {
    if pages.is_empty() || book.meta.title.trim().is_empty() {
        return Err(ExportError::Layout("固定版式绘本需要书名和至少一页".into()));
    }
    let mut docs = Vec::with_capacity(pages.len());
    let mut assets = BTreeMap::new();
    let mut casefold_paths = BTreeMap::new();
    for (i, page) in pages.iter().enumerate() {
        let content = page
            .render_xhtml()
            .map_err(|err| ExportError::Layout(format!("第 {} 页：{err}", i + 1)))?;
        let art = &page.illustration.asset_path;
        let bytes = illustrations
            .get(art)
            .ok_or_else(|| ExportError::Layout(format!("未提供插图：{art}")))?;
        // Only embedded raster formats; no externally referencing SVG or custom media.
        let mime = match art.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
            Some("png") if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
            Some("jpg" | "jpeg") if bytes.starts_with(b"\xff\xd8\xff") => "image/jpeg",
            Some("gif") if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => "image/gif",
            _ => return Err(ExportError::Layout(format!("插图格式不匹配或不受支持：{art}"))),
        };
        let asset = format!("text/{art}");
        if let Some(previous) = casefold_paths.insert(asset.to_ascii_lowercase(), asset.clone()) {
            if previous != asset {
                return Err(ExportError::Layout(format!("插图路径大小写冲突：{art}")));
            }
        }
        assets.insert(asset, (mime, bytes.as_slice()));
        docs.push(RenderedDoc {
            path: format!("text/page-{:04}.xhtml", i + 1),
            title: page.title.clone(),
            content,
            in_toc: true,
        });
    }
    for path in casefold_paths.keys() {
        if path
            .match_indices('/')
            .any(|(at, _)| casefold_paths.contains_key(&path[..at]))
        {
            return Err(ExportError::Layout("插图文件与目录路径冲突".into()));
        }
        if docs.iter().any(|d| path.starts_with(&format!("{}/", d.path))) {
            return Err(ExportError::Layout("插图不能占用绘本页面路径".into()));
        }
    }
    let language = &pages[0].language;
    let mut zw = ZipWriter::new(File::create_new(out_path)?);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zw.start_file("mimetype", stored)?;
    zw.write_all(b"application/epub+zip")?;
    zw.start_file("META-INF/container.xml", deflate)?;
    zw.write_all(CONTAINER_XML.as_bytes())?;
    zw.start_file("OEBPS/content.opf", deflate)?;
    zw.write_all(build_opf(book, &docs, false, language, None, Some(&assets), None, None, None, false, false, None, false, &[], &crate::a11y_meta::AccessibilityMetadata::default()).as_bytes())?;
    zw.start_file("OEBPS/nav.xhtml", deflate)?;
    zw.write_all(build_nav(book, &docs, language, "", None, None, None).as_bytes())?;
    for d in &docs {
        zw.start_file(format!("OEBPS/{}", d.path), deflate)?;
        zw.write_all(d.content.as_bytes())?;
    }
    for (path, (_, data)) in assets {
        zw.start_file(format!("OEBPS/{path}"), deflate)?;
        zw.write_all(data)?;
    }
    zw.finish()?;
    Ok(EpubReport {
        path: out_path.to_path_buf(),
        chapters: docs.len(),
        bytes: std::fs::metadata(out_path)?.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};
    use std::io::Read;

    fn sample_book() -> Book {
        let mut b = Book::new(BookMeta {
            title: "测试书".into(),
            author: Some("作者甲".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![Block::heading(2, "第一章"), Block::paragraph("正文一。")];
        b.push(ch);
        let mut ch2 = Chapter::new("ch1", "第二章");
        ch2.blocks = vec![Block::heading(2, "第二章"), Block::paragraph("正文二。")];
        b.push(ch2);
        b
    }

    #[test]
    fn compact_scene_credit_requires_exact_named_scene_profile() {
        let opts = crate::WholeBookOptions::default();
        let settings = LayoutSettings::default();
        let fans = crate::MetFigureEdition { bytes: include_bytes!("../../../assets/premium-open-art/met-54400-original.jpg"), placements: &[] };
        let waves = crate::MetFigureEdition { bytes: include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg"), placements: &[] };
        let edition = crate::WholeBookEdition { profile_id: "illustration-lead", options: &opts, figures: Some(&fans) };
        assert!(EpubExporter::validate_compact_scene_caption_credit(&settings, &edition, None).is_ok());
        let script = crate::WholeBookEdition { profile_id: "manuscript-frame", ..edition };
        assert!(EpubExporter::validate_compact_scene_caption_credit(&settings, &script, None).is_ok());
        for invalid in [
            crate::WholeBookEdition { profile_id: "folio-quiet", ..edition },
            crate::WholeBookEdition { figures: Some(&waves), ..edition },
            crate::WholeBookEdition { figures: None, ..edition },
        ] {
            assert!(EpubExporter::validate_compact_scene_caption_credit(&settings, &invalid, None).is_err());
        }
        let other = crate::ApprovedChapterOpener { asset: crate::ChapterOpenerAsset::Met70033, bytes: waves.bytes, placements: &[] };
        assert!(EpubExporter::validate_compact_scene_caption_credit(&settings, &edition, Some(&other)).is_err());
        let vertical = LayoutSettings { vertical: true, ..settings };
        assert!(EpubExporter::validate_compact_scene_caption_credit(&vertical, &edition, None).is_err());
    }

    #[test]
    fn compact_waves_credit_requires_the_exact_named_body_asset_and_profile() {
        let options = crate::WholeBookOptions::default();
        let settings = LayoutSettings::default();
        let waves = crate::MetFigureEdition {
            bytes: include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg"),
            placements: &[],
        };
        let fans = crate::MetFigureEdition {
            bytes: include_bytes!("../../../assets/premium-open-art/met-54400-original.jpg"),
            placements: &[],
        };
        let edition = crate::WholeBookEdition { profile_id: "double-caption", options: &options, figures: Some(&waves) };
        assert!(EpubExporter::validate_compact_waves_caption_credit(&settings, &edition).is_ok());
        let wrong_profile = crate::WholeBookEdition { profile_id: "specimen-catalog", options: &options, figures: Some(&waves) };
        let wrong_art = crate::WholeBookEdition { profile_id: "double-caption", options: &options, figures: Some(&fans) };
        let absent_art = crate::WholeBookEdition { profile_id: "double-caption", options: &options, figures: None };
        for rejected in [wrong_profile, wrong_art, absent_art] {
            assert!(EpubExporter::validate_compact_waves_caption_credit(&settings, &rejected).is_err());
        }
        let vertical = LayoutSettings { vertical: true, ..settings };
        assert!(EpubExporter::validate_compact_waves_caption_credit(&vertical, &edition).is_err());
    }

    #[test]
    fn compact_linear_specimen_is_explicit_and_horizontal_only() {
        let book = sample_book();
        let options = crate::WholeBookOptions::default();
        let no_plate = crate::WholeBookEdition { profile_id: "specimen-catalog", options: &options, figures: None };
        let selection = crate::MetFigureEdition { bytes: &[], placements: &[] };
        let plate = crate::WholeBookEdition { figures: Some(&selection), ..no_plate };
        let other = crate::WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: Some(&selection) };
        let horizontal = LayoutSettings::default();
        let vertical = LayoutSettings { vertical: true, ..horizontal.clone() };
        assert!(EpubExporter::validate_compact_linear_specimen(&horizontal, &plate).is_ok());
        assert!(EpubExporter::validate_compact_linear_specimen(&vertical, &plate).is_err());
        assert!(EpubExporter::validate_compact_linear_specimen(&horizontal, &other).is_err());
        let exporter = EpubExporter::new("", "abf", horizontal, "zh-CN");
        let path = std::env::temp_dir().join(format!("abf_compact_invalid_{}.epub", std::process::id()));
        assert!(exporter.export_with_compact_linear_specimen(&book, None, &no_plate, &path).is_err());
        assert!(!path.exists());
        assert!(exporter.export_with_compact_linear_specimen(&book, None, &plate, &path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn moon_plum_rejects_missing_and_oversized_assets_before_writing() {
        let book = sample_book();
        let export = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let options = crate::WholeBookOptions { half_title: true, ..Default::default() };
        let edition = crate::WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        let temp = std::env::temp_dir().join(format!("abf_moon_plum_reject_{}", std::process::id()));
        let path = temp.join("untouched.epub");
        for bytes in [vec![], vec![0; 169_894], vec![0; 169_895]] {
            assert!(export.export_with_moon_plum_half_title(&book, None, &edition, &bytes, &path).is_err());
            assert!(!path.exists());
        }
    }

    #[test]
    #[ignore = "requires exact optional P56 local proof asset"]
    fn moon_plum_actual_zip_preserves_original_leaves_and_adds_local_rights() {
        let source = std::env::var_os("ABF_MOON_PLUM_PROOF_JPEG").expect("exact verified proof asset");
        let bytes = std::fs::read(source).unwrap();
        let book = sample_book();
        let export = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let options = crate::WholeBookOptions { half_title: true, cover_page: true, ..Default::default() };
        let edition = crate::WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        let cover = Some("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"150\"><rect width=\"100\" height=\"150\" fill=\"white\"/></svg>");
        let temp = std::env::temp_dir().join(format!("abf_moon_plum_zip_{}", std::process::id()));
        let control = temp.join("control.epub");
        let proof = std::env::var_os("ABF_MOON_PLUM_PROOF_OUTPUT").map(std::path::PathBuf::from)
            .unwrap_or_else(|| temp.join("proof.epub"));
        assert!(!proof.exists());
        export.export_with_whole_book_edition(&book, cover, &[], &[], &edition, &control).unwrap();
        export.export_with_moon_plum_half_title(&book, cover, &edition, &bytes, &proof).unwrap();
        let entries = |path: &Path| {
            let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
            (0..z.len()).map(|i| {
                let mut file = z.by_index(i).unwrap();
                let mut contents = Vec::new();
                file.read_to_end(&mut contents).unwrap();
                (file.name().to_owned(), contents)
            }).collect::<BTreeMap<_, _>>()
        };
        let control = entries(&control);
        let proof_entries = entries(&proof);
        let html = |p: &str| String::from_utf8(proof_entries[p].clone()).unwrap();
        for (name, data) in &control {
            if !matches!(name.as_str(), "OEBPS/content.opf" | "OEBPS/style.css" | "OEBPS/text/half-title.xhtml" | "OEBPS/nav.xhtml") {
                assert_eq!(proof_entries[name], *data, "{name}");
            }
        }
        let half = html("OEBPS/text/half-title.xhtml");
        assert!(half.contains("width=\"240\"") && half.contains("alt=\""));
        assert!(half.find("</h1>").unwrap() < half.find("<figure").unwrap());
        assert!(half.contains("src=\"../images/half-title-moon-plum.jpg\""));
        assert_eq!(proof_entries["OEBPS/images/half-title-moon-plum.jpg"], bytes);
        assert!(html("OEBPS/content.opf").contains("id=\"half-title-art\" href=\"images/half-title-moon-plum.jpg\" media-type=\"image/jpeg\""));
        let credits = html("OEBPS/text/figure-credits.xhtml");
        assert!(credits.contains("https://www.clevelandart.org/art/1978.49"));
        assert!(credits.contains("Andrew R. and Martha Holden Jennings Fund"));
        assert!(credits.contains("CC0 1.0"));
        let no_half = crate::WholeBookOptions { half_title: false, ..options.clone() };
        let wrong = crate::WholeBookEdition { options: &no_half, ..edition };
        assert!(export.export_with_moon_plum_half_title(&book, cover, &wrong, &bytes, &temp.join("invalid.epub")).is_err());
        assert!(!temp.join("invalid.epub").exists());
    }

    #[test]
    fn exports_valid_epub_structure() {
        let exp = EpubExporter::new("p{orphans:2;}", "abf-cjk", LayoutSettings::default(), "zh-CN");
        let mut p = std::env::temp_dir();
        p.push(format!("abf_export_{}.epub", std::process::id()));
        let report = exp.export(&sample_book(), Some("<svg/>"), &p).expect("导出应成功");
        assert_eq!(report.chapters, 2);
        assert!(report.bytes > 0);

        // 校验 zip 结构与 mimetype 首条且为 stored。
        let f = File::open(&p).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let names: Vec<String> = archive
            .file_names()
            .map(|c| c.to_string())
            .collect();
        assert_eq!(names.first().map(String::as_str), Some("mimetype"));
        for need in [
            "META-INF/container.xml",
            "OEBPS/content.opf",
            "OEBPS/nav.xhtml",
            "OEBPS/style.css",
            "OEBPS/images/cover.svg",
            "OEBPS/text/chapter-000.xhtml",
            "OEBPS/text/chapter-001.xhtml",
        ] {
            assert!(names.iter().any(|n| n == need), "缺少 {need}");
        }

        let mut mt = String::new();
        archive.by_name("mimetype").unwrap().read_to_string(&mut mt).unwrap();
        assert_eq!(mt, "application/epub+zip");

        let mut opf = String::new();
        archive.by_name("OEBPS/content.opf").unwrap().read_to_string(&mut opf).unwrap();
        assert!(opf.contains("version=\"3.0\""));
        assert!(opf.contains("<dc:title>测试书</dc:title>"));
        assert!(opf.contains("properties=\"nav\""));
        assert!(opf.contains("properties=\"cover-image\""));

        let mut nav = String::new();
        archive.by_name("OEBPS/nav.xhtml").unwrap().read_to_string(&mut nav).unwrap();
        assert!(nav.contains("epub:type=\"landmarks\""));
        assert!(nav.contains("epub:type=\"bodymatter\" href=\"text/chapter-000.xhtml#bodymatter\""));
        assert!(nav.find("text/chapter-000.xhtml").unwrap() < nav.find("text/chapter-001.xhtml").unwrap());
        let mut chapter = String::new();
        archive.by_name("OEBPS/text/chapter-000.xhtml").unwrap().read_to_string(&mut chapter).unwrap();
        assert!(chapter.contains("<main id=\"bodymatter\" epub:type=\"bodymatter\">"));

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn fixed_layout_packages_declared_local_raster_and_preserves_spine_order() {
        use abf_layout::picture_book::{IllustrationPanel, PictureBookPage, PixelRect, ReadingPanel};
        let page = |title: &str| PictureBookPage {
            width_px: 300,
            height_px: 500,
            language: "zh-CN".into(),
            title: title.into(),
            illustration: IllustrationPanel {
                rect: PixelRect { x: 0, y: 0, width: 300, height: 200 },
                asset_path: "art/dot.gif".into(),
                alt: "一颗圆点".into(),
                decorative: false,
            },
            child: ReadingPanel {
                rect: PixelRect { x: 0, y: 200, width: 300, height: 200 },
                text: "孩子阅读".into(),
                font_px: 20,
            },
            parent: Some(ReadingPanel {
                rect: PixelRect { x: 0, y: 400, width: 300, height: 100 },
                text: "家长陪读".into(),
                font_px: 14,
            }),
        };
        let p = std::env::temp_dir().join(format!("abf_fxl_{}.epub", std::process::id()));
        let pages = [page("第一页"), page("第二页")];
        assert!(export_picture_book(&sample_book(), &pages, &BTreeMap::new(), &p).is_err());
        assert!(!p.exists());
        // Minimal valid 1×1 GIF.
        let image = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let assets = BTreeMap::from([("art/dot.gif".into(), image.to_vec())]);
        let report = export_picture_book(&sample_book(), &pages, &assets, &p).unwrap();
        assert_eq!(report.chapters, 2);
        assert!(export_picture_book(&sample_book(), &pages, &assets, &p).is_err());
        let mut epub = zip::ZipArchive::new(File::open(&p).unwrap()).unwrap();
        assert_eq!(epub.by_index(0).unwrap().compression(), CompressionMethod::Stored);
        assert_eq!(epub.by_index(0).unwrap().name(), "mimetype");
        let mut entry = |path: &str| {
            let mut out = String::new();
            epub.by_name(path).unwrap().read_to_string(&mut out).unwrap();
            out
        };
        let opf = entry("OEBPS/content.opf");
        assert!(opf.contains("property=\"rendition:layout\">pre-paginated</meta>"));
        assert!(opf.contains("href=\"text/art/dot.gif\" media-type=\"image/gif\""));
        assert_eq!(opf.matches("href=\"text/art/dot.gif\"").count(), 1);
        assert!(opf.find("idref=\"ch0\"").unwrap() < opf.find("idref=\"ch1\"").unwrap());
        let nav = entry("OEBPS/nav.xhtml");
        assert!(nav.contains("epub:type=\"bodymatter\" href=\"text/page-0001.xhtml\""));
        let doc = entry("OEBPS/text/page-0001.xhtml");
        assert!(doc.contains("width=300, height=500"));
        assert!(doc.contains("src=\"art/dot.gif\" alt=\"一颗圆点\""));
        assert!(doc.contains("家长陪读"));
        let mut embedded = Vec::new();
        epub.by_name("OEBPS/text/art/dot.gif").unwrap().read_to_end(&mut embedded).unwrap();
        assert_eq!(embedded, image);
        drop(epub);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn typed_publisher_links_appear_only_in_the_explicit_epub_edition() {
        use crate::{PublisherLink, PublisherLinkKind};
        let export = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let path = std::env::temp_dir().join(format!("abf_publisher_{}.epub", std::process::id()));
        let link = PublisherLink::new(PublisherLinkKind::Purchase, "购买正版", "https://book.example/?a=1&b=2").unwrap();
        export.export_with_links(&sample_book(), None, &[link], &path).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut xhtml = String::new();
        archive.by_name("OEBPS/text/publisher-links.xhtml").unwrap().read_to_string(&mut xhtml).unwrap();
        assert!(xhtml.contains("href=\"https://book.example/?a=1&amp;b=2\""));
        drop(archive);
        export.export(&sample_book(), None, &path).unwrap();
        let mut default = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        assert!(default.by_name("OEBPS/text/publisher-links.xhtml").is_err());
        drop(default);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn epub_endnotes_are_listed_in_navigation_and_link_back_to_real_targets() {
        let mut book = sample_book();
        book.chapters[0].push(Block::paragraph("正文[^1]。"));
        book.chapters[0].push(Block::paragraph("[^1]: 示例尾注。"));
        let exp = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let p = std::env::temp_dir().join(format!("abf_endnotes_{}.epub", std::process::id()));
        exp.export_with_annotations(&book, None, AnnotationPlacement::BookEndnotes, &p).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&p).unwrap()).unwrap();
        let mut entry = |path: &str| {
            let mut out = String::new();
            archive.by_name(path).unwrap().read_to_string(&mut out).unwrap();
            out
        };
        assert!(entry("OEBPS/content.opf").contains("href=\"text/endnotes.xhtml\""));
        assert!(entry("OEBPS/nav.xhtml").contains("href=\"text/endnotes.xhtml\""));
        assert!(entry("OEBPS/text/chapter-000.xhtml").contains("href=\"endnotes.xhtml#fn-ch0-1\""));
        let notes = entry("OEBPS/text/endnotes.xhtml");
        assert!(notes.contains("id=\"fn-ch0-1\"") && notes.contains("href=\"chapter-000.xhtml#ref-ch0-1\""));
        drop(archive);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn english_epub_endnotes_name_each_reciprocal_link_in_the_publication_language() {
        let mut book = sample_book();
        book.meta.language = Some("en-US".into());
        book.chapters[0].push(Block::paragraph("The first reference[^1], and the second[^1]."));
        book.chapters[0].push(Block::paragraph("[^1]: Author's exact endnote."));
        let exp = EpubExporter::new("", "abf", LayoutSettings::default(), "en-US");
        let path = std::env::temp_dir().join(format!("abf_endnotes_en_{}.epub", std::process::id()));
        exp.export_with_annotations(&book, None, AnnotationPlacement::BookEndnotes, &path)
            .unwrap();
        let (nav, chapter, notes) = {
            let mut zip = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
            let mut entry = |name: &str| {
                let mut text = String::new();
                zip.by_name(name).unwrap().read_to_string(&mut text).unwrap();
                text
            };
            (
                entry("OEBPS/nav.xhtml"),
                entry("OEBPS/text/chapter-000.xhtml"),
                entry("OEBPS/text/endnotes.xhtml"),
            )
        };
        std::fs::remove_file(&path).unwrap();

        assert!(nav.contains("href=\"text/endnotes.xhtml\">Endnotes</a>"));
        assert!(notes.contains("lang=\"en-US\"") && notes.contains("<title>Endnotes</title>"));
        assert!(notes.contains("role=\"doc-endnotes\""));
        assert!(notes.contains("aria-labelledby=\"abf-endnotes-title\""));
        assert!(notes.contains("id=\"abf-endnotes-title\">Endnotes</h2>"));
        assert_eq!(chapter.matches("href=\"endnotes.xhtml#fn-ch0-1\"").count(), 2);
        for (n, target) in [(1, "ref-ch0-1"), (2, "ref-ch0-1-2")] {
            assert!(chapter.contains(&format!("id=\"{target}\"")));
            assert!(notes.contains(&format!(
                "aria-label=\"Return to note reference {n}\" href=\"chapter-000.xhtml#{target}\""
            )));
        }
        assert!(notes.contains("Author&#39;s exact endnote."));
        assert!(!notes.contains("返回正文") && !notes.contains("全书尾注"));
    }

    #[test]
    fn scholarly_epub_packages_index_and_resolves_every_generated_anchor() {
        let mut book = sample_book();
        book.chapters[0].push(Block::heading(2, "{#sec:start} 一节[[idx:泛称]]。见 [[ref:fig:plate]]。"));
        book.chapters[0].push(Block::paragraph("重见[[idx:泛称]]。"));
        book.chapters[1].push(Block::paragraph("{#fig:plate} 插图[[idx:泛称]]。跟随 [[ref:sec:start]]。")
            .with_translation("See [[ref:fig:plate]]"));
        let p = std::env::temp_dir().join(format!("abf_scholarly_epub_{}.epub", std::process::id()));
        let exporter = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let original = book.clone();
        let report = exporter.export_scholarly(&book, None, &p).unwrap();
        assert_eq!(report.chapters, 3);
        assert_eq!(book, original);
        let mut zip = zip::ZipArchive::new(File::open(&p).unwrap()).unwrap();
        let mut entry = |path: &str| {
            let mut data = String::new();
            zip.by_name(path).unwrap().read_to_string(&mut data).unwrap();
            data
        };
        let opf = entry("OEBPS/content.opf");
        assert!(opf.contains("id=\"ch2\" href=\"text/scholarly-index.xhtml\"") && opf.contains("idref=\"ch2\""));
        assert!(entry("OEBPS/nav.xhtml").contains("href=\"text/scholarly-index.xhtml\""));
        let documents: BTreeMap<_, _> = ["chapter-000.xhtml", "chapter-001.xhtml", "scholarly-index.xhtml"]
            .into_iter().map(|path| (path, entry(&format!("OEBPS/text/{path}")))).collect();
        let chapter0 = &documents["chapter-000.xhtml"];
        let chapter1 = &documents["chapter-001.xhtml"];
        let index = &documents["scholarly-index.xhtml"];
        assert!(chapter0.contains("href=\"chapter-001.xhtml#abf-xref-fig-plate\">图 2.1"));
        assert!(chapter1.contains("href=\"chapter-000.xhtml#abf-xref-sec-start\">节 1.1"));
        assert!(chapter1.contains("href=\"#abf-xref-fig-plate\">图 2.1"));
        assert_eq!(index.matches("href=\"chapter-000.xhtml#abf-index-").count(), 2);
        assert_eq!(index.matches("href=\"chapter-001.xhtml#abf-index-").count(), 1);
        let links = regex::Regex::new(r##"href="([^"#]*)#(abf-(?:xref|index)-[^"]+)""##).unwrap();
        let mut link_count = 0;
        for (file, data) in &documents {
            for link in links.captures_iter(data) {
                let file = if link[1].is_empty() { *file } else { &link[1] };
                let target = &documents[file];
                assert_eq!(target.matches(&format!(r#"id="{}""#, &link[2])).count(), 1, "broken {link:?}");
                link_count += 1;
            }
        }
        assert_eq!(link_count, 6);
        drop(zip);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn invalid_scholarly_targets_are_rejected_before_output_is_created() {
        let exporter = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let mut invalid = sample_book();
        let p = std::env::temp_dir().join(format!("abf_scholarly_invalid_{}.epub", std::process::id()));
        invalid.chapters[0].push(Block::paragraph("[[ref:fig:missing]]"));
        assert!(exporter.export_scholarly(&invalid, None, &p).is_err());
        assert!(!p.exists());
        invalid.chapters[1].push(Block::paragraph("{#fig:missing} 第一目标"));
        invalid.chapters[1].push(Block::paragraph("{#fig:missing} 第二目标"));
        assert!(exporter.export_scholarly(&invalid, None, &p).is_err());
        assert!(!p.exists());
    }

    #[test]
    fn packages_real_local_audio_and_resolved_media_overlay_links() {
        let mut book = sample_book();
        book.chapters[1].push(Block::paragraph("第三个同步目标"));
        let audio = include_bytes!("../tests/fixtures/media-overlay-synthetic-silence.mp3");
        let tracks = [NarrationTrack { mp3: audio, duration_ms: 200 }];
        let clips = [
            NarrationClip { chapter: 0, block: 1, track: 0, begin_ms: 10, end_ms: 60 },
            NarrationClip { chapter: 1, block: 1, track: 0, begin_ms: 70, end_ms: 100 },
            NarrationClip { chapter: 1, block: 2, track: 0, begin_ms: 110, end_ms: 160 },
        ];
        let exporter = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let dir = std::env::temp_dir();
        let p = dir.join(format!("abf_media_overlay_{}.epub", std::process::id()));
        exporter.export_with_media_overlays(&book, None, &tracks, &clips, &p).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&p).unwrap()).unwrap();
        let mut read = |path: &str| {
            let mut data = String::new();
            archive.by_name(path).unwrap().read_to_string(&mut data).unwrap();
            data
        };
        let opf = read("OEBPS/content.opf");
        assert!(opf.contains(r#"href="text/chapter-001.xhtml" media-type="application/xhtml+xml" media-overlay="mo-1""#));
        assert!(opf.contains(r#"id="mo-1" href="overlay/chapter-001.smil" media-type="application/smil+xml""#));
        assert!(opf.contains(r#"href="audio/track-000.mp3" media-type="audio/mpeg""#));
        assert!(opf.contains(r#"property="media:duration">00:00:00.130</meta>"#));
        assert!(opf.contains(r##"refines="#mo-1">00:00:00.080</meta>"##));
        for c in 0..=1 {
            let smil = read(&format!("OEBPS/overlay/chapter-{c:03}.smil"));
            let xhtml = read(&format!("OEBPS/text/chapter-{c:03}.xhtml"));
            for clip in clips.iter().filter(|clip| clip.chapter == c) {
                let id = crate::media_overlay::block_anchor(c, clip.block);
                assert!(smil.contains(&format!("src=\"../text/chapter-{c:03}.xhtml#{id}\"")));
                assert_eq!(xhtml.matches(&format!("id=\"{id}\"")).count(), 1);
            }
            assert!(smil.contains("src=\"../audio/track-000.mp3\""));
        }
        let mut embedded = Vec::new();
        archive.by_name("OEBPS/audio/track-000.mp3").unwrap().read_to_end(&mut embedded).unwrap();
        assert_eq!(&embedded, audio);
        drop(archive);
        exporter.export(&book, None, &p).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&p).unwrap()).unwrap();
        assert!(archive.by_name("OEBPS/overlay/chapter-001.smil").is_err());
        drop(archive);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn rejects_invalid_media_overlays_before_output() {
        let mut book = sample_book();
        book.chapters[0].push(Block::paragraph("[^1] 这是定义，不是可同步正文。"));
        let audio = include_bytes!("../tests/fixtures/media-overlay-synthetic-silence.mp3");
        let tracks = [NarrationTrack { mp3: audio, duration_ms: 200 }];
        let a = NarrationClip { chapter: 0, block: 0, track: 0, begin_ms: 0, end_ms: 100 };
        let b = NarrationClip { chapter: 0, block: 1, track: 0, begin_ms: 90, end_ms: 110 };
        let exporter = EpubExporter::new("", "abf", LayoutSettings::default(), "zh-CN");
        let p = std::env::temp_dir().join(format!("abf_invalid_media_{}.epub", std::process::id()));
        for invalid in [
            vec![a, b],
            vec![b, a],
            vec![NarrationClip { end_ms: 210, ..a }],
            vec![NarrationClip { block: 2, ..a }],
            vec![NarrationClip { track: 42, ..a }],
        ] {
            assert!(exporter.export_with_media_overlays(&book, None, &tracks, &invalid, &p).is_err());
            assert!(!p.exists());
        }
        for invalid in [
            NarrationTrack { mp3: b"https://book.example/narration.mp3", duration_ms: 200 },
            NarrationTrack { mp3: audio, duration_ms: 1000 },
        ] {
            assert!(exporter.export_with_media_overlays(&book, None, &[invalid], &[a], &p).is_err());
            assert!(!p.exists());
        }
    }

    #[test]
    fn deterministic_identifier() {
        let b = sample_book();
        assert_eq!(uuid_from(&b), uuid_from(&b));
        assert_eq!(uuid_from(&b).len(), 36);
    }

    #[test]
    fn title_page_leads_spine_and_stays_out_of_toc() {
        let exp = EpubExporter::new("p{orphans:2;}", "abf-cjk", LayoutSettings::default(), "zh-CN")
            .with_title_page(true);
        let mut p = std::env::temp_dir();
        p.push(format!("abf_export_title_{}.epub", std::process::id()));
        exp.export(&sample_book(), None, &p).expect("导出应成功");

        let f = File::open(&p).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        assert!(archive.by_name("OEBPS/text/titlepage.xhtml").is_ok());
        let mut opf = String::new();
        archive.by_name("OEBPS/content.opf").unwrap().read_to_string(&mut opf).unwrap();
        let spine = opf.split("<spine>").nth(1).unwrap();
        assert!(spine.contains("idref=\"ch0\""), "扉页应为 spine 首项");
        let mut nav = String::new();
        archive.by_name("OEBPS/nav.xhtml").unwrap().read_to_string(&mut nav).unwrap();
        assert!(!nav.contains("扉页"), "扉页不列入目录");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn editorial_publisher_links_and_volume_toc_compose_without_reordering_spine() {
        let mut book = sample_book();
        book.chapters[0].blocks.push(Block::paragraph("Read note [^2]."));
        book.chapters[0].blocks.push(Block::paragraph("[^2]: Keep my footnote."));
        let edition = crate::EditorialEdition {
            chapters: vec![crate::ChapterEditorialOverride {
                chapter_id: "ch1".into(), motif: crate::OpenerMotif::Orbit,
            }],
            ..Default::default()
        };
        let links = [crate::PublisherLink::new(
            crate::PublisherLinkKind::Purchase, "Buy <edition>", "https://books.example/?x=1&y=2",
        ).unwrap()];
        let volumes = [EpubVolume {
            id: "v1".into(), name: "Collection & <volume>".into(),
            chapter_ids: vec!["ch1".into(), "ch0".into()],
        }];
        let exp = EpubExporter::new("p{orphans:2;}", "abf-cjk", LayoutSettings::default(), "en")
            .with_title_page(true);
        let base = std::env::temp_dir().join(format!("abf-composed-{}", std::process::id()));
        let composed = base.with_extension("premium.epub");
        let grouped = base.with_extension("grouped.epub");
        let flat = base.with_extension("flat.epub");
        let bad = base.with_extension("bad.epub");
        let cover = r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#;
        exp.export_with_editorial_presentation(&book, Some(cover), &links, &edition, &volumes, &composed).unwrap();
        exp.export_with_volumes(&book, Some(cover), &links, &volumes, &grouped).unwrap();
        exp.export_with_editorial_presentation(&book, Some(cover), &links, &edition, &[], &flat).unwrap();
        let invalid = [EpubVolume { id: "v2".into(), name: "Invalid".into(), chapter_ids: vec!["missing".into()] }];
        assert!(exp.export_with_editorial_presentation(&book, Some(cover), &links, &edition, &invalid, &bad).is_err());
        assert!(!bad.exists());
        let get = |file: &Path, entry: &str| {
            let mut archive = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
            let mut text = String::new();
            archive.by_name(entry).unwrap().read_to_string(&mut text).unwrap();
            text
        };
        let nav = get(&composed, "OEBPS/nav.xhtml");
        assert!(nav.contains("<span>Collection &amp; &lt;volume&gt;</span><ol>"));
        assert!(nav.find("text/chapter-000.xhtml").unwrap() < nav.find("text/chapter-001.xhtml").unwrap());
        assert_eq!(nav, get(&grouped, "OEBPS/nav.xhtml"));
        assert!(!get(&flat, "OEBPS/nav.xhtml").contains("<span>Collection"));
        let opf = get(&composed, "OEBPS/content.opf");
        assert_eq!(opf, get(&grouped, "OEBPS/content.opf"));
        assert_eq!(opf, get(&flat, "OEBPS/content.opf"));
        assert!(opf.contains("properties=\"cover-image\""));
        assert_eq!(get(&composed, "OEBPS/images/cover.svg"), cover);
        let chapter = get(&composed, "OEBPS/text/chapter-000.xhtml");
        let next = get(&composed, "OEBPS/text/chapter-001.xhtml");
        assert!(chapter.contains("abf-editorial-linen") && next.contains("abf-editorial-orbit"));
        assert!(chapter.contains("href=\"#fn-ch0-2\"") && chapter.contains("href=\"#ref-ch0-2\""));
        assert!(!get(&grouped, "OEBPS/text/chapter-000.xhtml").contains("abf-editorial"));
        let links = get(&composed, "OEBPS/text/publisher-links.xhtml");
        assert!(links.contains(r#"href="https://books.example/?x=1&amp;y=2" rel="external noreferrer">Buy &lt;edition&gt;</a>"#));
        assert_eq!(links, get(&grouped, "OEBPS/text/publisher-links.xhtml"));
        for path in [composed, grouped, flat] { std::fs::remove_file(path).unwrap(); }
    }


    #[test]
    #[ignore = "uses the exact offline approved Met original without downloading"]
    fn whole_book_actual_spine_single_nav_and_real_endnotes() {
        use crate::{figure_block_fingerprint, FigureCaption, FigurePlacement, MetFigureEdition,
            WholeBookEdition, WholeBookNotes, WholeBookOptions};
        let mut book=sample_book();
        book.meta.title="霜序 & <试读>".into();
        book.meta.author=None;
        book.meta.publisher=None;
        book.meta.isbn=None;
        book.meta.subtitle=Some("原文选章".into());
        book.meta.rights=Some("原著权利由作者保留 & 说明".into());
        book.chapters[0].push(Block::paragraph("第一处引注 [^9]。"));
        book.chapters[0].push(Block::paragraph("[^9]: 尾注解释。"));
        book.chapters[1].push(Block::paragraph("后续正文。"));
        let cover=abf_visual::render_cover(&book.meta,&abf_visual::CoverOptions::default());
        let workspace=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let jpg=std::fs::read(workspace.join("assets/premium-open-art/met-70033-original.jpg")).unwrap();
        let placement=[FigurePlacement{
            chapter_id:"ch0".into(),block_index:1,block_fingerprint:figure_block_fingerprint(&book.chapters[0].blocks[1]),
            alt:"波纹刻纸".into(),caption:FigureCaption::Text("波纹插图 & 细节".into()),
        }];
        let selection=MetFigureEdition{bytes:&jpg,placements:&placement};
        let opts=WholeBookOptions{cover_page:true,half_title:true,notes:WholeBookNotes::BookEndnotes,rear_rights:true,edition_note:Some("版次说明 & <作者原话>".into())};
        let edition=WholeBookEdition{profile_id:"folio-quiet",options:&opts,figures:Some(&selection)};
        let settings=LayoutSettings::default();
        assert!(validate_whole_book_edition(&book,&settings,&edition,false).is_err());
        validate_whole_book_edition(&book,&settings,&edition,true).unwrap();
        let exp=EpubExporter::new("body{font:16px serif;}","abf",settings,"zh-CN").with_title_page(true).with_colophon(true);
        let out=std::env::temp_dir().join(format!("abf-whole-roles-{}.epub",std::process::id()));
        let normal=out.with_extension("normal.epub");
        let bad=out.with_extension("bad.epub");
        assert!(exp.export_with_whole_book_edition(&book,None,&[],&[],&edition,&bad).is_err());
        assert!(!bad.exists());
        exp.export_with_whole_book_edition(&book,Some(&cover),&[],&[],&edition,&out).unwrap();
        exp.export(&book,Some(&cover),&normal).unwrap();
        let get=|path:&Path,file:&str|->String{
            let mut z=zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
            let mut text=String::new(); z.by_name(file).unwrap().read_to_string(&mut text).unwrap();text
        };
        let opf=get(&out,"OEBPS/content.opf");
        assert_eq!(opf.matches("href=\"nav.xhtml\" media-type=").count(),1);
        assert_eq!(opf.matches("<itemref idref=\"nav\"/>").count(),1);
        assert!(opf.contains("<itemref idref=\"ch2\"/>\n    <itemref idref=\"nav\"/>\n    <itemref idref=\"ch3\"/>"));
        for order in [
            "text/cover.xhtml","text/half-title.xhtml","text/titlepage.xhtml","text/chapter-000.xhtml",
            "text/chapter-001.xhtml","text/endnotes.xhtml","text/rights.xhtml","text/figure-credits.xhtml","text/edition.xhtml",
        ].windows(2){assert!(opf.find(order[0]).unwrap()<opf.find(order[1]).unwrap(),"{order:?}");}
        assert!(!opf.contains("<dc:publisher>")&&!opf.contains("urn:isbn:"));
        let nav=get(&out,"OEBPS/nav.xhtml");
        assert!(!nav.contains("href=\"text/titlepage.xhtml\""));
        assert!(nav.contains("<nav epub:type=\"landmarks\" hidden=\"hidden\">")&&nav.contains("text/chapter-000.xhtml#bodymatter")&&nav.contains("text/endnotes.xhtml"));
        assert!(!nav.contains("aria-label="));
        let title=get(&out,"OEBPS/text/titlepage.xhtml");
        assert!(title.contains("霜序 &amp; &lt;试读&gt;")&&title.contains("原文选章"));
        let half=get(&out,"OEBPS/text/half-title.xhtml");
        assert!(!half.contains("原文选章"));
        let coverproof=get(&out,"OEBPS/text/cover.xhtml");
        assert!(coverproof.contains("alt=\"霜序 &amp; &lt;试读&gt;\""));
        let chapter=get(&out,"OEBPS/text/chapter-000.xhtml");
        assert!(chapter.contains("epub:type=\"chapter\""));
        assert!(chapter.contains(r#"href="endnotes.xhtml#fn-ch0-9""#));
        assert!(chapter.contains(r#"alt="波纹刻纸" width="240"/>"#));
        let notes=get(&out,"OEBPS/text/endnotes.xhtml");
        assert!(notes.contains("href=\"chapter-000.xhtml#ref-ch0-9\"")&&notes.contains("尾注解释。"));
        assert!(get(&out,"OEBPS/text/edition.xhtml").contains("版次说明 &amp; &lt;作者原话&gt;"));
        assert!(get(&out,"OEBPS/text/figure-credits.xhtml").contains("53.101.50"));
        assert!(!get(&normal,"OEBPS/content.opf").contains("<itemref idref=\"nav\""));
        assert!(!get(&normal,"OEBPS/nav.xhtml").contains("aria-label="));
        for p in [out,normal] { std::fs::remove_file(p).unwrap(); }
    }


    #[test]
    #[ignore = "requires the exact verified staged Paper001 tile; never downloads"]
    fn whole_texture_is_opt_in_offline_and_independent_of_body_figures() {
        let book = sample_book();
        let settings = LayoutSettings::default();
        let options = crate::WholeBookOptions { half_title: true, ..Default::default() };
        let edition = crate::WholeBookEdition { profile_id: "folio-quiet", options: &options, figures: None };
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let paper = std::fs::read(workspace.join("assets/premium-textures/paper-fiber-neutral.png")).unwrap();
        let exp = EpubExporter::new("body{font:16px serif;}", "abf", settings, "zh-CN");
        let out = std::env::temp_dir().join(format!("abf-p23-textured-{}.epub", std::process::id()));
        let plain = out.with_extension("plain.epub");
        let bad = out.with_extension("bad.epub");
        exp.export_with_whole_book_edition(&book,None,&[],&[],&edition,&plain).unwrap();
        assert!(exp.export_with_whole_book_and_texture(&book,None,&[],&[],&edition,&paper[..paper.len()-1],&bad).is_err());
        assert!(!bad.exists());
        exp.export_with_whole_book_and_texture(&book,None,&[],&[],&edition,&paper,&out).unwrap();
        let zip_data = |path:&Path,file:&str| {
            let mut z=zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
            let mut bytes=Vec::new(); z.by_name(file).unwrap().read_to_end(&mut bytes).unwrap(); bytes
        };
        let get=|p,file| String::from_utf8(zip_data(p,file)).unwrap();
        assert_eq!(zip_data(&out,"OEBPS/images/editorial-paper.png"),paper);
        let opf=get(&out,"OEBPS/content.opf");
        assert!(opf.contains("id=\"editorial-paper\" href=\"images/editorial-paper.png\" media-type=\"image/png\""));
        assert!(!opf.contains("id=\"editorial-figure\"")&&!opf.contains("properties=\"cover-image\""));
        assert!(!get(&plain,"OEBPS/content.opf").contains("editorial-paper"));
        let css=get(&out,"OEBPS/style.css");
        assert_eq!(css.matches("url(images/editorial-paper.png)").count(),1);
        assert!(!css.contains("url(http"));
        assert!(css.contains(".abf-whole-textured .abf-candidate-opener"));
        let c=get(&out,"OEBPS/text/chapter-000.xhtml");
        assert_eq!(c.replace(" abf-whole-textured",""),get(&plain,"OEBPS/text/chapter-000.xhtml"));
        assert!(get(&out,"OEBPS/text/paper-credits.xhtml").contains("ambientCG Paper001"));
        assert!(get(&out,"OEBPS/nav.xhtml").contains("text/paper-credits.xhtml"));
        for p in [out,plain] { std::fs::remove_file(p).unwrap(); }
    }


    #[test]
    #[ignore = "requires both exact staged Met originals and the Paper001 tile; no downloads"]
    fn combined_whole_decorations_dedupe_same_asset_and_keep_distinct_scene_plate() {
        use crate::{figure_block_fingerprint, FigureCaption, FigurePlacement, MetChapterOpener, MetFigureEdition, WholeBookEdition, WholeBookOptions};
        use abf_ir::Span;
        let mut book=sample_book();
        book.chapters[0].blocks[0].span=Some(Span::new(0,9));
        book.chapters[0].push(Block::paragraph("◇").with_span(Span::new(40,43)));
        book.chapters[0].push(Block::paragraph("After the author's scene marker."));
        let workspace=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let wave=std::fs::read(workspace.join("assets/premium-open-art/met-70033-original.jpg")).unwrap();
        let fan=std::fs::read(workspace.join("assets/premium-open-art/met-54400-original.jpg")).unwrap();
        let paper=std::fs::read(workspace.join("assets/premium-textures/paper-fiber-neutral.png")).unwrap();
        let place=|index, alt:&str| FigurePlacement{chapter_id:"ch0".into(),block_index:index,block_fingerprint:figure_block_fingerprint(&book.chapters[0].blocks[index]),alt:alt.into(),caption:FigureCaption::Omitted};
        let heading=[place(0, "Historical waves")];
        let paragraph=[place(1,"Body wave plate")];
        let scene=[place(2,"Historical fans")];
        let openers=MetChapterOpener{bytes:&wave,placements:&heading};
        let same=MetFigureEdition{bytes:&wave,placements:&paragraph};
        let different=MetFigureEdition{bytes:&fan,placements:&scene};
        let options=WholeBookOptions::default();
        let exp=EpubExporter::new("", "abf", LayoutSettings::default(),"en");
        let base=std::env::temp_dir().join(format!("abf-p23-decorations-{}",std::process::id()));
        for (kind,plate,fig_count) in [("same",&same,1),("distinct",&different,2)] {
            let target=base.with_extension(format!("{kind}.epub"));
            let selection=WholeBookEdition{profile_id:"illustration-lead",options:&options,figures:Some(plate)};
            validate_whole_book_opened_edition(&book,&LayoutSettings::default(),&selection,false,&openers).unwrap();
            exp.export_with_whole_book_and_decorations(&book,None,&[],&[],&selection,&openers,&paper,&target).unwrap();
            let mut archive=zip::ZipArchive::new(File::open(&target).unwrap()).unwrap();
            assert_eq!(archive.file_names().filter(|n| n.ends_with(".jpg")).count(),fig_count);
            assert_eq!(archive.file_names().filter(|n| *n=="OEBPS/images/editorial-paper.png").count(),1);
            let mut get=|n| { let mut s=String::new();archive.by_name(n).unwrap().read_to_string(&mut s).unwrap();s };
            let chapter=get("OEBPS/text/chapter-000.xhtml");
            assert!(chapter.find("alt=\"Historical waves\"").unwrap()<chapter.find("</h2>").unwrap());
            assert_eq!(chapter.matches("<img ").count(),2);
            let sources=get("OEBPS/text/figure-credits.xhtml");
            assert_eq!(sources.matches("53.101.50").count(),1);
            assert_eq!(sources.matches("JP1812").count(),usize::from(fig_count==2));
            let css=get("OEBPS/style.css");
            assert!(css.contains("abf-whole-textured")&&css.contains("url(images/editorial-paper.png)"));
            let opf=get("OEBPS/content.opf");
            assert_eq!(opf.matches("media-type=\"image/jpeg\"").count(),fig_count);
            let roles=get("OEBPS/nav.xhtml");
            assert_eq!(roles.matches("text/figure-credits.xhtml").count(),1);
            drop(archive);
            std::fs::remove_file(target).unwrap();
        }
    }


    #[test]
    fn whole_book_toc_styling_preserves_every_navigation_node_and_target() {
        let mut book = sample_book();
        book.chapters[0].title = "第一卷　".to_string() + &"很长的章节名称考查窄屏折行和键盘焦点".repeat(7);
        book.chapters[0].blocks[0] = Block::heading(2, book.chapters[0].title.clone());
        let settings = LayoutSettings::default();
        let exp = EpubExporter::new("body{font:16px serif;}", "abf", settings, "zh-CN");
        let group = [EpubVolume {
            id: "test".into(), name: "很长的分卷名称：保留有序列表".into(),
            chapter_ids: vec!["ch0".into(), "ch1".into()],
        }];
        let options = crate::WholeBookOptions::default();
        let base = std::env::temp_dir().join(format!("abf-p29-nav-{}", std::process::id()));
        let ordinary = base.with_extension("ordinary.epub");
        let classic = base.with_extension("classical.epub");
        let narrative = base.with_extension("narrative.epub");
        exp.export_with_volumes(&book, None, &[], &group, &ordinary).unwrap();
        for (path, profile_id) in [(&classic, "folio-quiet"), (&narrative, "ribbon-romance")] {
            let options = crate::WholeBookEdition { profile_id, options: &options, figures: None };
            exp.export_with_whole_book_edition(&book, None, &[], &group, &options, path).unwrap();
        }
        let get = |path:&Path, name:&str| {
            let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
            let mut data=String::new(); zip.by_name(name).unwrap().read_to_string(&mut data).unwrap(); data
        };
        let plain=get(&ordinary,"OEBPS/nav.xhtml");
        assert!(plain.contains("很长的章节名称考查窄屏折行和键盘焦点"));
        assert!(!plain.contains("rel=\"stylesheet\"") && !plain.contains("abf-whole-nav"));
        let subtree=|s:&str| s.split_once("<nav epub:type=\"toc\"").unwrap().1.to_owned();
        for (path, role) in [(&classic,"classical"),(&narrative,"narrative")] {
            let nav=get(path,"OEBPS/nav.xhtml");
            assert!(nav.contains(r#"<link rel="stylesheet" href="style.css"/>"#));
            assert!(nav.contains(&format!("class=\"abf-whole-nav abf-whole-nav-{role}\"")));
            assert_eq!(subtree(&plain),subtree(&nav));
            assert!(nav.contains("text/chapter-000.xhtml#bodymatter"));
            let opf=get(path,"OEBPS/content.opf");
            assert_eq!(opf.matches("<itemref idref=\"nav\"/>").count(),1);
            let css=get(path,"OEBPS/style.css");
            assert!(css.contains("#toc a:focus") && css.contains("overflow-wrap"));
        }
        for p in [ordinary, classic, narrative] { std::fs::remove_file(p).unwrap(); }
    }

}

#[cfg(test)]
mod memory_archive_bounds {
    use super::*;

    #[test]
    fn memory_sink_refuses_growth_past_its_cap_without_allocating_the_gap() {
        let mut bounded = MemoryEpub::default();
        bounded.seek(SeekFrom::Start(MEMORY_EPUB_SIZE)).unwrap();
        assert!(bounded.write_all(&[1]).is_err());
        assert!(bounded.seek(SeekFrom::Current(1)).is_err());
        assert_eq!(bounded.0.position(), MEMORY_EPUB_SIZE);
        assert!(bounded.0.get_ref().is_empty());
    }
}
