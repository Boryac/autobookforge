//! Strict, non-resolving inspection of the AutoBookForge plaintext TMX subset.
use quick_xml::{events::{BytesStart, Event}, Reader};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_TMX_BYTES: usize = 16 * 1024 * 1024;
const MAX_SEGMENT_BYTES: usize = 64 * 1024;
const MAX_ALL_SEGMENT_BYTES: usize = 2 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug)]
pub struct PlainTmx {
    pub source_language: String,
    pub target_language: String,
    pub units: Vec<PlainTmxUnit>,
}

#[derive(Debug)]
pub struct PlainTmxUnit {
    pub id: String,
    pub revision: u64,
    pub digest: String,
    pub source: String,
    pub target: String,
}

fn next<'a>(r: &mut Reader<&'a [u8]>) -> Result<Event<'a>> {
    loop {
        match r.read_event().map_err(|_| "invalid TMX XML")? {
            Event::Text(t) if t.as_ref().iter().all(|&b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) => continue,
            event => return Ok(event),
        }
    }
}

fn attrs(e: &BytesStart<'_>, allowed: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for a in e.attributes() {
        let a = a.map_err(|_| "invalid TMX attribute")?;
        let name = std::str::from_utf8(a.key.as_ref()).map_err(|_| "invalid TMX attribute")?;
        if !allowed.contains(&name) || out.contains_key(name) {
            return Err("unexpected or duplicate TMX attribute");
        }
        let v = a.unescape_value().map_err(|_| "invalid TMX attribute value")?;
        if v.len() > 256 || v.chars().any(char::is_control) {
            return Err("TMX attribute value outside bounds");
        }
        out.insert(name.to_owned(), v.into_owned());
    }
    Ok(out)
}

fn start<'a>(r: &mut Reader<&'a [u8]>, tag: &[u8]) -> Result<BytesStart<'a>> {
    match next(r)? {
        Event::Start(e) if e.name().as_ref() == tag => Ok(e),
        _ => Err("unexpected TMX element; expected AutoBookForge plaintext format"),
    }
}

fn is_end(event: &Event<'_>, tag: &[u8]) -> bool {
    matches!(event, Event::End(e) if e.name().as_ref() == tag)
}

fn end(r: &mut Reader<&[u8]>, tag: &[u8]) -> Result<()> {
    if is_end(&next(r)?, tag) { Ok(()) } else { Err("unexpected TMX element end") }
}

fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

fn text(r: &mut Reader<&[u8]>, tag: &[u8], max: usize) -> Result<String> {
    // Preserve XML 1.0 line semantics: normalize literal CR only, not &#13;.
    let event = r.read_event().map_err(|_| "invalid TMX text")?;
    let Event::Text(raw) = event else { return Err("TMX requires plain nonempty text, not inline markup"); };
    let raw = std::str::from_utf8(raw.as_ref()).map_err(|_| "TMX text is not UTF-8")?;
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let value = quick_xml::escape::unescape(&normalized).map_err(|_| "unsupported TMX entity")?;
    if value.trim().is_empty() || value.len() > max || !value.chars().all(xml_char) {
        return Err("TMX text outside allowed bounds");
    }
    end(r, tag)?;
    Ok(value.into_owned())
}

fn language_shape(tag: &str) -> bool {
    let mut parts = tag.split('-');
    tag.len() <= 64
        && parts.next().is_some_and(|base| (2..=8).contains(&base.len()) && base.bytes().all(|b| b.is_ascii_alphabetic()))
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn segment(r: &mut Reader<&[u8]>) -> Result<(String, String)> {
    let mut a = attrs(&start(r, b"tuv")?, &["xml:lang"])?;
    let lang = a.remove("xml:lang").ok_or("missing TMX segment language")?;
    if !language_shape(&lang) { return Err("invalid TMX segment language"); }
    attrs(&start(r, b"seg")?, &[])?;
    let value = text(r, b"seg", MAX_SEGMENT_BYTES)?;
    end(r, b"tuv")?;
    Ok((lang, value))
}

fn property(r: &mut Reader<&[u8]>, name: &str) -> Result<String> {
    let a = attrs(&start(r, b"prop")?, &["type"])?;
    if a.get("type").map(String::as_str) != Some(name) { return Err("missing or unordered AutoBookForge TMX property"); }
    text(r, b"prop", 64)
}

pub fn read_plain_tmx(bytes: &[u8]) -> Result<PlainTmx> {
    if bytes.is_empty() || bytes.len() > MAX_TMX_BYTES {
        return Err("TMX input size outside bounds");
    }
    let data = std::str::from_utf8(bytes).map_err(|_| "TMX input must be UTF-8")?;
    let mut r = Reader::from_str(data);
    let mut first = next(&mut r)?;
    if let Event::Decl(decl) = first {
        if decl.version().ok().as_deref() != Some(b"1.0")
            || decl.encoding().is_some_and(|e| !e.is_ok_and(|e| e.eq_ignore_ascii_case(b"UTF-8"))) {
            return Err("unsupported TMX XML declaration");
        }
        first = next(&mut r)?;
    }
    let Event::Start(root) = first else { return Err("expected TMX root; DTDs, directives and external entities are not permitted"); };
    if root.name().as_ref() != b"tmx" || attrs(&root, &["version"])?.get("version").map(String::as_str) != Some("1.4") {
        return Err("expected TMX 1.4 root");
    }
    let Event::Empty(header) = next(&mut r)? else { return Err("expected AutoBookForge plaintext TMX header"); };
    let mut header_attrs = attrs(&header, &["creationtool", "creationtoolversion", "datatype", "segtype", "adminlang", "srclang", "o-tmf"])?;
    if header.name().as_ref() != b"header"
        || [("creationtool", "AutoBookForge"), ("o-tmf", "AutoBookForge"), ("datatype", "plaintext"), ("segtype", "paragraph")]
            .into_iter().any(|(k,v)| header_attrs.get(k).map(String::as_str) != Some(v)) {
        return Err("expected AutoBookForge plaintext TMX header");
    }
    let source_language = header_attrs.remove("srclang").ok_or("missing TMX source language")?;
    attrs(&start(&mut r, b"body")?, &[])?;
    let mut seen = BTreeSet::new();
    let mut units = Vec::new();
    let mut target_language = None;
    let mut total = 0;
    loop {
        let event = next(&mut r)?;
        if is_end(&event, b"body") { break; }
        let Event::Start(e) = event else { return Err("expected bounded TMX translation unit"); };
        if e.name().as_ref() != b"tu" || units.len() >= 256 { return Err("unexpected or excessive TMX translation unit"); }
        let id = attrs(&e, &["tuid"])?.remove("tuid").ok_or("missing TMX unit ID")?;
        if id.trim().is_empty() || !seen.insert(id.clone()) { return Err("blank or duplicate TMX unit ID"); }
        let revision = property(&mut r, "x-abf-source-revision")?.parse().map_err(|_| "invalid TMX revision")?;
        let digest = property(&mut r, "x-abf-source-blake3")?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')) {
            return Err("invalid TMX source digest");
        }
        let (src_lang, source) = segment(&mut r)?;
        let (trg_lang, target) = segment(&mut r)?;
        if !src_lang.eq_ignore_ascii_case(&source_language) || trg_lang.eq_ignore_ascii_case(&source_language)
            || target_language.as_ref().is_some_and(|prior: &String| !prior.eq_ignore_ascii_case(&trg_lang)) {
            return Err("TMX offers exactly one distinct language pair");
        }
        target_language.get_or_insert(trg_lang);
        total += source.len() + target.len();
        if total > MAX_ALL_SEGMENT_BYTES { return Err("TMX aggregate segment text exceeds bounds"); }
        end(&mut r, b"tu")?;
        units.push(PlainTmxUnit { id, revision, digest, source, target });
    }
    end(&mut r, b"tmx")?;
    if !matches!(next(&mut r)?, Event::Eof) { return Err("trailing TMX payload"); }
    Ok(PlainTmx { source_language, target_language: target_language.ok_or("empty TMX body")?, units })
}