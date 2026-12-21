//! Standalone exact-package observation. No filename fallback or spine/body read.
use super::{issue, resolve_member, MAX_ARCHIVE_BYTES, MAX_ENTRIES};
use crate::IngestError;
use quick_xml::{events::{BytesStart, Event}, name::ResolveResult, NsReader};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const OCF: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:container";
const OPF: &[u8] = b"http://www.idpf.org/2007/opf";
const DC: &[u8] = b"http://purl.org/dc/elements/1.1/";
const XML: &[u8] = b"http://www.w3.org/XML/1998/namespace";
const MAX_CONTAINER: usize = 128 * 1024;
const MAX_OPF: usize = 1024 * 1024;
const MAX_FIELD: usize = 4096;

type Result<T> = std::result::Result<T, IngestError>;
type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

#[derive(Debug, Default, PartialEq, Eq)]
pub enum ObservedEpubField {
    #[default]
    Missing,
    Unique(String),
    Ambiguous,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ObservedEpubMetadata {
    pub title: ObservedEpubField,
    pub language: ObservedEpubField,
}

fn bytes_u16(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as usize
}
fn bytes_u32(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize
}

pub(super) fn check_directory(bytes: &[u8], archive: &Archive<'_>) -> Result<()> {
    // zip's filename index coalesces duplicates. Count physical records, then
    // compare with its usable map. Restrict this observer to ordinary non-ZIP64,
    // single-disk directories; packages here are at most 128 MiB.
    let fail = || issue("unsupported or ambiguous EPUB ZIP directory");
    let mut cursor = usize::try_from(archive.central_directory_start()).map_err(|_| fail())?;
    let directory = cursor;
    let mut count = 0usize;
    while bytes.get(cursor..cursor.saturating_add(4)) == Some(b"PK\x01\x02") {
        let header = bytes.get(cursor..cursor.saturating_add(46)).ok_or_else(fail)?;
        let span = 46 + bytes_u16(header, 28) + bytes_u16(header, 30) + bytes_u16(header, 32);
        if bytes_u16(header, 34) != 0 || bytes.get(cursor..cursor.saturating_add(span)).is_none() {
            return Err(fail());
        }
        count += 1;
        if count > MAX_ENTRIES { return Err(fail()); }
        cursor += span;
    }
    let end = bytes.get(cursor..cursor.saturating_add(22)).ok_or_else(fail)?;
    if &end[..4] != b"PK\x05\x06" || bytes_u16(end, 4) != 0 || bytes_u16(end, 6) != 0
        || count != bytes_u16(end, 8) || count != bytes_u16(end, 10) || count != archive.len()
        || bytes_u32(end, 12) != cursor - directory || bytes_u32(end, 16) != directory
        || bytes.len() != cursor + 22 + bytes_u16(end, 20) {
        return Err(fail());
    }
    Ok(())
}

fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

fn xml_member(archive: &mut Archive<'_>, name: &str, limit: usize) -> Result<String> {
    let fail = || issue("invalid or oversized EPUB metadata XML member");
    let mut entry = archive.by_name(name).map_err(|_| fail())?;
    if !entry.is_file() || entry.is_symlink() || !(1..=limit as u64).contains(&entry.size()) {
        return Err(fail());
    }
    let mut bytes = Vec::new();
    (&mut entry).take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|_| fail())?;
    if bytes.len() as u64 != entry.size() { return Err(fail()); }
    let file = String::from_utf8(bytes).map_err(|_| fail())?;
    if !file.chars().all(xml_char) { return Err(fail()); }
    // XML 1.0 literal line endings are normalized before entity expansion.
    Ok(file.replace("\r\n", "\n").replace('\r', "\n"))
}

fn bound(ns: &ResolveResult<'_>, expected: &[u8]) -> bool {
    matches!(ns, ResolveResult::Bound(name) if name.as_ref() == expected)
}

fn attr(r: &NsReader<&[u8]>, e: &BytesStart<'_>, wanted: &[u8]) -> Result<Option<String>> {
    let mut out = None;
    for attribute in e.attributes() {
        let attribute = attribute.map_err(|_| issue("invalid EPUB metadata XML attribute"))?;
        let (ns, name) = r.resolve_attribute(attribute.key);
        if bound(&ns, XML) && name.as_ref() == b"base" {
            return Err(issue("EPUB metadata observer does not follow xml:base"));
        }
        if matches!(ns, ResolveResult::Unbound) && name.as_ref() == wanted {
            let value = attribute.unescape_value().map_err(|_| issue("invalid EPUB metadata XML attribute"))?;
            if value.len() > MAX_FIELD || !value.chars().all(xml_char) {
                return Err(issue("EPUB metadata XML attribute outside bounds"));
            }
            out = Some(value.into_owned());
        }
    }
    Ok(out)
}

fn permitted_decl(d: &quick_xml::events::BytesDecl<'_>) -> bool {
    d.version().ok().as_deref() == Some(b"1.0")
        && d.encoding().is_none_or(|enc| enc.is_ok_and(|enc| enc.eq_ignore_ascii_case(b"UTF-8")))
}

fn rootfile(container: &str) -> Result<String> {
    let fail = || issue("invalid or ambiguous EPUB container rootfile");
    let mut r = NsReader::from_str(container);
    let mut depth = 0usize;
    let mut root = false;
    let mut rootfiles_seen = false;
    let mut rootfiles = false;
    let mut declaration = false;
    let mut path = None;
    loop {
        match r.read_event().map_err(|_| fail())? {
            event @ (Event::Start(_) | Event::Empty(_)) => {
                let start = matches!(&event, Event::Start(_));
                let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                let (ns, name) = r.resolve_element(e.name());
                let full_path = attr(&r, &e, b"full-path")?;
                if depth == 0 {
                    if !start || root || !bound(&ns, OCF) || name.as_ref() != b"container" { return Err(fail()); }
                    root = true;
                } else if depth == 1 && bound(&ns, OCF) && name.as_ref() == b"rootfiles" {
                    if !start || rootfiles_seen { return Err(fail()); }
                    rootfiles_seen = true;
                    rootfiles = true;
                } else if depth == 2 && rootfiles && bound(&ns, OCF) && name.as_ref() == b"rootfile" {
                    let selected = full_path.ok_or_else(fail)?;
                    if path.is_some() || attr(&r, &e, b"media-type")?.as_deref() != Some("application/oebps-package+xml")
                        || resolve_member("", &selected).as_deref() != Some(selected.as_str()) {
                        return Err(fail());
                    }
                    path = Some(selected);
                }
                depth += usize::from(start);
                if depth > 32 { return Err(fail()); }
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or_else(fail)?;
                if depth <= 1 { rootfiles = false; }
            }
            Event::Decl(d) if !declaration && !root && permitted_decl(&d) => declaration = true,
            Event::Decl(_) | Event::PI(_) | Event::DocType(_) => return Err(fail()),
            Event::Text(t) if depth == 0 && !t.as_ref().iter().all(u8::is_ascii_whitespace) => return Err(fail()),
            Event::CData(_) if depth == 0 => return Err(fail()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !root || depth != 0 { return Err(fail()); }
    path.ok_or_else(fail)
}

#[derive(Default)]
struct Field {
    count: usize,
    value: String,
}

impl Field {
    fn append(&mut self, text: &str) -> Result<()> {
        if self.value.len() + text.len() > MAX_FIELD || !text.chars().all(xml_char) {
            return Err(issue("EPUB metadata field outside scalar text bounds"));
        }
        self.value.push_str(text);
        Ok(())
    }
    fn observed(self) -> ObservedEpubField {
        match self.count {
            0 => ObservedEpubField::Missing,
            1 => {
                let text = self.value.trim_matches([' ', '\n', '\t', '\r']);
                if text.is_empty() { ObservedEpubField::Missing } else { ObservedEpubField::Unique(text.to_owned()) }
            }
            _ => ObservedEpubField::Ambiguous,
        }
    }
}

fn parse_metadata(xml: &str, inspect_isbn: bool) -> Result<(ObservedEpubMetadata, ObservedEpubField)> {
    let fail = || issue("invalid or ambiguous EPUB package metadata XML");
    let mut r = NsReader::from_str(xml);
    let mut depth = 0usize;
    let mut root = false;
    let mut metadata_seen = false;
    let mut in_metadata = false;
    let mut declaration = false;
    let mut active = None;
    let mut fields = [Field::default(), Field::default(), Field::default()];
    let mut isbn = ObservedEpubField::Missing;
    loop {
        match r.read_event().map_err(|_| fail())? {
            event @ (Event::Start(_) | Event::Empty(_)) => {
                let start = matches!(&event, Event::Start(_));
                let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                let (ns, name) = r.resolve_element(e.name());
                attr(&r, &e, b"")?; // validate attributes and refuse xml:base
                if active.is_some() { return Err(fail()); } // direct scalar text only
                if depth == 0 {
                    if !start || root || !bound(&ns, OPF) || name.as_ref() != b"package" { return Err(fail()); }
                    root = true;
                } else if depth == 1 && bound(&ns, OPF) && name.as_ref() == b"metadata" {
                    if metadata_seen { return Err(fail()); }
                    metadata_seen = true;
                    in_metadata = start;
                } else if depth == 2 && in_metadata && bound(&ns, DC) {
                    let index = match name.as_ref() {
                        b"title" => Some(0usize),
                        b"language" => Some(1usize),
                        b"identifier" if inspect_isbn => Some(2usize),
                        _ => None,
                    };
                    if let Some(index) = index {
                        let field = &mut fields[index];
                        field.count += 1;
                        field.value.clear();
                        if start { active = Some(index); }
                    }
                }
                depth += usize::from(start);
                if depth > 64 { return Err(fail()); }
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or_else(fail)?;
                if depth == 2 && active == Some(2) {
                    let text = fields[2].value.trim_matches([' ', '\n', '\r', '\t']);
                    const PREFIX: &str = "urn:isbn:";
                    if text.get(..PREFIX.len()).is_some_and(|p| p.eq_ignore_ascii_case(PREFIX)) {
                        isbn = match isbn {
                            ObservedEpubField::Missing => ObservedEpubField::Unique(text[PREFIX.len()..].to_owned()),
                            _ => ObservedEpubField::Ambiguous,
                        };
                    }
                }
                if depth <= 2 { active = None; }
                if depth <= 1 { in_metadata = false; }
            }
            Event::Text(t) => {
                if let Some(i) = active { fields[i].append(&t.unescape().map_err(|_| fail())?)?; }
                else if depth == 0 && !t.as_ref().iter().all(u8::is_ascii_whitespace) { return Err(fail()); }
            }
            Event::CData(t) => {
                if let Some(i) = active { fields[i].append(std::str::from_utf8(t.as_ref()).map_err(|_| fail())?)?; }
                else if depth == 0 { return Err(fail()); }
            }
            Event::Decl(d) if !declaration && !root && permitted_decl(&d) => declaration = true,
            Event::Decl(_) | Event::PI(_) | Event::DocType(_) => return Err(fail()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !root || !metadata_seen || depth != 0 { return Err(fail()); }
    let [title, language, _] = fields;
    Ok((ObservedEpubMetadata { title: title.observed(), language: language.observed() }, isbn))
}

/// Read only bounded container XML and OPF from the caller's exact EPUB bytes.
pub fn observe_epub_metadata(bytes: &[u8]) -> Result<ObservedEpubMetadata> {
    observe_fields(bytes, false).map(|(metadata, _)| metadata)
}

/// Only direct DC identifiers explicitly prefixed by urn:isbn: are observed.
/// Matching strings elsewhere, a primary UUID and bare identifiers are not inferred.
/// Two explicit declarations are ambiguous even if they happen to agree.
pub fn observe_epub_explicit_isbn(bytes: &[u8]) -> Result<ObservedEpubField> {
    observe_fields(bytes, true).map(|(_, isbn)| isbn)
}

fn observe_fields(bytes: &[u8], inspect_isbn: bool) -> Result<(ObservedEpubMetadata, ObservedEpubField)> {
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(issue("EPUB metadata observation exceeds archive byte budget"));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| issue("invalid EPUB ZIP archive"))?;
    check_directory(bytes, &archive)?;
    let path = rootfile(&xml_member(&mut archive, "META-INF/container.xml", MAX_CONTAINER)?)?;
    parse_metadata(&xml_member(&mut archive, &path, MAX_OPF)?, inspect_isbn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
<rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
    const OPF_OPEN: &str = r#"<p:package xmlns:p="http://www.idpf.org/2007/opf"
      xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:x="urn:foreign">"#;

    fn bytes(container: &str, opf: &str, extra: Option<&str>) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in [
            ("mimetype", "application/epub+zip"),
            ("META-INF/container.xml", container),
            ("OPS/book.opf", opf),
            // Deliberately not parsable XHTML. The observer must not read this.
            ("OPS/ignored.xhtml", "not XHTML; unreachable"),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        if let Some(extra) = extra {
            zip.start_file(extra, SimpleFileOptions::default()).unwrap();
            zip.write_all(opf.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    fn opf(metadata: &str) -> String {
        format!("{OPF_OPEN}<p:metadata>{metadata}</p:metadata></p:package>")
    }

    #[test]
    fn observes_only_exact_namespaced_direct_opf_fields_and_does_not_read_body() {
        let xml = opf(r#"<x:title>Foreign lookalike</x:title>
          <p:meta><dc:title>Nested lookalike</dc:title></p:meta>
          <dc:title>  Art &amp; <![CDATA[Science]]>  </dc:title><dc:language>en-GB</dc:language>"#);
        let actual = observe_epub_metadata(&bytes(CONTAINER, &xml, None)).unwrap();
        assert_eq!(actual.title, ObservedEpubField::Unique("Art & Science".into()));
        assert_eq!(actual.language, ObservedEpubField::Unique("en-GB".into()));

        let xml = opf("<dc:title>Same</dc:title><dc:title>Same</dc:title><dc:language/>");
        let actual = observe_epub_metadata(&bytes(CONTAINER, &xml, None)).unwrap();
        assert_eq!(actual.title, ObservedEpubField::Ambiguous);
        assert_eq!(actual.language, ObservedEpubField::Missing);

        let xml = opf("<x:title>Foreign</x:title><dc:identifier>urn:uuid:synthetic</dc:identifier>");
        let actual = observe_epub_metadata(&bytes(CONTAINER, &xml, None)).unwrap();
        assert_eq!(actual, ObservedEpubMetadata::default());
    }

    #[test]
    fn observes_only_explicit_namespaced_isbn_urns_and_preserves_ambiguity() {
        let inspect = |xml: &str| observe_epub_explicit_isbn(&bytes(CONTAINER, &opf(xml), None));
        let irrelevant = r#"<dc:identifier id="id">urn:uuid:edition</dc:identifier>
            <dc:identifier>9780306406157</dc:identifier>
            <x:identifier>urn:isbn:9780306406157</x:identifier>
            <p:meta><dc:identifier>urn:isbn:9780306406157</dc:identifier></p:meta>"#;
        assert_eq!(inspect(irrelevant).unwrap(), ObservedEpubField::Missing);
        assert_eq!(inspect(&format!("{irrelevant}<dc:identifier>  URN:isbn:0-306-40615-2  </dc:identifier>")).unwrap(),
            ObservedEpubField::Unique("0-306-40615-2".into()));
        assert_eq!(inspect("<dc:identifier>urn:isbn:</dc:identifier>").unwrap(),ObservedEpubField::Unique(String::new()));
        assert_eq!(inspect("<dc:identifier>urn:isbn:9780306406157</dc:identifier><dc:identifier>urn:isbn:9780306406157</dc:identifier>").unwrap(),
            ObservedEpubField::Ambiguous);
        assert!(inspect(&format!("<dc:identifier>urn:isbn:{}</dc:identifier>", "9".repeat(MAX_FIELD))).is_err());
        // The existing title/language observer does not start interpreting other fields.
        let old = opf("<dc:title>One</dc:title><dc:identifier><x:unexpected/></dc:identifier>");
        assert_eq!(observe_epub_metadata(&bytes(CONTAINER,&old,None)).unwrap().title,ObservedEpubField::Unique("One".into()));
    }

    #[test]
    fn refuses_unsafe_xml_wrong_root_ambiguous_directory_and_oversized_field() {
        let valid_opf = opf("<dc:title>Book</dc:title><dc:language>en</dc:language>");
        for container in [
            CONTAINER.replace("OPS/book.opf", "OPS/../OPS/book.opf"),
            CONTAINER.replace("urn:oasis:names:tc:opendocument:xmlns:container", "urn:foreign"),
            CONTAINER.replace("</rootfiles>", "<rootfile full-path='OPS/book.opf' media-type='application/oebps-package+xml'/></rootfiles>"),
            CONTAINER.replacen("<container", "<!DOCTYPE container SYSTEM 'https://example.invalid/dtd'><container", 1),
        ] {
            assert!(observe_epub_metadata(&bytes(&container, &valid_opf, None)).is_err());
        }
        for malformed in [
            valid_opf.replace("http://www.idpf.org/2007/opf", "urn:foreign"),
            valid_opf.replace("<p:metadata>", "<p:metadata xml:base='outside/'>"),
            valid_opf.replace("Book", "<p:meta/>"),
            opf(&format!("<dc:title>{}</dc:title>", "x".repeat(MAX_FIELD + 1))),
            format!("<!DOCTYPE package SYSTEM 'https://example.invalid/dtd'>{valid_opf}"),
        ] {
            assert!(observe_epub_metadata(&bytes(CONTAINER, &malformed, None)).is_err());
        }

        let mut duplicate = bytes(CONTAINER, &valid_opf, Some("OPS/dupe.opf"));
        // ZipWriter refuses duplicate names. Rename the second local/central
        // header name in an otherwise real package (neither is a CRC payload).
        let old = b"OPS/dupe.opf";
        let new = b"OPS/book.opf";
        let positions = duplicate.windows(old.len()).enumerate().filter_map(|(i, part)| (part == old).then_some(i)).collect::<Vec<_>>();
        assert_eq!(positions.len(), 2);
        for i in positions { duplicate[i..i + old.len()].copy_from_slice(new); }
        assert!(observe_epub_metadata(&duplicate).is_err());
    }
}
