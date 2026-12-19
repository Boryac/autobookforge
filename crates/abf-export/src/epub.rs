//! EPUB 3.3（Reflowable）导出：合法 ZIP 容器 + OPF 3.0 + Navigation Document。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use abf_ir::Book;
use abf_layout::LayoutSettings;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::html::{escape_html, render_chapters, render_title_page, RenderedDoc};
use crate::ExportError;

const CONTAINER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;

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
) -> String {
    let uid = uuid_from(book);
    let channel_meta = channel.map(|c| c.opf_meta()).unwrap_or("");
    let mut manifest = String::new();
    manifest.push_str("    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n");
    manifest.push_str("    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n");
    if has_cover {
        manifest.push_str("    <item id=\"cover\" href=\"images/cover.svg\" media-type=\"image/svg+xml\" properties=\"cover-image\"/>\n");
    }
    for (i, d) in docs.iter().enumerate() {
        manifest.push_str(&format!(
            "    <item id=\"ch{i}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>\n",
            escape_html(&d.path)
        ));
    }

    let mut spine = String::new();
    for i in 0..docs.len() {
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

    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"pub-id\" xml:lang=\"{lang}\">\n\
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
    <dc:identifier id=\"pub-id\">urn:uuid:{uid}</dc:identifier>\n\
    <dc:title>{title}</dc:title>\n\
    <dc:language>{lang}</dc:language>\n\
{creator}{description}{publisher}{date}{subject}{rights}{isbn}{series}{channel_meta}\
    <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta>\n\
  </metadata>\n\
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
        manifest = manifest,
        spine = spine
    )
}

fn build_nav(book: &Book, docs: &[RenderedDoc], lang: &str) -> String {
    let mut items = String::new();
    for d in docs.iter().filter(|d| d.in_toc) {
        items.push_str(&format!(
            "      <li><a href=\"{}\">{}</a></li>\n",
            escape_html(&d.path),
            escape_html(&d.title)
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
<head><meta charset=\"utf-8\"/><title>目录 · {title}</title></head>\n\
<body>\n  <nav epub:type=\"toc\" id=\"toc\">\n    <h1>目录</h1>\n    <ol>\n{items}    </ol>\n  </nav>\n</body>\n</html>\n",
        lang = escape_html(lang),
        title = escape_html(&book.meta.title),
        items = items
    )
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
        }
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
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(out_path)?;
        let mut zw = ZipWriter::new(file);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // mimetype 必须为首个条目且不压缩。
        zw.start_file("mimetype", stored)?;
        zw.write_all(b"application/epub+zip")?;

        zw.start_file("META-INF/container.xml", deflate)?;
        zw.write_all(CONTAINER_XML.as_bytes())?;

        let mut docs = render_chapters(book, &self.settings, &self.body_class, &self.language);
        if self.colophon {
            if let Some(c) = crate::render_colophon(book, &self.language) {
                docs.push(c);
            }
        }
        if self.title_page {
            docs.insert(0, render_title_page(book, &self.body_class, &self.language));
        }

        zw.start_file("OEBPS/content.opf", deflate)?;
        zw.write_all(build_opf(book, &docs, cover_svg.is_some(), &self.language, self.channel).as_bytes())?;

        zw.start_file("OEBPS/nav.xhtml", deflate)?;
        zw.write_all(build_nav(book, &docs, &self.language).as_bytes())?;

        zw.start_file("OEBPS/style.css", deflate)?;
        zw.write_all(self.css.as_bytes())?;

        if let Some(svg) = cover_svg {
            zw.start_file("OEBPS/images/cover.svg", deflate)?;
            zw.write_all(svg.as_bytes())?;
        }

        for d in &docs {
            zw.start_file(format!("OEBPS/{}", d.path), deflate)?;
            zw.write_all(d.content.as_bytes())?;
        }

        zw.finish()?;

        let bytes = std::fs::metadata(out_path)?.len();
        Ok(EpubReport {
            path: out_path.to_path_buf(),
            chapters: docs.len(),
            bytes,
        })
    }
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
        let names: Vec<String> = archive.file_names().map(str::to_string).collect();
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

        let _ = std::fs::remove_file(&p);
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
}
