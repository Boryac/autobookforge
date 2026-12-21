//! 存量 EPUB 方言归一化：把多看 / Kindle / Calibre 等私有标签与呈现包装剥离，
//! 还原为纯净的 Book IR 语义节点（标题 / 段落）。

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::name::ResolveResult;
use quick_xml::{NsReader, Reader};
use zip::ZipArchive;

use crate::IngestError;

#[derive(Debug, Default)]
struct Opf {
    title: Option<String>,
    author: Option<String>,
    manifest: HashMap<String, String>,
    spine: Vec<String>,
}

fn attr_val(e: &BytesStart, key: &str) -> Option<String> {
    for a in e.attributes().with_checks(false).flatten() {
        if a.key.local_name().as_ref() == key {
            return quick_xml::escape::unescape(&a.value).ok().map(|c| c.into_owned());
        }
    }
    None
}

fn text_of(t: &BytesText) -> String {
    quick_xml::escape::unescape(t.as_ref())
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
                if e.local_name().as_ref() == "rootfile" {
                    if let Some(p) = attr_val(&e, "full-path") {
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
                "item" => {
                    if let (Some(id), Some(href)) = (attr_val(&e, "id"), attr_val(&e, "href")) {
                        opf.manifest.insert(id, join_path(opf_dir, &href));
                    }
                }
                "itemref" => {
                    if let Some(id) = attr_val(&e, "idref") {
                        opf.spine.push(id);
                    }
                }
                "title" => in_title = true,
                "creator" => in_creator = true,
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
                "title" => in_title = false,
                "creator" => in_creator = false,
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
        if matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c') {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out.trim_matches(' ').to_string()
}

fn is_authored_break(namespace: &ResolveResult<'_>, tag: &BytesStart<'_>) -> bool {
    tag.local_name().as_ref() == "br"
        && match namespace {
            ResolveResult::Unbound => true,
            ResolveResult::Bound(ns) => ns.as_ref() == "http://www.w3.org/1999/xhtml",
            ResolveResult::Unknown(_) => false,
        }
}

fn block_kind_for(name: &str) -> Option<BlockKind> {
    match name {
        "p" => Some(BlockKind::Paragraph),
        "h1" => Some(BlockKind::Heading { level: 1 }),
        "h2" => Some(BlockKind::Heading { level: 2 }),
        "h3" => Some(BlockKind::Heading { level: 3 }),
        "h4" => Some(BlockKind::Heading { level: 4 }),
        "h5" => Some(BlockKind::Heading { level: 5 }),
        "h6" => Some(BlockKind::Heading { level: 6 }),
        _ => None,
    }
}

/// 把单个 XHTML 文档解析为语义块（剥离私有标签，仅保留 p / h1-h6 文本）。
fn xhtml_blocks(bytes: &[u8]) -> Vec<Block> {
    let mut reader = NsReader::from_reader(bytes);
    let mut buf = Vec::new();
    // Keep authored breaks separate from raw text: source-code newlines are just flow spaces.
    let mut capture: Option<(String, BlockKind, Vec<String>)> = None;
    let mut out: Vec<Block> = Vec::new();

    loop {
        match reader.read_resolved_event_into(&mut buf) {
            Ok((ns, Event::Start(e))) if is_authored_break(&ns, &e) => {
                if let Some((_, _, segments)) = capture.as_mut() {
                    segments.push(String::new());
                }
            }
            Ok((ns, Event::Empty(e))) if is_authored_break(&ns, &e) => {
                if let Some((_, _, segments)) = capture.as_mut() {
                    segments.push(String::new());
                }
            }
            Ok((_, Event::Start(e))) => {
                let name = e.local_name().as_ref().to_string();
                if let Some(kind) = block_kind_for(&name) {
                    capture = Some((name, kind, vec![String::new()]));
                }
            }
            Ok((_, Event::Text(t))) => {
                if let Some(s) = capture.as_mut().and_then(|(_, _, lines)| lines.last_mut()) {
                    s.push_str(&text_of(&t));
                }
            }
            Ok((_, Event::CData(c))) => {
                if let Some(s) = capture.as_mut().and_then(|(_, _, lines)| lines.last_mut()) {
                    s.push_str(c.as_ref());
                }
            }
            Ok((_, Event::GeneralRef(r))) => {
                if let Some(s) = capture.as_mut().and_then(|(_, _, lines)| lines.last_mut()) {
                    if let Ok(Some(c)) = r.resolve_char_ref() {
                        s.push(c);
                    } else if let Some(entity) =
                        quick_xml::escape::resolve_predefined_entity(r.as_ref())
                    {
                        s.push_str(entity);
                    }
                }
            }
            Ok((_, Event::End(e))) => {
                let name = e.local_name().as_ref().to_string();
                let is_end = capture
                    .as_ref()
                    .map(|(tag, _, _)| tag == &name)
                    .unwrap_or(false);
                if is_end {
                    let (_, kind, segments) = capture.take().unwrap();
                    let norm = segments
                        .iter()
                        .map(|s| normalize_text(s))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !norm.trim_matches('\n').is_empty() {
                        out.push(Block {
                            kind,
                            text: norm,
                            span: None,
                        });
                    }
                }
            }
            Ok((_, Event::Eof)) => break,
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
        language: None,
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
            .filter_map(|r| r.ok())
            .map(|c| c.into_owned())
            .filter(|n| n.ends_with(".xhtml") || n.ends_with(".html"))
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

    fn build_epub(path: &Path, chapter: Option<&str>) {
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
            chapter.unwrap_or(r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:mbp="http://www.mobipocket.com" xmlns:duokan="http://www.duokan.com">
<body>
 <mbp:pagebreak/>
 <h1 class="duokan-heading">第一章 归来</h1>
 <p class="calibre1">正文<span>一</span>段。</p>
 <div class="duokan-image-single"><p>第二段。</p></div>
 <mbp:pagebreak/>
</body></html>"#).as_bytes(),
        )
        .unwrap();

        zw.finish().unwrap();
    }

    #[test]
    fn normalizes_vendor_epub() {
        let mut p = std::env::temp_dir();
        p.push(format!("abf_test_{}.epub", std::process::id()));
        build_epub(&p, None);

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
    fn preserves_authored_xhtml_breaks_and_typographic_spaces() {
        let p = std::env::temp_dir().join(format!("abf_flow_{}.epub", std::process::id()));
        build_epub(&p, Some(concat!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:h="http://www.w3.org/1999/xhtml" xmlns:f="urn:foreign"><body>"#,
            "<h1>Flow</h1><p>  &#160;Alpha\r\n   <a href=\"#x\">beta</a> &amp; ",
            "gamma <br/> \n delta<h:br></h:br><br/> epsilon&#x2009; </p>",
            "<p>Left<f:br/>right<sample xmlns=\"urn:foreign\"><br/></sample>end</p>",
            "<p xmlns=\"\">legacy<br/>break</p><p> <br/> </p></body></html>",
        )));
        let result = normalize_epub(&p);
        let _ = std::fs::remove_file(&p);
        let book = result.expect("synthetic EPUB must normalize");
        let texts: Vec<_> = book.chapters[0].blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, [
            "Flow",
            "\u{00a0}Alpha beta & gamma\ndelta\n\nepsilon\u{2009}",
            "Leftrightend",
            "legacy\nbreak",
        ]);
    }
}
