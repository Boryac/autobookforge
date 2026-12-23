//! Checks the physical EPUB package, not contrast, end-user reading order or compliance.
use super::{
    decode_uri, issue, opf_path_from_container, parent_dir, read_entry, resolve_member,
    MAX_ARCHIVE_BYTES, MAX_DOCS, MAX_ENTRIES,
};
use crate::IngestError;
use quick_xml::{events::{BytesStart, Event}, name::ResolveResult, NsReader};
use serde::Serialize;
use std::{collections::{BTreeMap, BTreeSet}, fs::File, path::Path};
use zip::ZipArchive;

const OPF: &[u8] = b"http://www.idpf.org/2007/opf";
const XHTML: &[u8] = b"http://www.w3.org/1999/xhtml";
const EPUB: &[u8] = b"http://www.idpf.org/2007/ops";
const XML: &[u8] = b"http://www.w3.org/XML/1998/namespace";
const DC: &[u8] = b"http://purl.org/dc/elements/1.1/";
const MAX_FINDINGS: usize = 96;
const MAX_ANCHOR_BYTES: usize = 4 * 1024 * 1024;
const MAX_LINKS: usize = 8192;

#[derive(Debug, Default, Serialize)]
pub struct EpubPackageAudit {
    pub schema_version: u8,
    pub scope: &'static str,
    pub publication_approved: bool,
    pub spine_documents: usize,
    pub documents_with_language: usize,
    pub scoped_language_declarations: usize,
    pub scoped_language_conflict_advisories: usize,
    pub package_language_present: bool,
    pub documents_with_title: usize,
    pub native_headings_checked: usize,
    pub heading_level_jump_advisories: usize,
    pub duplicate_main_advisories: usize,
    pub native_tables_checked: usize,
    pub native_tables_without_header_advisories: usize,
    pub table_cells_with_headers_checked: usize,
    pub table_header_reference_advisories: usize,
    pub image_alt_text_present: usize,
    pub image_alt_empty_decorative: usize,
    pub image_alt_empty_needs_review: usize,
    pub image_alt_missing: usize,
    pub explicitly_hidden_images: usize,
    /// Observations of visible XHTML img src declarations in checked spine members.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_sources: Option<EpubImageSourceAudit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raster_envelopes: Option<EpubRasterEnvelopeAudit>,
    pub toc_links_checked: usize,
    pub landmark_targets_checked: usize,
    pub valid_bodymatter_targets: usize,
    pub broken_targets: usize,
    /// Absent when this EPUB declares no page list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_list: Option<EpubPageListAudit>,
    pub noterefs_checked: usize,
    pub noterefs_resolved_to_notes: usize,
    pub noteref_target_advisories: usize,
    pub note_backlinks_checked: usize,
    pub note_backlinks_reciprocal: usize,
    pub note_backlink_advisories: usize,
    pub findings_total: usize,
    pub findings: Vec<PackageAuditFinding>,
}

#[derive(Debug, Default, Serialize)]
pub struct EpubRasterEnvelopeAudit {
    pub scope: &'static str,
    pub pixel_decode_performed: bool,
    pub unique_members_considered: usize,
    pub supported_envelopes: usize,
    pub malformed_or_unreadable: usize,
    pub unassessed_budget_members: usize,
    pub unsupported_format_occurrences: usize,
    pub repeated_observed_member_occurrences: usize,
    pub unassessed_after_member_limit_occurrences: usize,
    pub findings: Vec<PackageAuditFinding>,
}

#[derive(Default)]
struct RasterObservationPlan {
    seen: BTreeSet<String>,
    selected: Vec<(String, &'static str, usize, usize)>,
    over_limit: usize,
    unsupported: usize,
    repeated: usize,
}

impl RasterObservationPlan {
    fn select(&mut self, name: String, spine: usize, occurrence: usize) {
        let media = match name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).as_deref() {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            _ => { self.unsupported += 1; return; }
        };
        if self.seen.contains(&name) { self.repeated += 1; return; }
        if self.selected.len() >= 16 {
            self.over_limit += 1;
            return;
        }
        self.seen.insert(name.clone());
        self.selected.push((name, media, spine, occurrence));
    }

    fn inspect<R: std::io::Read + std::io::Seek>(self, archive: &mut ZipArchive<R>) -> EpubRasterEnvelopeAudit {
        use std::io::Read;
        let mut remaining = 32 * 1024 * 1024u64;
        let mut report = EpubRasterEnvelopeAudit {
            scope: "Bounded PNG/JPEG structures only, for PNG/JPEG-named visible simple XHTML image references that resolve to archive members. No pixels, alt quality, device compatibility, or conformance assessed. Remote and alternative sources are not opened.",
            pixel_decode_performed: false,
            unique_members_considered:self.selected.len(), unassessed_after_member_limit_occurrences:self.over_limit,
            unsupported_format_occurrences:self.unsupported, repeated_observed_member_occurrences:self.repeated,
            ..Default::default()
        };
        for (name, media, spine, occurrence) in self.selected {
            let valid = match archive.by_name(&name) {
                Ok(mut entry) if entry.is_file() => {
                    let length = entry.size();
                    if length > 8 * 1024 * 1024 || length > remaining {
                        report.unassessed_budget_members += 1;
                        report.findings.push(PackageAuditFinding {code:"raster_envelope_budget_unassessed", spine_index:Some(spine), occurrence:Some(occurrence)});
                        continue;
                    }
                    remaining -= length;
                    if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
                        false
                    } else {
                        let mut bytes = Vec::with_capacity(length as usize);
                        (&mut entry).take(length + 1).read_to_end(&mut bytes).is_ok()
                            && bytes.len() as u64 == length && super::art::recognize_raster_envelope(media,&bytes)
                    }
                }
                _ => false,
            };
            if valid { report.supported_envelopes += 1; }
            else {
                report.malformed_or_unreadable += 1;
                report.findings.push(PackageAuditFinding {code:"raster_envelope_malformed_or_unreadable_review", spine_index:Some(spine), occurrence:Some(occurrence)});
            }
        }
        report
    }
}

#[derive(Debug, Default, Serialize)]
pub struct EpubPageListAudit {
    pub links_checked: usize,
    /// Explicit XHTML markers not declared hidden; not physical page equivalence.
    pub links_to_explicit_pagebreaks: usize,
    pub target_advisories: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct EpubImageSourceAudit {
    pub declarations_checked: usize,
    /// ZIP central-directory membership only; the bytes were not opened.
    pub local_members_present: usize,
    pub local_members_missing: usize,
    pub source_missing_or_empty: usize,
    /// No conclusion on remote, data, srcset-only, or non-simple URI references.
    pub unassessed: usize,
    pub findings: Vec<PackageAuditFinding>,
}

impl EpubImageSourceAudit {
    fn observe(
        &mut self, src: Option<String>, has_srcset: bool, origin: &str, exists: &impl Fn(&str) -> bool,
        spine_index: usize, occurrence: usize, rasters: Option<&mut RasterObservationPlan>,
    ) {
        self.declarations_checked += 1;
        let source = src.as_deref().map(str::trim_ascii).filter(|s| !s.is_empty());
        let code = if let Some(src) = source {
            let member = (src.len() <= 4096).then(|| resolve_member(parent_dir(origin), src)).flatten();
            match member {
                Some(path) if exists(&path) => {
                    self.local_members_present += 1;
                    if let Some(plan) = rasters { plan.select(path, spine_index, occurrence); }
                    None
                }
                Some(_) => { self.local_members_missing += 1; Some("image_local_src_not_in_package_review") }
                None => { self.unassessed += 1; None }
            }
        } else if has_srcset {
            self.unassessed += 1;
            None
        } else {
            self.source_missing_or_empty += 1;
            Some("image_src_missing_or_empty_review")
        };
        if let Some(code) = code.filter(|_| self.findings.len() < MAX_FINDINGS) {
            self.findings.push(PackageAuditFinding { code, spine_index: Some(spine_index), occurrence: Some(occurrence) });
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PackageAuditFinding {
    code: &'static str,
    /// Zero-based index in the OPF spine, not a manuscript or filesystem path.
    spine_index: Option<usize>,
    /// Zero-based position within this kind of observation, where applicable.
    occurrence: Option<usize>,
}

impl EpubPackageAudit {
    fn add(&mut self, code: &'static str, spine_index: Option<usize>, occurrence: Option<usize>) {
        self.findings_total += 1;
        if self.findings.len() < MAX_FINDINGS {
            self.findings.push(PackageAuditFinding { code, spine_index, occurrence });
        }
    }
}

fn bound(r: ResolveResult<'_>, ns: &[u8]) -> bool {
    matches!(r, ResolveResult::Bound(name) if name.as_ref() == ns)
}

fn attr(r: &NsReader<&[u8]>, e: &BytesStart, ns: Option<&[u8]>, name: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        let (kind, local) = r.resolve_attribute(a.key);
        let same = match ns { Some(ns) => bound(kind, ns), None => matches!(kind, ResolveResult::Unbound) };
        if same && local.as_ref() == name {
            let raw = std::str::from_utf8(&a.value).ok()?;
            return quick_xml::escape::unescape(raw).ok().map(|s| s.into_owned());
        }
    }
    None
}

const MAX_LANGUAGE_BYTES: usize = 64;

fn lang_shape(s: &str) -> bool {
    if s.len() > MAX_LANGUAGE_BYTES { return false; }
    let mut parts = s.trim().split('-');
    let first = parts.next().unwrap_or_default();
    (2..=8).contains(&first.len()) && first.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn append_package_language(value: &mut String, valid: &mut bool, chunk: Option<&str>) {
    if !*valid { return; }
    match chunk {
        Some(chunk) if chunk.len() <= MAX_LANGUAGE_BYTES - value.len() => value.push_str(chunk),
        _ => *valid = false,
    }
}

fn tokens(s: Option<String>, token: &str) -> bool {
    s.is_some_and(|s| s.split_ascii_whitespace().any(|w| w == token))
}

fn check_xml_entry(bytes: &[u8]) -> Result<(), IngestError> {
    // Walk the whole container XML before using the legacy small rootfile selector.
    let mut r = quick_xml::Reader::from_reader(bytes);
    loop {
        match r.read_event() {
            Ok(Event::DocType(_)) => return Err(issue("EPUB package audit refuses DTD declarations")),
            Ok(Event::Eof) => return Ok(()),
            Err(_) => return Err(issue("invalid EPUB package XML")),
            _ => {}
        }
    }
}

struct Package {
    nav: Option<String>,
    spine: Vec<String>,
    language_present: bool,
}

fn parse_pkg(bytes: &[u8], dir: &str) -> Result<Package, IngestError> {
    let mut reader = NsReader::from_reader(bytes);
    let mut depth = 0usize;
    let mut root = false;
    let mut manifest = false;
    let mut spine = false;
    let mut metadata = false;
    let mut language: Option<(String, bool)> = None;
    let mut language_present = false;
    let mut ids = BTreeMap::new();
    let mut reading = Vec::new();
    let mut nav = None;
    loop {
        match reader.read_event() {
            Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                let start = matches!(&event, Event::Start(_));
                let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                let (namespace, name) = reader.resolve_element(e.name());
                if attr(&reader, &e, Some(XML), b"base").is_some() { return Err(issue("EPUB audit does not follow xml:base")); }
                if depth >= 3 {
                    if let Some((_, valid)) = &mut language { *valid = false; }
                }
                if depth == 0 {
                    if root || !bound(namespace, OPF) || name.as_ref() != b"package" { return Err(issue("invalid OPF root")); }
                    root = true;
                } else if depth == 1 && start && bound(namespace.clone(), OPF) {
                    manifest = name.as_ref() == b"manifest";
                    spine = name.as_ref() == b"spine";
                    metadata = name.as_ref() == b"metadata";
                } else if depth == 2 {
                    if metadata && start && bound(namespace.clone(), DC) && name.as_ref() == b"language" {
                        language = Some((String::with_capacity(MAX_LANGUAGE_BYTES), true));
                    }
                    if manifest && bound(namespace.clone(), OPF) && name.as_ref() == b"item" {
                        let id = attr(&reader, &e, None, b"id").ok_or_else(|| issue("missing OPF item ID"))?;
                        let href = attr(&reader, &e, None, b"href").ok_or_else(|| issue("missing OPF item href"))?;
                        if id.is_empty() || id.len() > 256 || ids.len() >= MAX_ENTRIES {
                            return Err(issue("invalid or excessive OPF manifest count"));
                        }
                        let is_xhtml = attr(&reader, &e, None, b"media-type").as_deref() == Some("application/xhtml+xml");
                        let member = is_xhtml.then(|| resolve_member(dir, &href)).flatten();
                        if tokens(attr(&reader, &e, None, b"properties"), "nav") {
                            let named = member.clone().ok_or_else(|| issue("EPUB nav must be a local XHTML manifest entry"))?;
                            if nav.replace(named).is_some() { return Err(issue("duplicate EPUB nav manifest entries")); }
                        }
                        if ids.insert(id, member).is_some() { return Err(issue("duplicate OPF manifest ID")); }
                    }
                    if spine && bound(namespace, OPF) && name.as_ref() == b"itemref" {
                        let id = attr(&reader, &e, None, b"idref").ok_or_else(|| issue("missing EPUB spine itemref ID"))?;
                        if id.len() > 256 || reading.len() >= MAX_DOCS { return Err(issue("EPUB spine exceeds audit limits")); }
                        reading.push(id);
                    }
                }
                depth += usize::from(start);
            }
            Ok(Event::End(_)) => {
                depth = depth.checked_sub(1).ok_or_else(|| issue("unbalanced OPF XML"))?;
                if depth == 2 {
                    if let Some((value, valid)) = language.take() {
                        language_present |= valid && lang_shape(&value);
                    }
                }
                if depth <= 1 { manifest = false; spine = false; metadata = false; }
            }
            Ok(Event::Text(t)) if depth == 3 => {
                if let Some((value, valid)) = &mut language {
                    if *valid { append_package_language(value, valid, t.unescape().ok().as_deref()); }
                }
            }
            Ok(Event::CData(t)) if depth == 3 => {
                if let Some((value, valid)) = &mut language {
                    append_package_language(value, valid, std::str::from_utf8(t.as_ref()).ok());
                }
            }
            Ok(Event::DocType(_)) => return Err(issue("EPUB package audit refuses DTD declarations")),
            Ok(Event::Eof) => break,
            Err(_) => return Err(issue("invalid EPUB OPF XML")),
            _ => {}
        }
    }
    if !root || depth != 0 || reading.is_empty() { return Err(issue("EPUB audit requires a nonempty OPF spine")); }
    let mut known = BTreeSet::new();
    let mut spine = Vec::new();
    for id in reading {
        let member = ids.remove(&id).flatten().ok_or_else(|| issue("EPUB spine item is not a local XHTML entry"))?;
        if !known.insert(member.clone()) { return Err(issue("duplicate EPUB spine member")); }
        spine.push(member);
    }
    Ok(Package { nav, spine, language_present })
}

#[derive(Default)]
struct Document {
    ids: BTreeSet<String>,
    note_ids: BTreeSet<String>,
    noterefs: Vec<Option<String>>,
    noteref_anchors: BTreeMap<String, Option<String>>,
    note_backlinks: Vec<(Option<String>, Option<String>)>, // owning note ID, href
    links: Vec<(bool, bool, Option<String>)>, // toc, bodymatter, href
    page_list_links: Vec<Option<String>>,
    page_list_seen: bool,
    pagebreak_ids: BTreeSet<String>,
    landmarks_seen: bool,
    toc_seen: bool,
}

#[derive(Default)]
struct TableAudit {
    number: Option<usize>, // Presentational tables still delimit a nested scope.
    has_cells: bool,
    has_header: bool,
    header_ids: BTreeSet<String>,
    headers: Vec<String>,
}

impl TableAudit {
    fn finish(self, spine: usize, report: &mut EpubPackageAudit) {
        let Some(number) = self.number else { return; };
        if self.has_cells && !self.has_header {
            report.native_tables_without_header_advisories += 1;
            report.add("table_without_native_header_review", Some(spine), Some(number));
        }
        for value in self.headers {
            report.table_cells_with_headers_checked += 1;
            let mut refs = value.split_ascii_whitespace().peekable();
            let mut seen = BTreeSet::new();
            if refs.peek().is_none() || refs.any(|id| !self.header_ids.contains(id) || !seen.insert(id)) {
                report.table_header_reference_advisories += 1;
                report.add("table_header_reference_review", Some(spine), Some(number));
            }
        }
    }
}

fn parse_doc(
    bytes: &[u8], member: &str, index: Option<usize>, is_nav: bool, audit: &mut EpubPackageAudit,
    id_bytes: &mut usize, note_bytes: &mut usize, member_exists: &impl Fn(&str) -> bool,
    mut rasters: Option<&mut RasterObservationPlan>,
) -> Result<Document, IngestError> {
    let mut reader = NsReader::from_reader(bytes);
    let mut depth = 0usize;
    let mut root_ok = false;
    let mut plain_doctype = false;
    let mut had_body = false;
    let mut body = None;
    let mut excluded = None;
    let mut active_nav = None;
    let mut endnotes_group = None;
    let mut note_stack = Vec::<(usize, Option<String>)>::new();
    let mut image = 0usize;
    let mut scoped_language_number = 0usize;
    let mut head = None;
    let mut title = None;
    let mut title_count = 0usize;
    let mut title_text = false;
    let mut title_markup = false;
    let mut hidden = None;
    let mut previous_heading = None;
    let mut heading_number = 0usize;
    let mut mains = 0usize;
    let mut table_number = 0usize;
    let mut tables: Vec<(usize, TableAudit)> = Vec::new();
    let mut headers_budget = 0usize;
    let mut document = Document::default();
    loop {
        match reader.read_event() {
            Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                let start = matches!(&event, Event::Start(_));
                let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                let in_xhtml = bound(reader.resolve_element(e.name()).0, XHTML);
                let name = e.local_name();
                if attr(&reader, &e, Some(XML), b"base").is_some() || (in_xhtml && name.as_ref() == b"base") {
                    return Err(issue("EPUB audit does not follow base-URI overrides"));
                }
                if depth == 0 {
                    if root_ok || !in_xhtml || name.as_ref() != b"html" { return Err(issue("EPUB spine/nav lacks an XHTML root")); }
                    root_ok = true;
                    if let Some(i) = index {
                        let xml = attr(&reader, &e, Some(XML), b"lang");
                        let html = attr(&reader, &e, None, b"lang");
                        if xml.as_deref().zip(html.as_deref()).is_some_and(|(a,b)| !a.eq_ignore_ascii_case(b)) {
                            audit.add("xhtml_language_conflict", Some(i), None);
                        } else if xml.as_deref().or(html.as_deref()).is_some_and(lang_shape) {
                            audit.documents_with_language += 1;
                        } else {
                            audit.add("xhtml_language_missing_or_invalid", Some(i), None);
                        }
                    }
                }
                if index.is_some() {
                    if depth == 1 && in_xhtml && name.as_ref() == b"head" && start {
                        head = Some(depth + 1);
                    }
                    if head == Some(depth) && in_xhtml && name.as_ref() == b"title" {
                        title_count += 1;
                        if start {
                            title = Some(depth + 1);
                        }
                    } else if title.is_some() {
                        title_markup = true;
                    }
                }
                if depth == 1 && in_xhtml && name.as_ref() == b"body" {
                    if had_body { return Err(issue("duplicate XHTML body")); }
                    had_body = true;
                    if start { body = Some(depth + 1); }
                }
                if start && excluded.is_none() && matches!(name.as_ref(), b"script" | b"style" | b"template" | b"svg" | b"math") {
                    excluded = Some(depth + 1);
                }
                if (depth == 0 || body.is_some()) && excluded.is_none() && in_xhtml {
                    let hidden_here = index.is_some() && (attr(&reader, &e, None, b"hidden").is_some()
                        || attr(&reader, &e, None, b"aria-hidden").as_deref() == Some("true"));
                    if start && hidden.is_none() && hidden_here {
                        hidden = Some(depth + 1);
                    }
                    let explicitly_hidden = hidden.is_some() || hidden_here;
                    if let Some(i) = index.filter(|_| body.is_some()) {
                        if !explicitly_hidden {
                            let xml = attr(&reader, &e, Some(XML), b"lang");
                            let html = attr(&reader, &e, None, b"lang");
                            if xml.is_some() || html.is_some() {
                                audit.scoped_language_declarations += 1;
                                if xml.as_deref().zip(html.as_deref()).is_some_and(|(a, b)| !a.eq_ignore_ascii_case(b)) {
                                    audit.scoped_language_conflict_advisories += 1;
                                    audit.add("xhtml_scoped_language_conflict_review", Some(i), Some(scoped_language_number));
                                }
                                scoped_language_number += 1;
                            }
                            let role = attr(&reader, &e, None, b"role");
                            let explicit_role = role.as_deref().and_then(|r| r.split_ascii_whitespace().next());
                            let presentation = matches!(explicit_role, Some("none" | "presentation"));
                            if name.as_ref() == b"table" {
                                let number = if presentation { None } else {
                                    let n = table_number;
                                    table_number += 1;
                                    audit.native_tables_checked += 1;
                                    Some(n)
                                };
                                if start {
                                    if tables.len() >= 64 { return Err(issue("EPUB table nesting exceeds limit")); }
                                    tables.push((depth + 1, TableAudit { number, ..Default::default() }));
                                }
                            } else if let Some((_, table)) = tables.last_mut() {
                                if table.number.is_some() && !presentation && matches!(name.as_ref(), b"th" | b"td") {
                                    table.has_cells = true;
                                    if name.as_ref() == b"th" {
                                        table.has_header = true;
                                        if let Some(id) = attr(&reader, &e, None, b"id").or_else(|| attr(&reader, &e, Some(XML), b"id")) {
                                            table.header_ids.insert(id);
                                        }
                                    }
                                    if let Some(value) = attr(&reader, &e, None, b"headers") {
                                        headers_budget += value.len().max(32);
                                        if value.len() > 4096 || headers_budget > 256 * 1024 {
                                            return Err(issue("EPUB table header-reference budget exceeded"));
                                        }
                                        table.headers.push(value);
                                    }
                                }
                            }
                            if explicit_role == Some("main") || (explicit_role.is_none() && name.as_ref() == b"main") {
                                mains += 1;
                            }
                            if let [b'h', level @ b'1'..=b'6'] = name.as_ref() {
                                if explicit_role.is_none() {
                                    if previous_heading.is_some_and(|prev| *level > prev + 1) {
                                        audit.heading_level_jump_advisories += 1;
                                        audit.add("heading_level_jump_review", Some(i), Some(heading_number));
                                    }
                                    previous_heading = Some(*level);
                                    heading_number += 1;
                                    audit.native_headings_checked += 1;
                                }
                            }
                        }
                    }
                    let mut note = false;
                    let id = attr(&reader, &e, None, b"id").or_else(|| attr(&reader, &e, Some(XML), b"id"));
                    if body.is_some() && index.is_some() {
                        let ty = attr(&reader, &e, Some(EPUB), b"type");
                        let role = attr(&reader, &e, None, b"role");
                        let role = role.as_deref().and_then(|r| r.split_ascii_whitespace().next());
                        let has_type = |needle| ty.as_ref().is_some_and(|t| t.split_ascii_whitespace().any(|item| item == needle));
                        note = has_type("footnote") || has_type("endnote")
                            || matches!(role, Some("doc-footnote" | "doc-endnote"))
                            || (endnotes_group.is_some() && matches!(name.as_ref(), b"aside" | b"li"));
                        if endnotes_group.is_none() && start && (has_type("endnotes") || role == Some("doc-endnotes")) {
                            endnotes_group = Some(depth + 1);
                        }
                        if name.as_ref() == b"a" && (has_type("noteref") || role == Some("doc-noteref")) {
                            let href = attr(&reader, &e, None, b"href");
                            let n = href.as_ref().map_or(0, String::len);
                            *note_bytes = note_bytes.saturating_add(n.max(32));
                            if n > 4096 || *note_bytes > 2 * 1024 * 1024 {
                                return Err(issue("EPUB note reference budget exceeded"));
                            }
                            if let Some(id) = &id {
                                document.noteref_anchors.insert(id.clone(), href.clone());
                            }
                            document.noterefs.push(href);
                        }
                        if start && note {
                            if note_stack.len() >= 64 { return Err(issue("EPUB note nesting exceeds limit")); }
                            note_stack.push((depth + 1, id.clone()));
                        }
                        if name.as_ref() == b"a" && role == Some("doc-backlink") {
                            let href = attr(&reader, &e, None, b"href");
                            let n = href.as_ref().map_or(0, String::len);
                            let owner = note_stack.last().and_then(|(_, id)| id.as_ref());
                            *note_bytes = note_bytes.saturating_add((n + owner.map_or(0, String::len)).max(32));
                            if n > 4096 || *note_bytes > 2 * 1024 * 1024 {
                                return Err(issue("EPUB note reference or backlink budget exceeded"));
                            }
                            document.note_backlinks.push((owner.cloned(), href));
                        }
                    }
                    if let Some(id) = id {
                        *id_bytes = id_bytes.saturating_add(id.len().max(32));
                        if id.is_empty() || id.len() > 1024 || *id_bytes > MAX_ANCHOR_BYTES {
                            return Err(issue("EPUB anchor budget or ID shape invalid"));
                        }
                        if note { document.note_ids.insert(id.clone()); }
                        if index.is_some() && body.is_some() && !explicitly_hidden {
                            let role = attr(&reader, &e, None, b"role");
                            let epub_type = attr(&reader, &e, Some(EPUB), b"type");
                            let pagebreak = role.as_deref().and_then(|r| r.split_ascii_whitespace().next()) == Some("doc-pagebreak")
                                || tokens(epub_type, "pagebreak");
                            if pagebreak {
                                let ids = (attr(&reader, &e, None, b"id"), attr(&reader, &e, Some(XML), b"id"));
                                if !ids.0.as_ref().zip(ids.1.as_ref()).is_some_and(|(a, b)| a != b) {
                                    document.pagebreak_ids.insert(id.clone());
                                }
                            }
                        }
                        if !document.ids.insert(id) { return Err(issue("duplicate XHTML anchor ID in EPUB")); }
                    }
                    if let Some(spine_index) = index.filter(|_| name.as_ref() == b"img") {
                        if explicitly_hidden {
                            audit.explicitly_hidden_images += 1;
                        } else {
                            let src = attr(&reader, &e, None, b"src");
                            let has_srcset = attr(&reader, &e, None, b"srcset").is_some_and(|s| !s.trim_ascii().is_empty());
                            audit.image_sources.get_or_insert_with(EpubImageSourceAudit::default)
                                .observe(src, has_srcset, member, member_exists, spine_index, image, rasters.as_deref_mut());
                            let alt = attr(&reader, &e, None, b"alt");
                            let decorative = attr(&reader, &e, None, b"role").is_some_and(|s|
                                matches!(s.split_ascii_whitespace().next(), Some("presentation" | "none")));
                            match alt {
                                Some(s) if !s.trim().is_empty() => audit.image_alt_text_present += 1,
                                Some(_) if decorative => audit.image_alt_empty_decorative += 1,
                                Some(_) => {
                                    audit.image_alt_empty_needs_review += 1;
                                    audit.add("image_empty_alt_needs_review", index, Some(image));
                                }
                                None => {
                                    audit.image_alt_missing += 1;
                                    audit.add("image_alt_missing", index, Some(image));
                                }
                            }
                        }
                        image += 1;
                    }
                    if is_nav && name.as_ref() == b"nav" && active_nav.is_none() {
                        let ty = attr(&reader, &e, Some(EPUB), b"type");
                        let toc = tokens(ty.clone(), "toc");
                        let landmarks = tokens(ty.clone(), "landmarks");
                        let page_list = tokens(ty, "page-list");
                        document.page_list_seen |= page_list;
                        if start && (toc || landmarks || page_list) {
                            document.toc_seen |= toc;
                            document.landmarks_seen |= landmarks;
                            active_nav = Some((depth + 1, toc, landmarks, page_list));
                        }
                    }
                    if name.as_ref() == b"a" {
                        if let Some((_, toc, landmarks, page_list)) = active_nav {
                            let bodymatter = landmarks && tokens(attr(&reader, &e, Some(EPUB), b"type"), "bodymatter");
                            let existing = toc || bodymatter;
                            if existing || page_list {
                                let href = attr(&reader, &e, None, b"href");
                                let links = document.links.len() + document.page_list_links.len() + usize::from(existing) + usize::from(page_list);
                                if links > MAX_LINKS || href.as_ref().is_some_and(|s| s.len() > 4096) {
                                    return Err(issue("EPUB navigation link budget exceeded"));
                                }
                                if page_list { document.page_list_links.push(href.clone()); }
                                if existing { document.links.push((toc, bodymatter, href)); }
                            }
                        }
                    }
                }
                depth += usize::from(start);
            }
            Ok(Event::End(_)) => {
                if body == Some(depth) { body = None; }
                if head == Some(depth) { head = None; }
                if title == Some(depth) { title = None; }
                if hidden == Some(depth) { hidden = None; }
                if endnotes_group == Some(depth) { endnotes_group = None; }
                if note_stack.last().is_some_and(|(note_depth, _)| *note_depth == depth) { note_stack.pop(); }
                if tables.last().is_some_and(|(table_depth, _)| *table_depth == depth) {
                    if let (Some(i), Some((_, table))) = (index, tables.pop()) {
                        table.finish(i, audit);
                    }
                }
                if excluded == Some(depth) { excluded = None; }
                if active_nav.is_some_and(|(nav_depth, _, _, _)| nav_depth == depth) { active_nav = None; }
                depth = depth.checked_sub(1).ok_or_else(|| issue("invalid EPUB XHTML nesting"))?;
            }
            Ok(Event::Text(t)) if title == Some(depth) => {
                title_text |= t.unescape().map_err(|_| issue("invalid XHTML title text"))?
                    .chars().any(|c| !c.is_whitespace());
            }
            Ok(Event::CData(t)) if title == Some(depth) => {
                title_text |= std::str::from_utf8(t.as_ref()).map_err(|_| issue("invalid XHTML title text"))?
                    .chars().any(|c| !c.is_whitespace());
            }
            Ok(Event::DocType(dt)) if depth == 0 && !root_ok && !plain_doctype
                && std::str::from_utf8(dt.as_ref()).is_ok_and(|s| s.trim() == "html") => {
                // Accept the writer's bare HTML5 marker, never a DTD subset or system ID.
                plain_doctype = true;
            }
            Ok(Event::DocType(_)) => return Err(issue("EPUB package audit refuses DTD declarations")),
            Ok(Event::Eof) => break,
            Err(_) => return Err(issue("invalid EPUB XHTML XML")),
            _ => {}
        }
    }
    if !root_ok || depth != 0 || !had_body { return Err(issue("unexpected EPUB XHTML structure")); }
    if let Some(i) = index {
        if title_count == 1 && title_text && !title_markup {
            audit.documents_with_title += 1;
        } else {
            audit.add("xhtml_document_title_missing_empty_or_invalid", Some(i), None);
        }
        if mains > 1 {
            audit.duplicate_main_advisories += 1;
            audit.add("duplicate_main_landmarks_review", Some(i), None);
        }
    }
    Ok(document)
}

fn target_ok(origin: &str, href: Option<&str>, spine_ids: &BTreeMap<String, BTreeSet<String>>) -> bool {
    let Some(href) = href.filter(|h| !h.is_empty()) else { return false; };
    let (file, fragment) = match href.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment)),
        None => (href, None),
    };
    let member = if file.is_empty() { origin.to_owned() } else {
        let Some(m) = resolve_member(parent_dir(origin), file) else { return false; };
        m
    };
    let Some(ids) = spine_ids.get(&member) else { return false; };
    fragment.is_none_or(|raw| decode_uri(raw).is_some_and(|id| ids.contains(&id)))
}

fn noteref_issue(
    origin: &str, href: Option<&str>, ids: &BTreeMap<String, BTreeSet<String>>,
    note_ids: &BTreeMap<String, BTreeSet<String>>,
) -> Option<&'static str> {
    let Some((file, fragment)) = href.and_then(|value| value.split_once('#')) else {
        return Some("noteref_missing_fragment_review");
    };
    let Some(fragment) = decode_uri(fragment).filter(|s| !s.is_empty()) else {
        return Some("noteref_missing_fragment_review");
    };
    let member = if file.is_empty() { origin.to_owned() } else {
        let Some(member) = resolve_member(parent_dir(origin), file) else {
            return Some("noteref_target_outside_audited_spine_review");
        };
        member
    };
    let Some(anchors) = ids.get(&member) else {
        return Some("noteref_target_outside_audited_spine_review");
    };
    if !anchors.contains(&fragment) {
        return Some("noteref_target_anchor_missing_review");
    }
    if !note_ids.get(&member).is_some_and(|notes| notes.contains(&fragment)) {
        return Some("noteref_target_not_marked_as_note_review");
    }
    None
}

fn backlink_issue(
    origin: &str, owner: Option<&str>, href: Option<&str>,
    ids: &BTreeMap<String, BTreeSet<String>>,
    refs: &BTreeMap<String, BTreeMap<String, Option<String>>>,
) -> Option<&'static str> {
    let Some(owner) = owner else { return Some("note_backlink_without_anchored_note_review"); };
    let Some((file, fragment)) = href.and_then(|value| value.split_once('#')) else {
        return Some("note_backlink_missing_fragment_review");
    };
    let Some(fragment) = decode_uri(fragment).filter(|s| !s.is_empty()) else {
        return Some("note_backlink_missing_fragment_review");
    };
    let member = if file.is_empty() { origin.to_owned() } else {
        let Some(member) = resolve_member(parent_dir(origin), file) else {
            return Some("note_backlink_target_outside_audited_spine_review");
        };
        member
    };
    let Some(anchors) = ids.get(&member) else {
        return Some("note_backlink_target_outside_audited_spine_review");
    };
    if !anchors.contains(&fragment) {
        return Some("note_backlink_target_anchor_missing_review");
    }
    let Some(forward) = refs.get(&member).and_then(|m| m.get(&fragment)) else {
        return Some("note_backlink_target_not_marked_as_noteref_review");
    };
    let reciprocal = forward.as_deref()
        .and_then(|value| value.split_once('#'))
        .is_some_and(|(file, fragment)| {
            (if file.is_empty() { member == origin } else {
                resolve_member(parent_dir(&member), file).as_deref() == Some(origin)
            }) && decode_uri(fragment).as_deref() == Some(owner)
        });
    (!reciprocal).then_some("note_backlink_not_reciprocal_review")
}

/// Inspect only the explicit archive, never external links or resources.
/// An error indicates unsafe or unsupported package structure, not conformance.
pub fn inspect_accessibility(path: &Path) -> Result<EpubPackageAudit, IngestError> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_ARCHIVE_BYTES { return Err(issue("invalid or oversized EPUB audit input")); }
    inspect_accessibility_reader(file)
}

pub fn inspect_accessibility_bytes(bytes: &[u8]) -> Result<EpubPackageAudit, IngestError> {
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(issue("invalid or oversized EPUB audit input"));
    }
    inspect_accessibility_reader(std::io::Cursor::new(bytes))
}

/// Optional envelope observations on the same resident explicitly selected EPUB.
pub fn inspect_accessibility_bytes_with_rasters(bytes: &[u8]) -> Result<EpubPackageAudit, IngestError> {
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(issue("invalid or oversized EPUB audit input"));
    }
    let archive = ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| issue("invalid EPUB ZIP archive"))?;
    super::metadata::check_directory(bytes,&archive)?;
    inspect_accessibility_archive(archive,true)
}

fn inspect_accessibility_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<EpubPackageAudit, IngestError> {
    let archive = ZipArchive::new(reader).map_err(|_| issue("invalid EPUB ZIP archive"))?;
    inspect_accessibility_archive(archive,false)
}

fn inspect_accessibility_archive<R: std::io::Read + std::io::Seek>(
    mut archive: ZipArchive<R>, inspect_rasters: bool,
) -> Result<EpubPackageAudit, IngestError> {
    if archive.len() > MAX_ENTRIES { return Err(issue("EPUB archive member limits exceeded")); }
    let mut observed_bytes = 0;
    let container = read_entry(&mut archive, "META-INF/container.xml", &mut observed_bytes)?;
    check_xml_entry(&container)?;
    let package_path = opf_path_from_container(&container)
        .and_then(|m| resolve_member("", &m)).ok_or_else(|| issue("no local EPUB package rootfile"))?;
    let package = parse_pkg(&read_entry(&mut archive, &package_path, &mut observed_bytes)?, parent_dir(&package_path))?;
    let mut audit = EpubPackageAudit {
        schema_version: 1,
        scope: "Automated observations of packaged XHTML images, language, titles, heading jumps, duplicate main landmarks, native table headers, note references and marked backlinks within the spine, and navigation targets only. Language scope observations cannot establish the actual language of the text. Image alt buckets exclude explicit XHTML hidden states only, not inferred CSS visibility. Human review of alternative text, reading order, CSS contrast, assistive technology and legal conformance is still required.",
        spine_documents: package.spine.len(),
        package_language_present: package.language_present,
        ..Default::default()
    };
    if !audit.package_language_present { audit.add("package_language_missing_or_invalid", None, None); }
    let mut ids = BTreeMap::new();
    let mut id_bytes = 0usize;
    let mut note_bytes = 0usize;
    let mut note_ids = BTreeMap::new();
    let mut pagebreak_ids = BTreeMap::new();
    let mut noterefs = Vec::new();
    let mut noteref_anchors = BTreeMap::new();
    let mut backlinks = Vec::new();
    let mut nav_doc = None;
    let mut raster_plan = inspect_rasters.then(RasterObservationPlan::default);
    for (i, member) in package.spine.iter().enumerate() {
        let bytes = read_entry(&mut archive, member, &mut observed_bytes)?;
        let is_nav = package.nav.as_ref() == Some(member);
        let mut parsed = parse_doc(&bytes, member, Some(i), is_nav, &mut audit, &mut id_bytes, &mut note_bytes,
            &|name| archive.index_for_name(name).is_some(), raster_plan.as_mut())?;
        if !parsed.noterefs.is_empty() { noterefs.push((i, member, std::mem::take(&mut parsed.noterefs))); }
        if !parsed.note_ids.is_empty() { note_ids.insert(member.clone(), std::mem::take(&mut parsed.note_ids)); }
        if !parsed.noteref_anchors.is_empty() { noteref_anchors.insert(member.clone(), std::mem::take(&mut parsed.noteref_anchors)); }
        if !parsed.note_backlinks.is_empty() { backlinks.push((i, member, std::mem::take(&mut parsed.note_backlinks))); }
        if !parsed.pagebreak_ids.is_empty() {
            pagebreak_ids.insert(member.clone(), std::mem::take(&mut parsed.pagebreak_ids));
        }
        ids.insert(member.clone(), std::mem::take(&mut parsed.ids));
        if is_nav { nav_doc = Some(parsed); }
    }
    for (from, member, references) in noterefs {
        for (i, href) in references.iter().enumerate() {
            audit.noterefs_checked += 1;
            if let Some(code) = noteref_issue(member, href.as_deref(), &ids, &note_ids) {
                audit.noteref_target_advisories += 1;
                audit.add(code, Some(from), Some(i));
            } else {
                audit.noterefs_resolved_to_notes += 1;
            }
        }
    }
    for (from, member, references) in backlinks {
        for (i, (owner, href)) in references.iter().enumerate() {
            audit.note_backlinks_checked += 1;
            if let Some(code) = backlink_issue(member, owner.as_deref(), href.as_deref(), &ids, &noteref_anchors) {
                audit.note_backlink_advisories += 1;
                audit.add(code, Some(from), Some(i));
            } else {
                audit.note_backlinks_reciprocal += 1;
            }
        }
    }
    if let Some(nav) = package.nav {
        let doc = match nav_doc {
            Some(doc) => doc,
            None => {
                let bytes = read_entry(&mut archive, &nav, &mut observed_bytes)?;
                parse_doc(&bytes, &nav, None, true, &mut audit, &mut id_bytes, &mut note_bytes,
                    &|name| archive.index_for_name(name).is_some(), None)?
            }
        };
        for (i, (toc, bodymatter, href)) in doc.links.iter().enumerate() {
            audit.toc_links_checked += usize::from(*toc);
            audit.landmark_targets_checked += usize::from(*bodymatter);
            if !target_ok(&nav, href.as_deref(), &ids) {
                audit.broken_targets += 1;
                audit.add(if *bodymatter { "broken_bodymatter_target" } else { "broken_toc_target" }, None, Some(i));
            } else if *bodymatter {
                audit.valid_bodymatter_targets += 1;
            }
        }
        if doc.page_list_seen {
            let mut page_list = EpubPageListAudit::default();
            if doc.page_list_links.is_empty() {
                audit.add("page_list_declared_without_links_review", None, None);
            }
            for (i, href) in doc.page_list_links.iter().enumerate() {
                page_list.links_checked += 1;
                let fragment_link = href.as_deref().filter(|value| value.contains('#'));
                if target_ok(&nav, fragment_link, &pagebreak_ids) {
                    page_list.links_to_explicit_pagebreaks += 1;
                } else {
                    page_list.target_advisories += 1;
                    audit.add("page_list_target_review", None, Some(i));
                }
            }
            audit.page_list = Some(page_list);
        }
        if !doc.toc_seen || audit.toc_links_checked == 0 { audit.add("toc_missing_or_empty", None, None); }
        if !doc.landmarks_seen || audit.valid_bodymatter_targets == 0 { audit.add("bodymatter_landmark_missing_or_invalid", None, None); }
    } else {
        audit.add("navigation_document_missing", None, None);
    }
    audit.raster_envelopes = raster_plan.map(|plan| plan.inspect(&mut archive));
    Ok(audit)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const NAV: &str = r##"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:e="http://www.idpf.org/2007/ops"><body>
      <nav e:type="toc"><ol><li><a href="pages/one.xhtml#%C3%A9">Start</a></li></ol></nav>
      <nav e:type="landmarks"><ol><li><a e:type="bodymatter" href="pages/one.xhtml">Body</a></li></ol></nav>
    </body></html>"##;
    const SPINE: &str = r#"<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en"><head><title>Sample &amp; proof</title></head><body>
      <p id="é">Start</p><img src="not-opened.png" alt="A shape"/><img src="also-not-opened.png" alt="" role="presentation"/>
    </body></html>"#;

    fn archive(name: &str, nav: &str, spine: &str) -> std::path::PathBuf {
        archive_with_images(name, nav, spine, &[])
    }

    fn archive_with_images(name: &str, nav: &str, spine: &str, images: &[(&str, &[u8])]) -> std::path::PathBuf {
        archive_with_metadata(name, nav, spine, images, "<dc:language>en</dc:language>")
    }

    fn archive_with_metadata(name: &str, nav: &str, spine: &str, images: &[(&str, &[u8])], metadata: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("abf-real-epub-audit-{}-{name}.epub", std::process::id()));
        let mut z = zip::ZipWriter::new(File::create(&p).unwrap());
        let container = "<container><rootfiles><rootfile full-path=\"OPS/book.opf\"/></rootfiles></container>";
        let opf = format!(r#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/">
          <metadata>{metadata}</metadata>
          <manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
                    <item id="ch" href="pages/one.xhtml" media-type="application/xhtml+xml"/></manifest>
          <spine><itemref idref="ch"/></spine></package>"#);
        for (path, data) in [("mimetype", "application/epub+zip"), ("META-INF/container.xml", container),
            ("OPS/book.opf", opf.as_str()), ("OPS/nav.xhtml", nav), ("OPS/pages/one.xhtml", spine)] {
            z.start_file(path, SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        for (path, bytes) in images {
            z.start_file(*path, SimpleFileOptions::default()).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
        p
    }

    #[test]
    fn audits_each_complete_direct_opf_language_declaration() {
        let oversize = format!("<dc:language>en<!-- -->{}</dc:language>", " ".repeat(63));
        let exact = format!("<dc:language>en<!-- -->{}</dc:language>", " ".repeat(62));
        for (i, (metadata, expected)) in [
            ("<dc:language>en<!-- -->_US</dc:language>", false),
            ("<dc:language>en<!-- -->-US</dc:language>", true),
            ("<dc:language><![CDATA[zh-Hans]]></dc:language>", true),
            ("<dc:language>e<![CDATA[n]]></dc:language>", true),
            ("<dc:language>en<dc:title/>-US</dc:language>", false),
            ("<dc:language>en<dc:title>US</dc:title></dc:language>", false),
            (exact.as_str(), true),
            (oversize.as_str(), false),
            ("<dc:language>&#101;n</dc:language>", true),
            ("<dc:language>en<!-- -->_US</dc:language><dc:language>fr</dc:language>", true),
        ].into_iter().enumerate() {
            let p = archive_with_metadata(&format!("full-language-{i}"), NAV, SPINE, &[], metadata);
            let result = inspect_accessibility(&p);
            std::fs::remove_file(p).unwrap();
            let audit = result.unwrap();
            assert_eq!(audit.package_language_present, expected, "{metadata:?}");
            assert_eq!(audit.documents_with_language, 1);
            assert_eq!(audit.findings.iter().any(|f| f.code == "package_language_missing_or_invalid"),
                       !expected, "{metadata:?}");
        }
    }

    #[test]
    fn packaged_language_navigation_and_decorative_images_are_observed_without_fetching() {
        let p = archive("good", NAV, SPINE);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.spine_documents, 1);
        assert_eq!(audit.documents_with_language, 1);
        assert!(audit.package_language_present);
        assert_eq!(audit.image_alt_text_present, 1);
        assert_eq!(audit.image_alt_empty_decorative, 1);
        assert_eq!(audit.toc_links_checked, 1);
        assert_eq!(audit.valid_bodymatter_targets, 1);
        assert_eq!(audit.broken_targets, 0);
        assert_eq!(audit.documents_with_title, 1);
        assert!(audit.page_list.is_none());
        assert_eq!(audit.findings_total, 0);
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn checks_declared_page_list_links_against_exact_visible_explicit_page_breaks() {
        let nav = NAV.replace("</body>", r##"
          <nav e:type="page-list"><ol>
            <li><a href="pages/one.xhtml#%E9%A0%81-1">1</a></li>
            <li><a href="pages/one.xhtml#role-page">2</a></li>
            <li><a href="pages/one.xhtml#%C3%A9">Ordinary anchor</a></li>
            <li><a href="pages/one.xhtml#held">Explicitly hidden</a></li>
            <li><a href="pages/one.xhtml#imposter">Unrelated namespace</a></li>
            <li><a href="https://test.invalid/never#remote">Outside archive</a></li>
            <li><a href="pages/one.xhtml">No fragment</a></li>
          </ol></nav>
          <nav xmlns:x="urn:other" x:type="page-list"><ol><li><a href="missing.xhtml">Foreign nav ignored</a></li></ol></nav>
          </body>"##);
        let spine = SPINE.replace("</body>", r#"
          <span xmlns:e="http://www.idpf.org/2007/ops" e:type="pagebreak" id="頁-1"/>
          <span role="doc-pagebreak" xml:id="role-page">2</span>
          <div hidden=""><span role="doc-pagebreak" id="held">Held</span></div>
          <span xmlns:x="urn:other" x:type="pagebreak" id="imposter">Not a page boundary</span>
          </body>"#);
        let p = archive("page-list", &nav, &spine);
        let before = std::fs::read(&p).unwrap();
        let audit = inspect_accessibility(&p).unwrap();
        let findings: Vec<_> = audit.findings.iter().map(|f| (f.code, f.spine_index, f.occurrence)).collect();
        assert_eq!(findings, (2..7).map(|i| ("page_list_target_review", None, Some(i))).collect::<Vec<_>>());
        let page_list = audit.page_list.as_ref().unwrap();
        assert_eq!(page_list.links_checked, 7);
        assert_eq!(page_list.links_to_explicit_pagebreaks, 2);
        assert_eq!(page_list.target_advisories, 5);
        assert_eq!(audit.toc_links_checked, 1);
        assert_eq!(audit.valid_bodymatter_targets, 1);
        assert_eq!(audit.broken_targets, 0);
        assert!(!audit.publication_approved);
        assert_eq!(std::fs::read(&p).unwrap(), before);
        std::fs::remove_file(p).unwrap();

        let empty_nav = NAV.replace("</body>", r#"<nav e:type="page-list"/></body>"#);
        let empty = archive("page-list-empty", &empty_nav, SPINE);
        let audit = inspect_accessibility(&empty).unwrap();
        assert_eq!(audit.findings.len(), 1);
        assert_eq!(audit.findings[0].code, "page_list_declared_without_links_review");
        std::fs::remove_file(empty).unwrap();
    }

    #[test]
    fn reports_empty_alt_vs_missing_and_dangling_or_outside_target() {
        let nav = NAV.replace("pages/one.xhtml#%C3%A9", "pages/one.xhtml#wrong")
            .replace("href=\"pages/one.xhtml\"", "href=\"../../outside.xhtml\"");
        let bad = SPINE.replace("xml:lang=\"en\"", "xml:lang=\"en\" lang=\"fr\"")
            .replace(" alt=\"A shape\"", "").replace(" role=\"presentation\"", "");
        let p = archive("bad", &nav, &bad);
        let result = inspect_accessibility(&p).unwrap();
        assert_eq!(result.image_alt_missing, 1);
        assert_eq!(result.image_alt_empty_needs_review, 1);
        assert_eq!(result.image_alt_empty_decorative, 0);
        assert_eq!(result.broken_targets, 2);
        assert_eq!(result.valid_bodymatter_targets, 0);
        assert_eq!(result.documents_with_language, 0);
        assert!(result.findings.iter().any(|f| f.code == "xhtml_language_conflict"));
        assert!(!result.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn reports_static_titles_heading_jumps_and_duplicate_main_without_treating_them_as_compliance() {
        let good = SPINE.replace("<p", r#"<main><h1>Intro</h1><h2>Part</h2>
          <div hidden=""><main><h6>Hidden</h6></main></div>
          <div aria-hidden="true"><div role="main"><h6>Also hidden</h6></div></div>
          <other:h6 xmlns:other="urn:test">Not XHTML</other:h6></main><p"#);
        let p = archive("structure-good", NAV, &good);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.documents_with_title, 1);
        assert_eq!(audit.native_headings_checked, 2);
        assert_eq!(audit.findings_total, 0);
        std::fs::remove_file(p).unwrap();

        let bad = good.replace("Sample &amp; proof", " &#x20; ")
            .replace("<h2>Part</h2>", "<h4>Part</h4>")
            .replace("</main><p", "</main><div role='main'/><p");
        let p = archive("structure-bad", NAV, &bad);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.documents_with_title, 0);
        assert_eq!(audit.native_headings_checked, 2);
        assert_eq!(audit.heading_level_jump_advisories, 1);
        assert_eq!(audit.duplicate_main_advisories, 1);
        assert!(audit.findings.iter().any(|f| f.code == "xhtml_document_title_missing_empty_or_invalid"));
        assert!(audit.findings.iter().any(|f| f.code == "heading_level_jump_review" && f.occurrence == Some(1)));
        assert!(audit.findings.iter().any(|f| f.code == "duplicate_main_landmarks_review"));
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn checks_nearest_visible_native_table_in_real_epub() {
        let tables = r#"<table><tr><th id="outer">Outer</th></tr><tr><td headers="outer">
          <table><tr><th id="inner">Inner</th></tr><tr><td headers="inner">Data</td></tr></table>
          <table role="presentation"><tr><th id="layout">Layout</th><td headers="absent">Ignored</td></tr></table>
          <table hidden=""><tr><td headers="absent">Hidden</td></tr></table>
          <template><table><tr><td headers="absent">Template</td></tr></table></template>
        </td></tr></table>"#;
        let good = SPINE.replace("</body>", &format!("{tables}</body>"));
        let p = archive("table-good", NAV, &good);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.native_tables_checked, 2);
        assert_eq!(audit.table_cells_with_headers_checked, 2);
        assert_eq!(audit.findings_total, 0);
        std::fs::remove_file(p).unwrap();

        let bad = good.replace("headers=\"outer\"", "headers=\"inner\"")
            .replace("headers=\"inner\">Data", "headers=\"outer\">Data")
            .replace("<th id=\"inner\">Inner</th>", "<td id=\"inner\">Inner</td>")
            .replace("</body>", "<table><tr><th id='real'>A</th><td id='plain'>B</td><td headers='plain'>C</td><td headers='real real'>D</td><td headers=' '>E</td></tr></table></body>");
        let p = archive("table-bad", NAV, &bad);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.native_tables_checked, 3);
        assert_eq!(audit.native_tables_without_header_advisories, 1);
        assert_eq!(audit.table_cells_with_headers_checked, 5);
        assert_eq!(audit.table_header_reference_advisories, 5);
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();

        let excessive = good.replace("headers=\"outer\"", &format!("headers=\"{}\"", "x".repeat(4097)));
        let p = archive("table-reference-budget", NAV, &excessive);
        assert!(inspect_accessibility(&p).unwrap_err().to_string().contains("header-reference budget"));
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn checks_explicit_noterefs_in_real_package_and_never_visits_external_targets() {
        let notes = r##"<section xmlns:e="http://www.idpf.org/2007/ops">
           <a e:type="noteref" href="#n%31">One</a><aside e:type="footnote" id="n1">Note</aside>
           <a role="doc-noteref" href="#n2">Two</a><section role="doc-endnotes"><aside id="n2">Grouped endnote</aside></section>
           <p id="ordinary">Not a note</p>
           <a role="doc-noteref" href="#ordinary">Unmarked target</a>
           <a role="doc-noteref" href="#missing">Missing target</a>
           <a role="doc-noteref" href="https://example.invalid/#n">Outside</a>
           <a role="doc-noteref" href="#">Empty fragment</a>
           <a role="doc-noteref">Missing href</a>
           <a href="#ordinary">Plain link, no audit</a>
        </section>"##;
        let source = SPINE.replace("</body>", &format!("{notes}</body>"));
        let p = archive("note-anchors", NAV, &source);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.noterefs_checked, 7);
        assert_eq!(audit.noterefs_resolved_to_notes, 2);
        assert_eq!(audit.noteref_target_advisories, 5);
        for code in ["noteref_target_not_marked_as_note_review", "noteref_target_anchor_missing_review",
            "noteref_target_outside_audited_spine_review", "noteref_missing_fragment_review"] {
            assert!(audit.findings.iter().any(|f| f.code == code && f.spine_index == Some(0)));
        }
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();

        let huge = source.replace("#n%31", &format!("#{}", "x".repeat(4096)));
        let p = archive("note-budget", NAV, &huge);
        assert!(inspect_accessibility(&p).unwrap_err().to_string().contains("note reference budget"));
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn distinguishes_reciprocal_backlink_from_another_valid_reference() {
        let notes = r##"<section xmlns:e="http://www.idpf.org/2007/ops">
          <a id="ref1" e:type="noteref" href="#n%31">One</a>
          <a id="ref2" role="doc-noteref" href="#n2">Two</a>
          <p id="plain">Not a reference</p>
          <aside id="n1" role="doc-footnote">
            <a role="doc-backlink" href="#ref%31">Good</a>
            <a role="doc-backlink" href="#ref2">Wrong note</a>
            <a role="doc-backlink" href="#plain">Not a reference</a>
            <a role="doc-backlink" href="#missing">Missing</a>
            <a role="doc-backlink" href="https://example.invalid/#ref1">External</a>
            <a role="doc-backlink" href="#">Empty fragment</a>
          </aside>
          <aside id="n2" e:type="endnote"><a role="doc-backlink" href="#ref2">Also good</a></aside>
          <a role="doc-backlink" href="#ref1">No owning note</a>
          <template><a role="doc-backlink" href="#ref1">Not rendered</a></template>
        </section>"##;
        let source = SPINE.replace("</body>", &format!("{notes}</body>"));
        let p = archive("backlink-reciprocity", NAV, &source);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.noterefs_checked, 2);
        assert_eq!(audit.noterefs_resolved_to_notes, 2);
        assert_eq!(audit.note_backlinks_checked, 8);
        assert_eq!(audit.note_backlinks_reciprocal, 2);
        assert_eq!(audit.note_backlink_advisories, 6);
        for code in ["note_backlink_not_reciprocal_review", "note_backlink_target_not_marked_as_noteref_review",
            "note_backlink_target_anchor_missing_review", "note_backlink_target_outside_audited_spine_review",
            "note_backlink_missing_fragment_review", "note_backlink_without_anchored_note_review"] {
            assert!(audit.findings.iter().any(|f| f.code == code && f.spine_index == Some(0)));
        }
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn separates_explicit_hidden_images_from_alt_buckets_without_css_inference() {
        let images = r#"
            <img aria-hidden="true" src="no-read.png" />
            <div aria-hidden="true"><div aria-hidden="false"><img alt="Hidden caption"/></div></div>
            <section hidden="until-found"><img alt="" role="presentation"/></section>
            <img hidden="" alt="" />
            <div style="display:none"><img /></div>
            <img aria-hidden="false" alt="" />
            <img role="none" alt="" />
        "#;
        let source = SPINE.replace("</body>", &format!("{images}</body>"));
        let p = archive("hidden-images", NAV, &source);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.explicitly_hidden_images, 4);
        assert_eq!(audit.image_alt_text_present, 1);
        assert_eq!(audit.image_alt_empty_decorative, 2);
        assert_eq!(audit.image_alt_empty_needs_review, 1);
        assert_eq!(audit.image_alt_missing, 1);
        assert!(audit.findings.iter().any(|f| f.code == "image_alt_missing" && f.occurrence == Some(6)));
        assert_eq!(audit.findings_total, 2);
        std::fs::remove_file(p).unwrap();

        let source = SPINE.replace("xml:lang=\"en\"", "xml:lang=\"en\" hidden=\"\"");
        let p = archive("hidden-document-root", NAV, &source);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.explicitly_hidden_images, 2);
        assert_eq!(audit.image_alt_text_present, 0);
        assert_eq!(audit.image_alt_empty_decorative, 0);
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn observes_only_explicit_scoped_xhtml_language_conflicts_without_guessing_content() {
        let body = r#"
          <section lang="ja" xml:lang="JA"><p>No extra declaration</p><span xml:lang="fr">Override</span></section>
          <section lang="zh-Hant" xml:lang="zh-Hans">Conflicting</section>
          <p lang="" xml:lang="">Explicitly unspecified</p>
          <p lang="" xml:lang="en">Unequal</p>
          <p hidden="" lang="bad" xml:lang="other">Hidden</p>
          <template><p lang="bad" xml:lang="other">Template</p></template>
          <f:p xmlns:f="urn:test" lang="bad" xml:lang="other">Foreign</f:p>
        "#;
        let source = SPINE.replace("</body>", &format!("{body}</body>"));
        let p = archive("scoped-language", NAV, &source);
        let audit = inspect_accessibility(&p).unwrap();
        assert_eq!(audit.documents_with_language, 1);
        assert_eq!(audit.scoped_language_declarations, 5);
        assert_eq!(audit.scoped_language_conflict_advisories, 2);
        let positions: Vec<_> = audit.findings.iter()
            .filter(|f| f.code == "xhtml_scoped_language_conflict_review")
            .map(|f| (f.spine_index, f.occurrence)).collect();
        assert_eq!(positions, [(Some(0), Some(2)), (Some(0), Some(4))]);
        assert_eq!(audit.findings_total, 2);
        let report = format!("{audit:?}");
        assert!(!report.contains("zh-Hant") && !report.contains("Unequal"));
        assert!(!audit.publication_approved);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn opt_in_raster_envelopes_distinguish_present_broken_and_deduplicate_exact_local_members() {
        const PNG: &[u8] = &[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,2,0,0,0,144,119,83,222,0,0,0,12,73,68,65,84,120,156,99,72,73,77,3,0,2,96,1,48,172,235,209,109,0,0,0,0,73,69,78,68,174,66,96,130];
        let inserted = r#"<img src="good.png" alt="Known drawing"/>
          <img src="good.png" alt="Same drawing again"/>
          <img src="private-broken-source-814.png" alt="Declared but broken"/>
          <img src="https://example.invalid/never-open.png" alt="Remote"/>
          <img src="not-a-raster.svg" alt="Unsupported"/>
          <img srcset="good.png 1x" alt="Alternate only"/>
          <img hidden="" src="hidden-broken.png" alt="Not in visible scope"/>"#;
        let spine = SPINE.replace("</body>", &format!("{inserted}</body>"));
        let path = archive_with_images("envelopes", NAV, &spine, &[
            ("OPS/pages/good.png", PNG),
            ("OPS/pages/private-broken-source-814.png", b"private synthetic marker"),
            ("OPS/pages/not-a-raster.svg", b"<svg/>"),
            ("OPS/pages/hidden-broken.png", b"hidden non-image"),
        ]);
        let bytes = std::fs::read(&path).unwrap();
        let legacy = inspect_accessibility_bytes(&bytes).unwrap();
        assert_eq!(legacy.image_sources.as_ref().unwrap().local_members_present,4);
        assert_eq!(legacy.image_sources.as_ref().unwrap().local_members_missing,2);
        assert!(legacy.raster_envelopes.is_none());
        let audit = inspect_accessibility_bytes_with_rasters(&bytes).unwrap();
        let observed = audit.raster_envelopes.as_ref().unwrap();
        assert_eq!(observed.unique_members_considered,2);
        assert_eq!(observed.supported_envelopes,1);
        assert_eq!(observed.malformed_or_unreadable,1);
        assert_eq!(observed.unassessed_budget_members,0);
        assert_eq!(observed.unsupported_format_occurrences,1);
        assert_eq!(observed.repeated_observed_member_occurrences,1);
        assert!(!observed.pixel_decode_performed);
        assert_eq!(observed.findings.len(),1);
        assert_eq!(observed.findings[0].spine_index,Some(0));
        assert_eq!(observed.findings[0].code,"raster_envelope_malformed_or_unreadable_review");
        assert_eq!(observed.findings[0].occurrence,Some(4));
        let membership = |report: &EpubPackageAudit| {
            let image = report.image_sources.as_ref().unwrap();
            (image.declarations_checked, image.local_members_present, image.local_members_missing,
                image.source_missing_or_empty, image.unassessed, image.findings.len())
        };
        assert_eq!(membership(&audit),membership(&legacy));
        assert_eq!(audit.findings_total,legacy.findings_total);
        assert_eq!(audit.toc_links_checked,legacy.toc_links_checked);
        assert_eq!(audit.image_alt_text_present,legacy.image_alt_text_present);
        assert_eq!(audit.explicitly_hidden_images,legacy.explicitly_hidden_images);
        assert_eq!(std::fs::read(&path).unwrap(),bytes);
        std::fs::remove_file(path).unwrap();

        let mut names = Vec::new();
        for n in 0..18 { names.push(format!("OPS/pages/image-{n}.png")); }
        let many = (0..18).map(|n| format!("<img src=\"image-{n}.png\" alt=\"Image\"/>")).collect::<String>();
        let spine = SPINE.replace("</body>",&format!("{many}</body>"));
        let images = names.iter().map(|name| (name.as_str(), PNG)).collect::<Vec<_>>();
        let path = archive_with_images("envelope-count",NAV,&spine,&images);
        let audit = inspect_accessibility_bytes_with_rasters(&std::fs::read(&path).unwrap()).unwrap().raster_envelopes.unwrap();
        assert_eq!(audit.unique_members_considered,16);
        assert_eq!(audit.supported_envelopes,16);
        assert_eq!(audit.unassessed_after_member_limit_occurrences,2);
        assert_eq!(audit.malformed_or_unreadable,0);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn observes_visible_xhtml_image_src_separately_from_alternative_text() {
        let spine = SPINE.replace("<body>", r#"<body xmlns:x="urn:foreign">"#);
        let spine = format!("{}{}", spine.split_once("<p").unwrap().0, r#"
          <p id="é">Start</p>
          <img src="../图像/%E9%A1%B5%20A.png" alt="Original local plate"/>
          <img src="../图像/missing.png" alt="Alt does not prove an image loads"/>
          <div hidden=""><img src="hidden.png"/></div>
          <img />
          <img src="   " role="none" alt=""/>
          <img src="https://asset.invalid/never.png" alt="External; never contacted"/>
          <img src="data:image/png;base64,AAAA" alt="Embedded; never decoded"/>
          <img srcset="foreign.png 1x" alt="Alternative source; not interpreted"/>
          <x:img src="foreign.png"/>
          </body></html>"#);
        let png = include_bytes!("../../../assets/premium-textures/paper-fiber-neutral.png");
        let p = archive_with_images("image-sources", NAV, &spine, &[("OPS/图像/页 A.png", png)]);
        let before = std::fs::read(&p).unwrap();
        let audit = inspect_accessibility(&p).unwrap();
        let evidence = audit.image_sources.as_ref().unwrap();
        assert_eq!(evidence.declarations_checked, 7);
        assert_eq!(evidence.local_members_present, 1);
        assert_eq!(evidence.local_members_missing, 1);
        assert_eq!(evidence.source_missing_or_empty, 2);
        assert_eq!(evidence.unassessed, 3);
        assert_eq!(evidence.findings.iter().map(|f| (f.code, f.spine_index, f.occurrence)).collect::<Vec<_>>(), [
            ("image_local_src_not_in_package_review", Some(0), Some(1)),
            ("image_src_missing_or_empty_review", Some(0), Some(3)),
            ("image_src_missing_or_empty_review", Some(0), Some(4)),
        ]);
        let detail = format!("{evidence:?}");
        for private in ["missing.png", "asset.invalid", "Original local plate", "页 A.png"] {
            assert!(!detail.contains(private));
        }
        assert_eq!(audit.image_alt_text_present, 5);
        assert_eq!(audit.image_alt_missing, 1);
        assert_eq!(audit.image_alt_empty_decorative, 1);
        assert_eq!(audit.explicitly_hidden_images, 1);
        assert_eq!(std::fs::read(&p).unwrap(), before);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn refuses_doctype_even_if_nav_renders_and_limits_expansion() {
        let nav = format!("<!DOCTYPE html SYSTEM \"https://example.invalid/doctype.dtd\">{NAV}");
        let p = archive("doctype", &nav, SPINE);
        assert!(inspect_accessibility(&p).unwrap_err().to_string().contains("DTD"));
        std::fs::remove_file(p).unwrap();
        let bad = format!("{SPINE}{}", "x".repeat(super::super::MAX_MEMBER_BYTES as usize));
        let p = archive("large", NAV, &bad);
        assert!(inspect_accessibility(&p).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
