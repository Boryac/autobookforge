//! 存量 EPUB 方言归一化：把多看 / Kindle / Calibre 等私有标签与呈现包装剥离，
//! 还原为纯净的 Book IR 语义节点（标题 / 段落）。

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use crate::IngestError;

#[derive(Debug, Default)]
struct Opf {
    title: Option<String>,
    author: Option<String>,
    manifest: HashMap<String, String>,
    spine: Vec<String>,
}

fn attr_val(e: &BytesStart, key: &[u8]) -> Option<String> {
    for a in e.attributes().with_checks(false).flatten() {
        if a.key.local_name().as_ref() == key {
            return Some(String::from_utf8_lossy(&a.value).into_owned());
        }
    }
    None
}

fn text_of(t: &BytesText) -> String {
    t.unescape()
        .map(|c| c.into_owned())
        .unwrap_or_default()
}

fn parent_dir(path: &str) -> String {
    match path.rfind('/') {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

/// 把相对 href 解析为 zip 内规范化路径。
fn join_path(dir: &str, href: &str) -> String {
    if href.starts_with('/') {
        return href.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = if dir.is_empty() {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    for seg in href.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn read_entry(archive: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>, IngestError> {
    let mut f = archive
        .by_name(name)
        .map_err(|e| IngestError::Epub(format!("缺少条目 {name}: {e}")))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| IngestError::Epub(format!("读取条目 {name} 失败: {e}")))?;
    Ok(buf)
}

fn opf_path_from_container(bytes: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"rootfile" {
                    if let Some(p) = attr_val(&e, b"full-path") {
                        return Some(p);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    None
}

fn parse_opf(bytes: &[u8], opf_dir: &str) -> Result<Opf, IngestError> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut opf = Opf::default();
    let mut in_title = false;
    let mut in_creator = false;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"item" => {
                    if let (Some(id), Some(href)) = (attr_val(&e, b"id"), attr_val(&e, b"href")) {
                        opf.manifest.insert(id, join_path(opf_dir, &href));
                    }
                }
                b"itemref" => {
                    if let Some(id) = attr_val(&e, b"idref") {
                        opf.spine.push(id);
                    }
                }
                b"title" => in_title = true,
                b"creator" => in_creator = true,
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if in_title && opf.title.is_none() {
                    opf.title = Some(text_of(&t));
                }
                if in_creator && opf.author.is_none() {
                    opf.author = Some(text_of(&t));
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"title" => in_title = false,
                b"creator" => in_creator = false,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(err) => return Err(IngestError::Epub(format!("OPF 解析失败: {err}"))),
            _ => {}
        }
        buf.clear();
    }
    Ok(opf)
}

fn normalize_text(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn block_kind_for(name: &[u8]) -> Option<BlockKind> {
    match name {
        b"p" => Some(BlockKind::Paragraph),
        b"h1" => Some(BlockKind::Heading { level: 1 }),
        b"h2" => Some(BlockKind::Heading { level: 2 }),
        b"h3" => Some(BlockKind::Heading { level: 3 }),
        b"h4" => Some(BlockKind::Heading { level: 4 }),
        b"h5" => Some(BlockKind::Heading { level: 5 }),
        b"h6" => Some(BlockKind::Heading { level: 6 }),
        _ => None,
    }
}

/// 把单个 XHTML 文档解析为语义块（剥离私有标签，仅保留 p / h1-h6 文本）。
/// 段内 `<br/>` 记为换行；含两行以上的段落归一为诗行组。
fn xhtml_blocks(bytes: &[u8]) -> Vec<Block> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut capture: Option<(Vec<u8>, BlockKind, String)> = None;
    let mut out: Vec<Block> = Vec::new();

    fn line_break(capture: &mut Option<(Vec<u8>, BlockKind, String)>) {
        if let Some((_, kind, s)) = capture.as_mut() {
            if matches!(kind, BlockKind::Paragraph) {
                s.push('\n');
            }
        }
    }

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_vec();
                if let Some(kind) = block_kind_for(&name) {
                    capture = Some((name, kind, String::new()));
                } else if name == b"br" {
                    line_break(&mut capture);
                }
            }
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"br" {
                    line_break(&mut capture);
                }
            }
            Ok(Event::Text(t)) => {
                if let Some((_, _, s)) = capture.as_mut() {
                    s.push_str(&text_of(&t));
                }
            }
            Ok(Event::CData(c)) => {
                if let Some((_, _, s)) = capture.as_mut() {
                    s.push_str(&String::from_utf8_lossy(c.as_ref()));
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_vec();
                let is_end = capture
                    .as_ref()
                    .map(|(tag, _, _)| tag.as_slice() == name.as_slice())
                    .unwrap_or(false);
                if is_end {
                    let (_, kind, text) = capture.take().unwrap();
                    let mut lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                    let block = if kind == BlockKind::Paragraph && lines.len() > 1 {
                        Some(Block::verse(lines.drain(..)))
                    } else {
                        let norm = normalize_text(&text);
                        Some(Block {
                            kind,
                            text: norm,
                            span: None,
                            translation: None,
                        })
                        .filter(|b| !b.text.is_empty())
                    };
                    out.extend(block);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未命名")
        .to_string()
}

/// 归一化存量 EPUB 为 Book IR。
pub fn normalize_epub(path: &Path) -> Result<Book, IngestError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| IngestError::Epub(format!("打开 EPUB 失败: {e}")))?;

    let container = read_entry(&mut archive, "META-INF/container.xml")?;
    let opf_path =
        opf_path_from_container(&container).unwrap_or_else(|| "OEBPS/content.opf".to_string());
    let opf_bytes = read_entry(&mut archive, &opf_path)?;
    let opf_dir = parent_dir(&opf_path);
    let opf = parse_opf(&opf_bytes, &opf_dir)?;

    let meta = BookMeta {
        title: opf.title.clone().unwrap_or_else(|| file_stem(path)),
        author: opf.author.clone(),
        ..Default::default()
    };
    let mut book = Book::new(meta);

    let mut docs: Vec<String> = opf
        .spine
        .iter()
        .filter_map(|id| opf.manifest.get(id).cloned())
        .collect();
    if docs.is_empty() {
        let mut names: Vec<String> = archive
            .file_names()
            .filter(|n| n.ends_with(".xhtml") || n.ends_with(".html"))
            .map(str::to_string)
            .collect();
        names.sort();
        docs = names;
    }

    let mut idx = 0usize;
    for doc in docs {
        let Ok(bytes) = read_entry(&mut archive, &doc) else {
            continue;
        };
        let blocks = xhtml_blocks(&bytes);
        if blocks.is_empty() {
            continue;
        }
        let title = blocks
            .iter()
            .find_map(|b| match b.kind {
                BlockKind::Heading { .. } => Some(b.text.clone()),
                _ => None,
            })
            .unwrap_or_else(|| format!("章节{}", idx + 1));
        let mut ch = Chapter::new(format!("ch{idx:03}"), title);
        ch.blocks = blocks;
        book.push(ch);
        idx += 1;
    }

    if book.chapters.is_empty() {
        book.push(Chapter::new("ch000", "正文"));
    }
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;

    fn build_epub(path: &Path) {
        build_epub_with(
            path,
            r#"<body>
 <mbp:pagebreak/>
 <h1 class="duokan-heading">第一章 归来</h1>
 <p class="calibre1">正文<span>一</span>段。</p>
 <div class="duokan-image-single"><p>第二段。</p></div>
 <mbp:pagebreak/>
</body>"#,
        )
    }

    fn build_epub_with(path: &Path, body: &str) {
        let f = File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zw.start_file("mimetype", stored).unwrap();
        zw.write_all(b"application/epub+zip").unwrap();

        zw.start_file("META-INF/container.xml", deflated)
            .unwrap();
        zw.write_all(
            r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
 <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#.as_bytes(),
        )
        .unwrap();

        zw.start_file("OEBPS/content.opf", deflated).unwrap();
        zw.write_all(
            r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>测试EPUB</dc:title>
  <dc:creator>作者甲</dc:creator>
 </metadata>
 <manifest>
  <item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
 </manifest>
 <spine><itemref idref="c1"/></spine>
</package>"#.as_bytes(),
        )
        .unwrap();

        zw.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
        zw.write_all(
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:mbp="http://www.mobipocket.com" xmlns:duokan="http://www.duokan.com">
{body}
</html>"#
            )
            .as_bytes(),
        )
        .unwrap();

        zw.finish().unwrap();
    }

    #[test]
    fn normalizes_vendor_epub() {
        let mut p = std::env::temp_dir();
        p.push(format!("abf_test_{}.epub", std::process::id()));
        build_epub(&p);

        let book = normalize_epub(&p).expect("应成功归一化");
        assert_eq!(book.meta.title, "测试EPUB");
        assert_eq!(book.meta.author.as_deref(), Some("作者甲"));
        assert_eq!(book.chapters.len(), 1);
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks.len(), 3);
        assert!(matches!(blocks[0].kind, BlockKind::Heading { level: 1 }));
        assert_eq!(blocks[0].text, "第一章 归来");
        assert_eq!(blocks[1].text, "正文一段。");
        assert_eq!(blocks[2].text, "第二段。");

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn br_separated_lines_become_verse() {
        let mut p = std::env::temp_dir();
        p.push(format!("abf_test_verse_{}.epub", std::process::id()));
        build_epub_with(
            &p,
            r#"<body>
 <h1>登鹳雀楼</h1>
 <p>白日依山尽，<br/>黄河入海流。<br/>欲穷千里目，<br/>更上一层楼。</p>
 <p>他说：<br/></p>
</body>"#,
        );

        let book = normalize_epub(&p).expect("应成功归一化");
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks.len(), 3);
        assert!(matches!(blocks[1].kind, BlockKind::Verse));
        assert_eq!(blocks[1].text, "白日依山尽，\n黄河入海流。\n欲穷千里目，\n更上一层楼。");
        // 只有尾随 <br/> 的单行段落保持为普通段落，内容不丢。
        assert!(matches!(blocks[2].kind, BlockKind::Paragraph));
        assert_eq!(blocks[2].text, "他说：");

        let _ = std::fs::remove_file(&p);
    }
}
