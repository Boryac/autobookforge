//! 存量 EPUB：有界 ZIP 导入，保留文本、出版元数据及可解析的语义注释。
//! 不提取附件到磁盘，也不会加载远程图片、脚本或链接目标。

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::OnceLock;

use abf_ir::{Block, BlockKind, Book, BookMeta, Chapter};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::{name::ResolveResult, NsReader, Reader};
use zip::ZipArchive;

use crate::IngestError;

#[path = "epub_art.rs"]
mod art;
#[path = "epub_accessibility.rs"]
mod accessibility;
#[path = "epub_metadata.rs"]
mod metadata;
pub use metadata::{observe_epub_metadata, observe_epub_explicit_isbn, ObservedEpubField, ObservedEpubMetadata};
pub use accessibility::{inspect_accessibility, inspect_accessibility_bytes, inspect_accessibility_bytes_with_rasters,
    EpubPackageAudit, EpubRasterEnvelopeAudit, PackageAuditFinding};
pub use art::{EpubArtAsset, EpubArtBundle, EpubArtCaption, EpubArtImage, EpubArtManifest, EpubArtPlacement, recognize_raster_envelope};

const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 8192;
const MAX_DOCS: usize = 4096;
const MAX_MEMBER_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_TEXT_BYTES: u64 = 64 * 1024 * 1024;

fn issue(detail: impl Into<String>) -> IngestError { IngestError::Epub(detail.into()) }

#[derive(Debug, Default)]
struct Opf {
    meta: BookMeta,
    manifest: BTreeMap<String, String>,
    html: BTreeSet<String>,
    spine: Vec<String>,
}

fn attr_val(e: &BytesStart, key: &[u8]) -> Option<String> {
    e.attributes().with_checks(false).flatten().find_map(|a| {
        if a.key.local_name().as_ref() == key {
            let value = String::from_utf8_lossy(&a.value);
            quick_xml::escape::unescape(&value).ok().map(|v| v.into_owned())
        } else { None }
    })
}

fn text_of(t: &BytesText) -> String {
    t.unescape().map(|c| c.into_owned()).unwrap_or_default()
}

fn parent_dir(path: &str) -> &str { path.rsplit_once('/').map_or("", |(parent, _)| parent) }

fn decode_uri(value: &str) -> Option<String> {
    if value.len() > 4096 { return None; }
    let mut output = Vec::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            let decoded = (hi * 16 + lo) as u8;
            // Do not interpret encoded file separators or nested escapes.
            if matches!(decoded, b'/' | b'\\' | b'%') { return None; }
            output.push(decoded);
        } else { output.push(b); }
    }
    let value = String::from_utf8(output).ok()?;
    if value.chars().any(char::is_control) { return None; }
    Some(value)
}

/// Resolve only an archive-local URI, allowing ordinary ../ references inside
/// the ZIP without ever popping across the ZIP root.
fn resolve_member(dir: &str, href: &str) -> Option<String> {
    let href = decode_uri(href)?;
    if href.is_empty() || href.starts_with('/') || href.ends_with('/')
        || href.contains(['\\', ':', '?', '#'])
    {
        return None;
    }
    let mut clean: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for piece in href.split('/') {
        match piece {
            "." => {}
            ".." => { clean.pop()?; }
            "" => return None,
            other => clean.push(other),
        }
    }
    (!clean.is_empty()).then(|| clean.join("/"))
}

fn read_entry<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str, used: &mut u64) -> Result<Vec<u8>, IngestError> {
    let mut file = archive.by_name(name).map_err(|err| issue(format!("缺少条目 {name}: {err}")))?;
    let limit = MAX_MEMBER_BYTES.min(MAX_TOTAL_TEXT_BYTES - *used);
    if file.size() > limit { return Err(issue(format!("EPUB 解压文本超过上限：{name}"))); }
    let mut output = Vec::new();
    (&mut file).take(limit + 1).read_to_end(&mut output)
        .map_err(|err| issue(format!("读取条目 {name} 失败：{err}")))?;
    if output.len() as u64 > limit { return Err(issue(format!("EPUB 解压文本超过上限：{name}"))); }
    *used += output.len() as u64;
    Ok(output)
}

fn opf_path_from_container(bytes: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == b"rootfile" {
                    if let Some(p) = attr_val(&e, b"full-path") { return Some(p); }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    None
}

fn metadata_item(opf: &mut Opf, e: &BytesStart, opf_dir: &str) -> Result<(), IngestError> {
    match e.local_name().as_ref() {
        b"item" => {
            if let (Some(id), Some(href)) = (attr_val(e, b"id"), attr_val(e, b"href")) {
                // Manifest may contain legitimate network fonts or resources,
                // but they do not enter the local text importer.
                if href.starts_with("https://") || href.starts_with("http://") {
                    return Ok(());
                }
                let path = resolve_member(opf_dir, &href)
                    .ok_or_else(|| issue("OPF 资源路径超出压缩包或不是受支持的相对路径"))?;
                if attr_val(e, b"media-type").as_deref() == Some("application/xhtml+xml")
                    || path.ends_with(".xhtml") || path.ends_with(".html") || path.ends_with(".htm")
                {
                    opf.html.insert(path.clone());
                }
                opf.manifest.insert(id, path);
            }
        }
        b"itemref" => {
            if let Some(id) = attr_val(e, b"idref") { opf.spine.push(id); }
        }
        _ => {}
    }
    Ok(())
}

fn parse_opf(bytes: &[u8], opf_dir: &str) -> Result<Opf, IngestError> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut opf = Opf::default();
    let mut depth = 0u32;
    let mut metadata_depth = None;
    let mut field: Option<(u32, Vec<u8>, String, bool)> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                let name = e.local_name();
                if name.as_ref() == b"metadata" { metadata_depth = Some(depth); }
                if metadata_depth.is_some_and(|d| depth == d + 1) {
                    match name.as_ref() {
                        b"title" | b"creator" | b"language" | b"rights" | b"publisher" |
                        b"description" | b"subject" | b"date" | b"identifier" => {
                            let isbn = attr_val(&e, b"scheme").is_some_and(|scheme| scheme.eq_ignore_ascii_case("isbn"));
                            field = Some((depth, name.as_ref().to_vec(), String::new(), isbn));
                        }
                        _ => {}
                    }
                }
                metadata_item(&mut opf, &e, opf_dir)?;
            }
            Ok(Event::Empty(e)) => metadata_item(&mut opf, &e, opf_dir)?,
            Ok(Event::Text(t)) => { if let Some((_, _, value, _)) = &mut field { value.push_str(&text_of(&t)); } }
            Ok(Event::CData(t)) => { if let Some((_, _, value, _)) = &mut field { value.push_str(&String::from_utf8_lossy(t.as_ref())); } }
            Ok(Event::End(_)) => {
                if field.as_ref().is_some_and(|f| f.0 == depth) {
                    let (_, name, value, isbn) = field.take().unwrap();
                    let value = normalize_text(&value);
                    if !value.is_empty() {
                        let addition = match name.as_slice() {
                            b"title" => { if opf.meta.title.is_empty() { opf.meta.title = value.clone(); } None }
                            b"creator" => Some(&mut opf.meta.author),
                            b"language" => Some(&mut opf.meta.language),
                            b"rights" => Some(&mut opf.meta.rights),
                            b"publisher" => Some(&mut opf.meta.publisher),
                            b"description" => Some(&mut opf.meta.description),
                            b"subject" => Some(&mut opf.meta.subject),
                            b"date" => Some(&mut opf.meta.publish_date),
                            b"identifier" if isbn || value.to_ascii_lowercase().starts_with("urn:isbn:") => {
                                if opf.meta.isbn.is_none() {
                                    let isbn = if value.to_ascii_lowercase().starts_with("urn:isbn:") { &value[9..] } else { &value };
                                    opf.meta.isbn = Some(isbn.trim().to_owned());
                                }
                                None
                            }
                            _ => None,
                        };
                        if let Some(slot) = addition { if slot.is_none() { *slot = Some(value); } }
                    }
                }
                if metadata_depth == Some(depth) { metadata_depth = None; }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(issue(format!("OPF 解析失败：{err}"))),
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
            if !prev_space { out.push(' '); prev_space = true; }
        } else { out.push(c); prev_space = false; }
    }
    out.trim().to_string()
}

fn html_flow_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

// Do not treat NBSP/thin space and other authored Unicode separators as
// ignorable formatting. This is bounded text extraction, not CSS layout.
fn normalize_xhtml_flow(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if html_flow_whitespace(c) {
            space = !out.is_empty();
        } else {
            if space { out.push(' '); }
            out.push(c);
            space = false;
        }
    }
    out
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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct NoteKey(String, String);

fn safe_id(id: String) -> Option<String> {
    (!id.is_empty() && id.len() <= 512 && !id.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(id)
}

fn note_destination(doc: &str, href: &str) -> Option<NoteKey> {
    let (path, fragment) = href.split_once('#')?;
    let id = safe_id(decode_uri(fragment)?)?;
    let path = if path.is_empty() { doc.to_owned() } else { resolve_member(parent_dir(doc), path)? };
    Some(NoteKey(path, id))
}

fn has_token(e: &BytesStart, key: &[u8], tokens: &[&str]) -> bool {
    attr_val(e, key).is_some_and(|value| value.split_ascii_whitespace().any(|part| tokens.contains(&part)))
}

const XML_NAMESPACE: &[u8] = b"http://www.w3.org/XML/1998/namespace";
const EPUB_NAMESPACE: &[u8] = b"http://www.idpf.org/2007/ops";

fn is_note(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> bool {
    let name = element.local_name();
    if !xhtml_element(reader, element, &[name.as_ref()]) { return false; }
    let matches = |value: Option<String>, names: &[&str]| {
        value.is_some_and(|v| v.split_ascii_whitespace().any(|part| names.contains(&part)))
    };
    let types = ["footnote", "endnote", "rearnote"];
    matches(exact_note_attribute(reader, element, Some(EPUB_NAMESPACE), b"type"), &types)
        // Keep the legacy unqualified type used by older imported books.
        || matches(exact_note_attribute(reader, element, None, b"type"), &types)
        || matches(exact_note_attribute(reader, element, None, b"role"), &["doc-footnote", "doc-endnote"])
}

fn is_ref(e: &BytesStart) -> bool {
    has_token(e, b"type", &["noteref"]) || has_token(e, b"role", &["doc-noteref"])
}

fn is_backlink(e: &BytesStart) -> bool {
    has_token(e, b"role", &["doc-backlink"]) || has_token(e, b"type", &["backlink"])
}

enum Passage {
    Text(String),
    Reference { target: NoteKey, label: String, reviewable: bool },
}

type PendingReference = (u32, NoteKey, String, bool);

const MAX_EPUB_NOTE_REVIEW_LOCATIONS: usize = 24;

#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct EpubDuplicateNoteReview {
    /// Count of visible refs kept as literal text because the exact target was duplicated.
    pub literal_fallbacks: usize,
    pub locations: Vec<EpubDuplicateNoteLocation>,
    pub locations_truncated: bool,
    /// Note-containing XML members for which identity could not be assessed.
    pub unassessed_note_members: usize,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct EpubDuplicateNoteLocation {
    /// Zero-based chapter and block in the emitted normalized book, not source offsets.
    pub chapter_index: usize,
    pub block_index: usize,
    pub references: usize,
}

#[derive(Default)]
struct DuplicateNoteAudit {
    destinations: BTreeSet<NoteKey>,
    report: EpubDuplicateNoteReview,
}

impl DuplicateNoteAudit {
    fn record(&mut self, chapter_index: usize, block_index: usize, references: usize) {
        self.report.literal_fallbacks += references;
        if self.report.locations.len() < MAX_EPUB_NOTE_REVIEW_LOCATIONS {
            self.report.locations.push(EpubDuplicateNoteLocation { chapter_index, block_index, references });
        } else {
            self.report.locations_truncated = true;
        }
    }
}

struct RawBlock { kind: BlockKind, text: Vec<Passage> }

impl RawBlock {
    fn push(&mut self, text: &str) {
        if let Some(Passage::Text(previous)) = self.text.last_mut() { previous.push_str(text); }
        else { self.text.push(Passage::Text(text.into())); }
    }
}

#[derive(Default)]
struct ParsedDoc {
    title: Option<String>,
    blocks: Vec<RawBlock>,
    notes: BTreeMap<NoteKey, String>,
}

fn append_xhtml_text(
    capture: &mut Option<(u32, RawBlock)>,
    note: &mut Option<(u32, NoteKey, String)>,
    reference: &mut Option<PendingReference>,
    text: &str,
) {
    // XML line breaks and indentation are collapsible source whitespace. Only
    // append_xhtml_break may insert a hard LF into captured paragraph text.
    let flattened;
    let text = if text.contains(['\n', '\r', '\t', '\x0c']) {
        flattened = text.replace(['\n', '\r', '\t', '\x0c'], " ");
        flattened.as_str()
    } else { text };
    if let Some((_, _, label, _)) = reference { label.push_str(text); }
    else if let Some((_, _, text_buffer)) = note { text_buffer.push_str(text); }
    else if let Some((_, block)) = capture { block.push(text); }
}

fn append_xhtml_break(
    capture: &mut Option<(u32, RawBlock)>,
    note: &mut Option<(u32, NoteKey, String)>,
    reference: &mut Option<PendingReference>,
) {
    if note.is_some() || reference.is_some() {
        append_xhtml_text(capture, note, reference, " ");
    } else if let Some((_, block)) = capture {
        block.push("\n");
    }
}

fn xhtml_element(reader: &NsReader<&[u8]>, element: &BytesStart<'_>, names: &[&[u8]]) -> bool {
    if !names.contains(&element.local_name().as_ref()) { return false; }
    match reader.resolve_element(element.name()).0 {
        ResolveResult::Bound(ns) => ns.as_ref() == b"http://www.w3.org/1999/xhtml",
        // Some existing vendor files have no default namespace at all.
        ResolveResult::Unbound => names.contains(&element.name().as_ref()),
        ResolveResult::Unknown(_) => false,
    }
}

fn xhtml_break(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> bool {
    xhtml_element(reader, element, &[b"br"])
}

fn exact_note_attribute(
    reader: &NsReader<&[u8]>, element: &BytesStart<'_>, namespace: Option<&[u8]>, name: &[u8],
) -> Option<String> {
    let mut result = None;
    for attribute in element.attributes() {
        let a = attribute.ok()?;
        let (ns, local) = reader.resolve_attribute(a.key);
        let matches_ns = match (ns, namespace) {
            (ResolveResult::Unbound, None) => true,
            (ResolveResult::Bound(ns), Some(expected)) => ns.as_ref() == expected,
            _ => false,
        };
        if matches_ns && local.as_ref() == name {
            if result.is_some() { return None; }
            result = Some(a.unescape_value().ok()?.into_owned());
        }
    }
    result
}

fn note_fragment_ids(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> (Option<String>, Option<String>) {
    (
        exact_note_attribute(reader, element, None, b"id").and_then(safe_id),
        exact_note_attribute(reader, element, Some(XML_NAMESPACE), b"id").and_then(safe_id),
    )
}

/// Reconcile candidate notes with their document's exact fragment IDs.
/// This uses already-limited resident XHTML bytes and only candidate IDs.
/// A second element (even non-note or empty) makes the fragment ambiguous.
fn retain_unique_note_targets(
    bytes: &[u8], notes: &mut BTreeMap<NoteKey, String>, mut review: Option<&mut DuplicateNoteAudit>,
) {
    if notes.is_empty() { return; }
    let mut counts: BTreeMap<String, u8> = notes.keys().map(|key| (key.1.clone(), 0)).collect();
    let mut reader = NsReader::from_reader(bytes);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                if element.attributes().any(|attr| attr.is_err()) {
                    if let Some(audit) = review.as_deref_mut() { audit.report.unassessed_note_members += 1; }
                    notes.clear();
                    return;
                }
                let (id, xml_id) = note_fragment_ids(&reader, &element);
                for id in id.as_deref().into_iter().chain(xml_id.as_deref().filter(|xml| Some(*xml) != id.as_deref())) {
                    if let Some(count) = counts.get_mut(id) { *count = count.saturating_add(1); }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                if let Some(audit) = review.as_deref_mut() { audit.report.unassessed_note_members += 1; }
                notes.clear();
                return;
            }
            _ => {}
        }
    }
    notes.retain(|key, _| {
        let count = counts.get(key.1.as_str()).copied().unwrap_or(0);
        if count > 1 {
            if let Some(audit) = review.as_deref_mut() { audit.destinations.insert(key.clone()); }
        }
        count == 1
    });
}

fn marked_endnotes_group(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> bool {
    xhtml_element(reader, element, &[b"section", b"aside", b"div", b"ol", b"ul"])
        && (exact_note_attribute(reader, element, None, b"role")
            .is_some_and(|v| v.split_ascii_whitespace().next() == Some("doc-endnotes"))
            || exact_note_attribute(reader, element, Some(b"http://www.idpf.org/2007/ops"), b"type")
                .is_some_and(|v| v.split_ascii_whitespace().any(|part| part == "endnotes")))
}

fn xhtml_title(bytes: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut title = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"title" => title = Some(String::new()),
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"body" => return None,
            Ok(Event::Text(t)) => { if let Some(out) = &mut title { out.push_str(&text_of(&t)); } }
            Ok(Event::CData(t)) => { if let Some(out) = &mut title { out.push_str(&String::from_utf8_lossy(t.as_ref())); } }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"title" => {
                return title.map(|value| normalize_text(&value)).filter(|value| !value.is_empty());
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QuoteShape { Flat, Paragraphs }

struct QuoteCandidate {
    after_start: u64,
    depth: u32,
    shape: Option<QuoteShape>,
    ambiguous: bool,
}
impl QuoteCandidate {
    fn mark(&mut self, shape: QuoteShape) {
        if self.shape.is_some_and(|old| old != shape) { self.ambiguous = true; }
        self.shape = Some(shape);
    }
}

// Decide only structurally unambiguous native quote scopes, before capturing
// any text. Mixed bare flow plus paragraphs, unknown/foreign markup, and nested
// structures stay on the old paragraph path instead of being misclassified.
fn quote_shapes(bytes: &[u8]) -> BTreeMap<u64, QuoteShape> {
    const INLINE: &[&[u8]] = &[b"a", b"abbr", b"b", b"bdi", b"bdo", b"br", b"cite",
        b"code", b"em", b"i", b"kbd", b"mark", b"q", b"s", b"samp", b"small",
        b"span", b"strong", b"sub", b"sup", b"u", b"var"];
    let mut reader = NsReader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut depth = 0u32;
    let mut candidate = None::<QuoteCandidate>;
    let mut result = BTreeMap::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                let start = matches!(&event, Event::Start(_));
                let (Event::Start(element) | Event::Empty(element)) = event else { unreachable!() };
                let child_depth = depth + 1;
                if let Some(current) = &mut candidate {
                    let direct = child_depth == current.depth + 1;
                    if direct && xhtml_element(&reader, &element, &[b"p"]) {
                        current.mark(QuoteShape::Paragraphs);
                    } else if xhtml_element(&reader, &element, INLINE) {
                        if direct { current.mark(QuoteShape::Flat); }
                    } else {
                        current.ambiguous = true;
                    }
                } else if start && xhtml_element(&reader, &element, &[b"blockquote"]) {
                    candidate = Some(QuoteCandidate {
                        after_start: reader.buffer_position(), depth: child_depth, shape: None, ambiguous: false,
                    });
                }
                depth += u32::from(start);
            }
            Ok(Event::Text(t)) => {
                if let Some(current) = &mut candidate {
                    match t.unescape() {
                        Ok(s) if current.depth == depth && s.chars().any(|c| !html_flow_whitespace(c)) => current.mark(QuoteShape::Flat),
                        Err(_) => current.ambiguous = true,
                        _ => {}
                    }
                }
            }
            Ok(Event::CData(t)) => {
                if let Some(current) = &mut candidate {
                    match std::str::from_utf8(t.as_ref()) {
                        Ok(s) if current.depth == depth && s.chars().any(|c| !html_flow_whitespace(c)) => current.mark(QuoteShape::Flat),
                        Err(_) => current.ambiguous = true,
                        _ => {}
                    }
                }
            }
            Ok(Event::PI(_) | Event::DocType(_)) => {
                if let Some(current) = &mut candidate { current.ambiguous = true; }
            }
            Ok(Event::End(_)) => {
                if candidate.as_ref().is_some_and(|q| q.depth == depth) {
                    let q = candidate.take().unwrap();
                    if let Some(shape) = q.shape.filter(|_| !q.ambiguous) {
                        if result.len() == 4096 { break; }
                        result.insert(q.after_start, shape);
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    result
}

/// Retain compact typed inline references until every local definition is known.
fn xhtml_blocks(bytes: &[u8], path: &str, review: Option<&mut DuplicateNoteAudit>) -> ParsedDoc {
    let review_requested = review.is_some();
    let quote_shapes = quote_shapes(bytes);
    let mut reader = NsReader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut out = ParsedDoc { title: xhtml_title(bytes), ..ParsedDoc::default() };
    let mut depth = 0u32;
    let mut suppressed = None;
    let mut capture = None;
    let mut note = None;
    let mut reference = None;
    let mut endnotes_group = None;
    let mut quote_paragraphs = None;
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                if suppressed.is_some() { continue; }
                let name = e.local_name();
                let name = name.as_ref();
                if matches!(name, b"head" | b"script" | b"style")
                    || (name == b"h3" && has_token(&e, b"class", &["abf-footnotes-title"]))
                    || (note.is_some() && ((name == b"a" && is_backlink(&e))
                        || (name == b"span" && has_token(&e, b"class", &["abf-footnote-num"]))))
                {
                    suppressed = Some(depth);
                    continue;
                }
                if note.is_none() {
                    if endnotes_group.is_none() && marked_endnotes_group(&reader, &e) {
                        endnotes_group = Some(depth);
                    }
                    let grouped_entry = endnotes_group.is_some_and(|parent| depth > parent)
                        && xhtml_element(&reader, &e, &[b"aside", b"li"]);
                    let id = if grouped_entry || is_note(&reader, &e) {
                        let (id, xml_id) = note_fragment_ids(&reader, &e);
                        match (&id, &xml_id) {
                            (Some(id), Some(xml_id)) if id != xml_id => None,
                            _ => id.or(xml_id),
                        }
                    } else { None };
                    if let Some(id) = id {
                        note = Some((depth, NoteKey(path.to_owned(), id), String::new()));
                        continue;
                    }
                }
                if note.is_some() {
                    if matches!(name, b"p" | b"li") || xhtml_break(&reader, &e) {
                        append_xhtml_text(&mut capture, &mut note, &mut reference, " ");
                    }
                } else if capture.is_none() {
                    if let Some(shape) = quote_shapes.get(&reader.buffer_position()) {
                        match shape {
                            QuoteShape::Flat => capture = Some((depth, RawBlock { kind: BlockKind::Quote, text: Vec::new() })),
                            QuoteShape::Paragraphs => quote_paragraphs = Some(depth),
                        }
                    } else if let Some(mut kind) = block_kind_for(name) {
                        if quote_paragraphs.is_some_and(|parent| depth == parent + 1)
                            && xhtml_element(&reader, &e, &[b"p"]) {
                            kind = BlockKind::Quote;
                        }
                        capture = Some((depth, RawBlock { kind, text: Vec::new() }));
                    }
                } else if name == b"a" && reference.is_none() && is_ref(&e) {
                    let href = attr_val(&e, b"href");
                    if let Some(target) = href.as_deref().and_then(|h| note_destination(path, h)) {
                        let reviewable = review_requested && xhtml_element(&reader, &e, &[b"a"])
                            && exact_note_attribute(&reader, &e, None, b"href") == href
                            && (exact_note_attribute(&reader, &e, None, b"role")
                                .is_some_and(|v| v.split_ascii_whitespace().any(|part| part == "doc-noteref"))
                                || [Some(EPUB_NAMESPACE), None].into_iter().any(|namespace| {
                                    exact_note_attribute(&reader, &e, namespace, b"type")
                                        .is_some_and(|v| v.split_ascii_whitespace().any(|part| part == "noteref"))
                                }));
                        reference = Some((depth, target, String::new(), reviewable));
                    }
                } else if xhtml_break(&reader, &e) {
                    append_xhtml_break(&mut capture, &mut note, &mut reference);
                }
            }
            Ok(Event::Empty(e)) => {
                if suppressed.is_none() && xhtml_break(&reader, &e) {
                    append_xhtml_break(&mut capture, &mut note, &mut reference);
                }
            }
            Ok(Event::Text(t)) if suppressed.is_none() => append_xhtml_text(&mut capture, &mut note, &mut reference, &text_of(&t)),
            Ok(Event::CData(t)) if suppressed.is_none() =>
                append_xhtml_text(&mut capture, &mut note, &mut reference, &String::from_utf8_lossy(t.as_ref())),
            Ok(Event::End(_)) => {
                if suppressed == Some(depth) { suppressed = None; }
                else if suppressed.is_none() {
                    if reference.as_ref().is_some_and(|r| r.0 == depth) {
                        let (_, target, label, reviewable) = reference.take().unwrap();
                        if let Some((_, block)) = &mut capture {
                            block.text.push(Passage::Reference { target, label, reviewable });
                        }
                    }
                    if note.as_ref().is_some_and(|n| n.0 == depth) {
                        let (_, target, body) = note.take().unwrap();
                        let body = normalize_xhtml_flow(&body);
                        if !body.is_empty() { out.notes.entry(target).or_insert(body); }
                    }
                    if capture.as_ref().is_some_and(|c| c.0 == depth) {
                        let (_, block) = capture.take().unwrap();
                        out.blocks.push(block);
                    }
                }
                if endnotes_group == Some(depth) { endnotes_group = None; }
                if quote_paragraphs == Some(depth) { quote_paragraphs = None; }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    retain_unique_note_targets(bytes, &mut out.notes, review);
    out
}

fn file_stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("未命名").to_string()
}

fn materialize(
    doc: ParsedDoc,
    definitions: &BTreeMap<NoteKey, String>,
    used: &mut u64,
    chapter_index: usize,
    mut review: Option<&mut DuplicateNoteAudit>,
) -> Result<Vec<Block>, IngestError> {
    static MARKER: OnceLock<regex::Regex> = OnceLock::new();
    let marker = MARKER.get_or_init(|| regex::Regex::new(r"\[\^([0-9]+)\]").expect("constant note marker"));
    let mut reserved: BTreeSet<usize> = doc.blocks.iter().flat_map(|b| &b.text).filter_map(|p| match p {
        Passage::Text(t) => Some(t.as_str()), _ => None
    }).flat_map(|t| marker.captures_iter(t)).filter_map(|m| m[1].parse().ok()).collect();
    let mut numbered: BTreeMap<NoteKey, usize> = BTreeMap::new();
    let mut appended = Vec::new();
    let mut next = 1usize;
    let mut output = Vec::new();
    let mut charge = |bytes: usize| -> Result<(), IngestError> {
        *used += bytes as u64;
        if *used > MAX_TOTAL_TEXT_BYTES { return Err(issue("归一化的 EPUB 文本超过上限（含跨章节注释）")); }
        Ok(())
    };
    for raw in doc.blocks {
        let mut rendered = String::new();
        let mut literal_fallbacks = 0;
        for part in raw.text {
            match part {
                Passage::Text(t) => rendered.push_str(&t),
                Passage::Reference { target, label, reviewable } => {
                    if let Some(body) = definitions.get(&target) {
                        let n = *numbered.entry(target).or_insert_with(|| {
                            while reserved.contains(&next) { next += 1; }
                            let id = next;
                            reserved.insert(id);
                            appended.push((id, body));
                            id
                        });
                        rendered.push_str(&format!("[^{n}]"));
                    } else {
                        if reviewable && label.chars().any(|c| !html_flow_whitespace(c))
                            && review.as_ref().is_some_and(|audit| audit.destinations.contains(&target)) {
                            literal_fallbacks += 1;
                        }
                        rendered.push_str(&label);
                    }
                }
            }
        }
        let block = if raw.kind == BlockKind::Paragraph && rendered.contains('\n') {
            let lines: Vec<_> = rendered.split('\n').map(normalize_xhtml_flow).collect();
            let text = lines.join("\n");
            let text = text.trim_matches('\n');
            if text.contains('\n') {
                Block::verse(text.split('\n'))
            } else {
                Block::paragraph(text)
            }
        } else {
            Block { kind: raw.kind, text: normalize_xhtml_flow(&rendered), span: None, translation: None }
        };
        if !block.text.is_empty() {
            charge(block.text.len())?;
            if literal_fallbacks != 0 {
                if let Some(audit) = review.as_deref_mut() { audit.record(chapter_index, output.len(), literal_fallbacks); }
            }
            output.push(block);
        }
    }
    for (id, body) in appended {
        charge(body.len() + 40)?;
        output.push(Block::paragraph(format!("[^{id}]: {body}")));
    }
    Ok(output)
}

/// Normalize EPUB without opening any resource outside its ZIP container.
pub fn normalize_epub(path: &Path) -> Result<Book, IngestError> {
    normalize_epub_from_file(File::open(path)?, path)
}

/// Normalize the EPUB on the caller's already opened local input handle.
/// `original_name` supplies only the fallback title and is never dereferenced.
pub fn normalize_epub_from_file(file: File, original_name: &Path) -> Result<Book, IngestError> {
    let bytes = file.metadata()?.len();
    parse_epub(file, bytes, original_name, false, None).map(|(book, _)| book)
}

/// Normalize the exact bytes already selected by the caller, without copying
/// the container, reopening its path, extracting files or fetching resources.
/// The name is used only for the existing missing-title fallback.
pub fn normalize_epub_bytes(bytes: &[u8], original_name: &Path) -> Result<Book, IngestError> {
    parse_epub(Cursor::new(bytes), bytes.len() as u64, original_name, false, None).map(|(book, _)| book)
}

/// Inspect duplicate note fallbacks using the same selected EPUB handle as the normalized book.
/// No source paths, XHTML IDs, or manuscript excerpts are included in the report.
pub fn normalize_epub_with_note_review_from_file(
    file: File, original_name: &Path,
) -> Result<(Book, EpubDuplicateNoteReview), IngestError> {
    let bytes = file.metadata()?.len();
    let mut audit = DuplicateNoteAudit::default();
    let (book, _) = parse_epub(file, bytes, original_name, false, Some(&mut audit))?;
    Ok((book, audit.report))
}

/// Read an opt-in EPUB art sidecar from the same archive as the normalized book.
/// No files are created. Included artwork is not inserted into textual book IR.
pub fn read_epub_art(path: &Path) -> Result<EpubArtBundle, IngestError> {
    let file = File::open(path)?;
    let bytes = file.metadata()?.len();
    let (book, art) = parse_epub(file, bytes, path, true, None)?;
    let (manifest, assets) = art.ok_or_else(|| issue("EPUB 图片清单没有生成"))?;
    Ok(EpubArtBundle { book, manifest, assets })
}

fn parse_epub<R: Read + Seek>(
    reader: R, byte_len: u64, path: &Path, with_art: bool, mut review: Option<&mut DuplicateNoteAudit>,
) -> Result<(Book, Option<(EpubArtManifest, Vec<EpubArtAsset>)>), IngestError> {
    if byte_len > MAX_ARCHIVE_BYTES { return Err(issue("EPUB 文件超过导入大小上限")); }
    let mut archive = ZipArchive::new(reader).map_err(|err| issue(format!("打开 EPUB 失败：{err}")))?;
    if archive.len() > MAX_ENTRIES { return Err(issue("EPUB 压缩包条目数超过上限")); }

    let mut input_size = 0u64;
    let container = read_entry(&mut archive, "META-INF/container.xml", &mut input_size)?;
    let path_or_default = opf_path_from_container(&container).unwrap_or_else(|| "OEBPS/content.opf".into());
    let opf_path = resolve_member("", &path_or_default).ok_or_else(|| issue("EPUB 的 OPF 路径不在压缩包内"))?;
    let opf_bytes = read_entry(&mut archive, &opf_path, &mut input_size)?;
    let mut opf = parse_opf(&opf_bytes, parent_dir(&opf_path))?;
    let mut art = with_art.then(|| art::Collector::new(&opf_bytes, parent_dir(&opf_path))).transpose()?;
    if opf.meta.title.is_empty() { opf.meta.title = file_stem(path); }

    let mut spine: Vec<String> = opf.spine.iter().filter_map(|id| opf.manifest.get(id))
        .filter(|doc| opf.html.contains(*doc)).cloned().collect();
    let mut seen = BTreeSet::new();
    spine.retain(|path| seen.insert(path.clone()));
    if spine.is_empty() {
        spine = archive.file_names().filter(|n| n.ends_with(".xhtml") || n.ends_with(".html"))
            .filter(|n| resolve_member("", n).is_some_and(|safe| safe == *n)).map(str::to_string).collect();
        spine.sort_unstable();
        spine.dedup();
    }
    let source_order: BTreeMap<_, _> = spine.iter().enumerate().map(|(i, doc)| (doc.clone(), i)).collect();
    let mut docs: Vec<_> = spine.iter().cloned().chain(
        opf.html.into_iter().filter(|doc| !source_order.contains_key(doc))
    ).collect();
    // Retain the original duplicate-note resolution order for text-only import.
    if !with_art { docs.sort_unstable(); }
    if docs.len() > MAX_DOCS { return Err(issue("EPUB 文本章节超过上限")); }

    let mut parsed = BTreeMap::new();
    let mut definitions = BTreeMap::new();
    let live: BTreeSet<_> = spine.iter().map(String::as_str).collect();
    for doc in docs {
        // Old vendor archives can have dangling manifest records. Skip missing
        // documents only; any bounds/decompression error must stop import.
        if !archive.file_names().any(|name| name == doc) { continue; }
        let bytes = read_entry(&mut archive, &doc, &mut input_size)?;
        if let (Some(art), Some(index)) = (art.as_mut(), source_order.get(&doc)) {
            art.document(&mut archive, *index, &doc, &bytes)?;
        }
        let mut document = xhtml_blocks(&bytes, &doc, review.as_deref_mut());
        definitions.append(&mut document.notes);
        if live.contains(doc.as_str()) { parsed.insert(doc, document); }
    }
    let mut book = Book::new(opf.meta);
    let mut normalized_size = 0u64;
    for doc in spine {
        let Some(parsed) = parsed.remove(&doc) else { continue; };
        let fallback_title = parsed.title.clone();
        let blocks = materialize(parsed, &definitions, &mut normalized_size, book.chapters.len(), review.as_deref_mut())?;
        if blocks.is_empty() { continue; }
        let index = book.chapters.len();
        let title = blocks.iter().find_map(|b| match b.kind {
            BlockKind::Heading { .. } => Some(b.text.clone()),
            _ => None,
        }).or(fallback_title).unwrap_or_else(|| format!("章节{}", index + 1));
        let mut chapter = Chapter::new(format!("ch{index:03}"), title);
        chapter.blocks = blocks;
        book.push(chapter);
    }
    if book.chapters.is_empty() { book.push(Chapter::new("ch000", "正文")); }
    let collected = art.map(|art| art.finish(&mut archive)).transpose()?;
    Ok((book, collected))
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
    fn normalizes_exact_resident_bytes_without_reopening_input_and_retains_limits() {
        let p = std::env::temp_dir().join(format!("abf-resident-epub-{}.epub", std::process::id()));
        build_epub_with(&p, r#"<body><h1>Selected input</h1>
          <p>Readable <span>resident snapshot</span>.</p>
          <img src="https://example.invalid/never-fetched.png"/>
          <a href="file:///does-not-exist.xhtml">An ordinary link</a>
        </body>"#);
        let file = normalize_epub(&p).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        let resident = normalize_epub_bytes(&bytes, &p).unwrap();
        assert_eq!(file.meta.title, resident.meta.title);
        assert_eq!(file.meta.author, resident.meta.author);
        assert_eq!(file.chapters.len(), resident.chapters.len());
        for (file, resident) in file.chapters.iter().zip(&resident.chapters) {
            assert_eq!(file.title, resident.title);
            assert_eq!(file.blocks.len(), resident.blocks.len());
            for (file, resident) in file.blocks.iter().zip(&resident.blocks) {
                assert_eq!(file.kind, resident.kind);
                assert_eq!(file.text, resident.text);
            }
        }
        assert!(resident.chapters.iter().flat_map(|ch| &ch.blocks)
            .any(|block| block.text == "Readable resident snapshot."));
        assert!(normalize_epub_bytes(&bytes[..bytes.len() / 2], &p).is_err());

        let huge = format!("<body><p>{}</p></body>", "x".repeat(MAX_MEMBER_BYTES as usize));
        build_epub_with(&p, &huge);
        let packed = std::fs::read(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert!(packed.len() < 64 * 1024); // tiny archive, over-limit inflated XHTML
        assert!(normalize_epub_bytes(&packed, &p).is_err());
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

    #[test]
    fn distinguishes_xhtml_formatting_whitespace_from_real_breaks_without_losing_notes() {
        let p = std::env::temp_dir().join(format!("abf-epub-real-breaks-{}.epub", std::process::id()));
        let body = r##"<body xmlns:x="urn:foreign" xmlns:h="http://www.w3.org/1999/xhtml">
          <h1>Exact source heading</h1>
          <p>
            Alpha
            <em>beta</em> and <span>New&#160;York</span>
            &#x2009;Air<x:br/> continues <a role="doc-noteref" href="#note">[7]</a>
            calmly.
          </p>
          <p>First half<br/>Second
            <em>half</em><h:br></h:br>Third&#160;half</p>
          <aside role="doc-footnote" id="note">
            <p>Note&#160;detail<br/>still attached.</p>
          </aside>
        </body>"##;
        build_epub_with(&p, body);
        let bytes = std::fs::read(&p).unwrap();
        let file = normalize_epub(&p).unwrap();
        let resident = normalize_epub_bytes(&bytes, &p).unwrap();
        assert_eq!(file, resident);
        assert_eq!(resident.chapters[0].title, "Exact source heading");
        let blocks = &resident.chapters[0].blocks;
        assert_eq!(blocks.iter().map(|b| b.kind).collect::<Vec<_>>(), [
            BlockKind::Heading { level: 1 }, BlockKind::Paragraph, BlockKind::Verse, BlockKind::Paragraph,
        ]);
        assert_eq!(blocks[1].text, "Alpha beta and New\u{a0}York \u{2009}Air continues [^1] calmly.");
        assert_eq!(blocks[2].text, "First half\nSecond half\nThird\u{a0}half");
        assert_eq!(blocks[3].text, "[^1]: Note\u{a0}detail still attached.");
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn imports_cross_spine_notes_twice_with_one_definition_and_opf_metadata() {
        let p = std::env::temp_dir().join(format!("abf_epub_notes_{}.epub", std::process::id()));
        let mut zip = zip::ZipWriter::new(File::create(&p).unwrap());
        let opts = SimpleFileOptions::default();
        let entries = [
            ("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="EPUB/content.opf"/></rootfiles></container>"#),
            ("EPUB/content.opf", r#"<package xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata>
                <dc:title>Import Study</dc:title><dc:creator>Local Author</dc:creator><dc:language>en-GB</dc:language>
                <dc:rights>Local Rights Statement</dc:rights><dc:publisher>Example Print</dc:publisher>
                <dc:identifier>urn:isbn:9780306406157</dc:identifier></metadata>
                <manifest><item id="read" href="text/read.xhtml" media-type="application/xhtml+xml"/>
                <item id="note" href="notes/notes.xhtml" media-type="application/xhtml+xml"/></manifest>
                <spine><itemref idref="read"/></spine></package>"#),
            ("EPUB/text/read.xhtml", r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Reading from XHTML</title></head><body>
                <p>First<a epub:type="noteref" href="../notes/notes.xhtml#note01"><sup>3</sup></a>
                and repeated<a role="doc-noteref" href="../notes/notes.xhtml#note01">*</a>.
                External<a epub:type="noteref" href="https://untrusted.invalid/#note01">!</a></p>
                <p>Ordinary [^1] marker, must not be reused.</p><h3 class="abf-footnotes-title">注释</h3></body></html>"#),
            ("EPUB/notes/notes.xhtml", r#"<html><body><aside role="doc-endnote" id="note01">
                <span class="abf-footnote-num">[3]</span><p>Original note &amp; citation.</p>
                <a role="doc-backlink" href="../text/read.xhtml">↩ return</a></aside></body></html>"#),
        ];
        for (name, bytes) in entries { zip.start_file(name, opts).unwrap(); zip.write_all(bytes.as_bytes()).unwrap(); }
        zip.finish().unwrap();
        let book = normalize_epub(&p).unwrap();
        assert_eq!(book.meta.language.as_deref(), Some("en-GB"));
        assert_eq!(book.meta.rights.as_deref(), Some("Local Rights Statement"));
        assert_eq!(book.meta.publisher.as_deref(), Some("Example Print"));
        assert_eq!(book.meta.isbn.as_deref(), Some("9780306406157"));
        assert_eq!(book.chapters.len(), 1);
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks.iter().filter(|b| b.text.starts_with("[^2]")).count(), 1);
        assert_eq!(book.chapters[0].title, "Reading from XHTML");
        assert_eq!(blocks[0].text.matches("[^2]").count(), 2);
        assert!(blocks[0].text.contains("External!"));
        assert!(!blocks.iter().any(|b| b.text == "注释"));
        assert_eq!(blocks.last().unwrap().text, "[^2]: Original note & citation.");
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn imports_explicit_native_quotes_without_promoting_foreign_or_mixed_markup() {
        let p = std::env::temp_dir().join(format!("abf-quote-roundtrip-{}.epub", std::process::id()));
        let body = r##"<body xmlns:x="urn:foreign">
          <h1>Quotes</h1><p>Ordinary before.</p>
          <blockquote>Flat <em>quoted</em>&#160;flow<a role="doc-noteref" href="#n">1</a>.</blockquote>
          <blockquote>
            <p>First quoted paragraph.</p>
            <p>Second <b>quoted</b> paragraph.</p>
          </blockquote>
          <x:blockquote><p>Foreign stays ordinary.</p></x:blockquote>
          <blockquote>Unsupported mixture<p>Existing body stays ordinary.</p></blockquote>
          <p class="quote-label">Class names stay ordinary.</p>
          <p>Ordinary after.</p>
          <aside role="doc-footnote" id="n">Quote note.</aside>
        </body>"##;
        build_epub_with(&p, body);
        let bytes = std::fs::read(&p).unwrap();
        let output = normalize_epub_bytes(&bytes, &p).unwrap();
        let blocks = &output.chapters[0].blocks;
        assert_eq!(blocks.iter().map(|b| (b.kind, b.text.as_str())).collect::<Vec<_>>(), [
            (BlockKind::Heading { level: 1 }, "Quotes"),
            (BlockKind::Paragraph, "Ordinary before."),
            (BlockKind::Quote, "Flat quoted\u{a0}flow[^1]."),
            (BlockKind::Quote, "First quoted paragraph."),
            (BlockKind::Quote, "Second quoted paragraph."),
            (BlockKind::Paragraph, "Foreign stays ordinary."),
            (BlockKind::Paragraph, "Existing body stays ordinary."),
            (BlockKind::Paragraph, "Class names stay ordinary."),
            (BlockKind::Paragraph, "Ordinary after."),
            (BlockKind::Paragraph, "[^1]: Quote note."),
        ]);
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn imports_marked_grouped_endnotes_by_exact_member_and_id_only() {
        let p = std::env::temp_dir().join(format!("abf-grouped-import-{}.epub", std::process::id()));
        let mut zip = zip::ZipWriter::new(File::create(&p).unwrap());
        let opts = SimpleFileOptions::default();
        let entries = [
            ("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#),
            ("OPS/book.opf", r#"<package xmlns="http://www.idpf.org/2007/opf"><metadata/>
                <manifest><item id="read" href="read.xhtml" media-type="application/xhtml+xml"/>
                <item id="a" href="notes/a.xhtml" media-type="application/xhtml+xml"/>
                <item id="b" href="notes/b.xhtml" media-type="application/xhtml+xml"/></manifest>
                <spine><itemref idref="read"/><itemref idref="a"/><itemref idref="b"/></spine></package>"#),
            ("OPS/read.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Read</title></head><body>
                <p>First<a role="doc-noteref" href="notes/a.xhtml#same">1</a>
                Again<a role="doc-noteref" href="notes/a.xhtml#%73ame">2</a>
                Other document<a role="doc-noteref" href="notes/b.xhtml#same">3</a>
                Foreign element<a role="doc-noteref" href="notes/a.xhtml#foreign">4</a>
                Outside group<a role="doc-noteref" href="notes/a.xhtml#outside">5</a>
                Foreign type<a role="doc-noteref" href="notes/a.xhtml#wrong">6</a>
                Foreign ID<a role="doc-noteref" href="notes/a.xhtml#misidentified">7</a>.</p></body></html>"#),
            ("OPS/notes/a.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"
                xmlns:epub="http://www.idpf.org/2007/ops" xmlns:x="urn:foreign"><body>
                <section epub:type="endnotes"><section><aside id="same">
                    <span class="abf-footnote-num">[9]</span>Original A &amp; detail.
                    <a role="doc-backlink" href="../read.xhtml#ref">Return label omitted</a>
                </aside></section>
                <x:aside id="foreign">Do not extract foreign note</x:aside>
                <aside x:id="misidentified">Do not use foreign ID</aside>
                </section>
                <aside id="outside">Do not infer unmarked note</aside>
                <section x:type="endnotes"><aside id="wrong">Do not infer a foreign group</aside></section>
                </body></html>"#),
            ("OPS/notes/b.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>
                <div role="doc-endnotes"><ol><li xml:id="same">Independent B note.</li></ol></div>
                </body></html>"#),
        ];
        for (name, body) in entries {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let bytes = std::fs::read(&p).unwrap();
        let book = normalize_epub_bytes(&bytes, &p).unwrap();
        assert_eq!(book.chapters.len(), 1);
        let blocks = &book.chapters[0].blocks;
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].text, "First[^1] Again[^1] Other document[^2] Foreign element4 Outside group5 Foreign type6 Foreign ID7.");
        assert_eq!(blocks[1].text, "[^1]: Original A & detail.");
        assert_eq!(blocks[2].text, "[^2]: Independent B note.");
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn holds_ambiguous_epub_note_ids_without_rebinding_literal_labels() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default();
        let entries = [
            ("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#),
            ("OPS/book.opf", r#"<package><metadata/><manifest>
                <item id="read" href="reading.xhtml" media-type="application/xhtml+xml"/>
                <item id="n" href="notes.xhtml" media-type="application/xhtml+xml"/>
                <item id="o" href="other.xhtml" media-type="application/xhtml+xml"/>
                </manifest><spine><itemref idref="read"/></spine></package>"#),
            ("OPS/reading.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:x="urn:unrelated"><head><title>Read</title></head><body>
                <p>Double<a role="doc-noteref" href="notes.xhtml#dupe"><sup>甲</sup></a>
                Ordinary<a role="doc-noteref" href="notes.xhtml#ordinary">‡</a>
                Other<a role="doc-noteref" href="other.xhtml#dupe">O</a>
                Exact<a role="doc-noteref" href="notes.xhtml#stable">*</a>
                Again<a role="doc-noteref" href="notes.xhtml#sta%62le">R</a>
                Foreign ID<a role="doc-noteref" href="notes.xhtml#imposter">X</a>.</p>
                <p>Repeat<a role="doc-noteref" href="notes.xhtml#du%70e">乙</a>
                Missing<a role="doc-noteref" href="notes.xhtml#never">M</a>
                Foreign href<a role="doc-noteref" x:href="notes.xhtml#dupe">F</a>
                Foreign type<a x:type="noteref" href="notes.xhtml#dupe">T</a>.</p></body></html>"#),
            ("OPS/notes.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:x="urn:unrelated"><body>
                <aside role="doc-footnote" id="dupe">First conflicting body</aside>
                <aside role="doc-footnote" xml:id="dupe">Second conflicting body</aside>
                <span id="ordinary"/>
                <aside role="doc-footnote" id="ordinary">Ordinary element overlap</aside>
                <span x:id="stable"/>
                <aside role="doc-footnote" xml:id="stable">Stable note.</aside>
                <aside role="doc-footnote" x:id="imposter">Not an XML ID.</aside>
                <span id="imposter"/>
                </body></html>"#),
            ("OPS/other.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>
                <aside role="doc-footnote" id="dupe">Other member note.</aside></body></html>"#),
        ];
        for (name, body) in entries {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let book = normalize_epub_bytes(&bytes, Path::new("conflicting notes.epub")).unwrap();
        let texts: Vec<_> = book.chapters[0].blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, [
            "Double甲 Ordinary‡ Other[^1] Exact[^2] Again[^2] Foreign IDX.",
            "Repeat乙 MissingM Foreign hrefF Foreign typeT.",
            "[^1]: Other member note.",
            "[^2]: Stable note.",
        ]);

        let p = std::env::temp_dir().join(format!("abf-duplicate-note-review-{}.epub", std::process::id()));
        std::fs::write(&p, &bytes).unwrap();
        let (reviewed_book, report) = normalize_epub_with_note_review_from_file(File::open(&p).unwrap(), Path::new("conflicting notes.epub")).unwrap();
        assert_eq!(book, reviewed_book);
        assert_eq!(report, EpubDuplicateNoteReview {
            literal_fallbacks: 3,
            locations: vec![
                EpubDuplicateNoteLocation { chapter_index: 0, block_index: 0, references: 2 },
                EpubDuplicateNoteLocation { chapter_index: 0, block_index: 1, references: 1 },
            ],
            locations_truncated: false,
            unassessed_note_members: 0,
        });
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn limits_duplicate_note_locations_without_capping_the_exact_total() {
        let mut audit = DuplicateNoteAudit::default();
        for block in 0..40 { audit.record(0, block, 2); }
        assert_eq!(audit.report.literal_fallbacks, 80);
        assert_eq!(audit.report.locations.len(), MAX_EPUB_NOTE_REVIEW_LOCATIONS);
        assert_eq!(audit.report.locations.last().unwrap().block_index, MAX_EPUB_NOTE_REVIEW_LOCATIONS - 1);
        assert!(audit.report.locations_truncated);
    }

    #[test]
    fn restricts_entry_paths_and_expanded_size() {
        assert_eq!(resolve_member("EPUB/text", "../Text%20Notes/n.xhtml").as_deref(), Some("EPUB/Text Notes/n.xhtml"));
        for path in ["../../outside.xhtml", "/absolute.xhtml", "file:///C:/private", "x%2Fy", "a\\b", "%2e%2e/%2e%2e/x"] {
            assert!(resolve_member("EPUB", path).is_none(), "{path}");
        }
        let p = std::env::temp_dir().join(format!("abf_epub_expansion_{}.epub", std::process::id()));
        let mut zip = zip::ZipWriter::new(File::create(&p).unwrap());
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("big.xhtml", opts).unwrap();
        zip.write_all(&vec![b'x'; MAX_MEMBER_BYTES as usize + 1]).unwrap();
        zip.finish().unwrap();
        let mut zip = ZipArchive::new(File::open(&p).unwrap()).unwrap();
        let mut used = 0;
        let failure = read_entry(&mut zip, "big.xhtml", &mut used).unwrap_err();
        assert!(failure.to_string().contains("EPUB 解压文本超过上限"));
        assert_eq!(used, 0);
        drop(zip);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn preserves_authored_xhtml_breaks_and_typographic_spaces() {
        let p = std::env::temp_dir().join(format!("abf_flow_{}.epub", std::process::id()));
        build_epub_with(&p, concat!(
            "<h1>Flow</h1><p>  &#160;Alpha\r\n   <a href=\"#x\">beta</a> &amp; ",
            "gamma <br/> \n delta<h:br xmlns:h=\"http://www.w3.org/1999/xhtml\"></h:br><br/> epsilon&#x2009; </p>",
            "<p>Left<f:br xmlns:f=\"urn:foreign\"/>right<sample xmlns=\"urn:foreign\"><br/></sample>end</p>",
            "<p xmlns=\"\">legacy<br/>break</p><p> <br/> </p>",
        ));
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
