//! Opt-in raster sidecar for the EPUB importer. No extraction or rendering.
use super::{attr_val, issue, normalize_xhtml_flow, parent_dir, resolve_member, xhtml_element};
use crate::IngestError;
use abf_ir::{fingerprint::content_fingerprint, Book};
use quick_xml::{events::Event, NsReader, Reader};
use serde::Serialize;
use std::{collections::{BTreeMap, BTreeSet}, io::{Read, Seek}};
use zip::ZipArchive;

const MAX_IMAGE: u64 = 8 * 1024 * 1024;
const MAX_ART: u64 = 32 * 1024 * 1024;
const MAX_PLACEMENTS: usize = 4096;
const MAX_METADATA: usize = 4096;
const MAX_CAPTION_TOTAL: usize = 256 * 1024;

#[derive(Debug)]
pub struct EpubArtBundle {
    pub book: Book,
    pub manifest: EpubArtManifest,
    pub assets: Vec<EpubArtAsset>,
}

#[derive(Debug)]
pub struct EpubArtAsset {
    pub filename: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Default, Serialize)]
pub struct EpubArtManifest {
    pub version: u32,
    pub cover: Option<String>,
    pub images: Vec<EpubArtImage>,
    pub placements: Vec<EpubArtPlacement>,
    pub omitted: BTreeMap<&'static str, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<EpubArtCaption>,
}

#[derive(Debug, Serialize)]
pub struct EpubArtImage {
    pub filename: String,
    pub source_member: String,
    pub manifest_id: String,
    pub media_type: &'static str,
    pub bytes: usize,
    pub blake3: String,
}

#[derive(Debug, Serialize)]
pub struct EpubArtPlacement {
    /// Zero-based ordinal in the normalized source spine (including image-only documents).
    pub spine_index: usize,
    pub source_member: String,
    /// Zero-based ordinal of body image elements, including omitted images.
    pub image_index: usize,
    pub source_id: Option<String>,
    pub alt: Option<String>,
    pub filename: String,
}

#[derive(Debug, Serialize)]
pub struct EpubArtCaption {
    pub spine_index: usize,
    pub image_index: usize,
    /// Source text only; inline small print is preserved without interpretation.
    pub source_text: String,
    /// Caption and credit statements are not verified permissions.
    pub status: &'static str,
}

#[derive(Default)]
struct Figure {
    depth: usize,
    image_count: usize,
    image_index: Option<usize>,
    caption_count: usize,
    caption_depth: Option<usize>,
    caption: String,
    ambiguous: bool,
}
impl Figure {
    fn append(&mut self, text: Option<&str>) {
        if self.ambiguous || self.caption_depth.is_none() { return; }
        let Some(text) = text else { self.ambiguous = true; return; };
        if self.caption.len() + text.len() > MAX_METADATA
            || text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            self.ambiguous = true;
            return;
        }
        self.caption.push_str(text);
    }
}

#[derive(Debug, Clone, Copy)]
enum Raster { Png, Jpeg }

impl Raster {
    fn from_mime(mime: &str) -> Option<Self> {
        match mime { "image/png" => Some(Self::Png), "image/jpeg" => Some(Self::Jpeg), _ => None }
    }

    fn mime(self) -> &'static str {
        match self { Self::Png => "image/png", Self::Jpeg => "image/jpeg" }
    }

    fn extension(self) -> &'static str {
        match self { Self::Png => "png", Self::Jpeg => "jpg" }
    }

    fn plausible(self, bytes: &[u8]) -> bool {
        match self { Self::Png => png(bytes), Self::Jpeg => jpeg(bytes) }
    }
}

/// Bounded structural PNG/JPEG check, not a pixel decoder or license assessment.
pub fn recognize_raster_envelope(media_type: &str, bytes: &[u8]) -> bool {
    Raster::from_mime(media_type).is_some_and(|raster| raster.plausible(bytes))
}

fn dimensions_ok(w: u32, h: u32) -> bool {
    (1..=16384).contains(&w) && (1..=16384).contains(&h)
        && u64::from(w) * u64::from(h) <= 64_000_000
}

// Validate basic raster container structure (not a full pixel decoder).
fn png(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") { return false; }
    let mut chunks = &bytes[8..];
    let mut header = false;
    let mut pixels = false;
    while chunks.len() >= 12 {
        let len = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
        if len > chunks.len() - 12 { return false; }
        let data = &chunks[8..8 + len];
        match &chunks[4..8] {
            b"IHDR" if !header && len == 13 => {
                let w = u32::from_be_bytes(data[..4].try_into().unwrap());
                let h = u32::from_be_bytes(data[4..8].try_into().unwrap());
                if !dimensions_ok(w, h) { return false; }
                header = true;
            }
            b"IDAT" if header => pixels |= len != 0,
            b"IEND" => return header && pixels && len == 0 && chunks.len() == 12,
            b"IHDR" | b"IDAT" => return false,
            _ if header => {}
            _ => return false,
        }
        chunks = &chunks[12 + len..];
    }
    false
}

fn jpeg(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) { return false; }
    let mut segments = &bytes[2..];
    let mut frame = false;
    while segments.len() >= 4 {
        if segments[0] != 0xff { return false; }
        let Some(marker) = segments.iter().position(|&b| b != 0xff) else { return false; };
        let tag = segments[marker];
        segments = &segments[marker + 1..];
        if segments.len() < 2 || matches!(tag, 0 | 0xd0..=0xd9 | 1) { return false; }
        let len = u16::from_be_bytes(segments[..2].try_into().unwrap()) as usize;
        if len < 2 || len > segments.len() { return false; }
        match tag {
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                if frame || len < 8 { return false; }
                let h = u16::from_be_bytes(segments[3..5].try_into().unwrap());
                let w = u16::from_be_bytes(segments[5..7].try_into().unwrap());
                if !dimensions_ok(w.into(), h.into()) { return false; }
                frame = true;
            }
            0xda => return frame && len >= 6 && segments.len() > len + 2,
            _ => {}
        }
        segments = &segments[len..];
    }
    false
}

struct Declared {
    id: String,
    raster: Raster,
}

pub(super) struct Collector {
    declared: BTreeMap<String, Declared>,
    cover: Option<String>,
    loaded: BTreeMap<String, Option<String>>,
    assets: Vec<EpubArtAsset>,
    manifest: EpubArtManifest,
    expanded: u64,
    placements_seen: usize,
    caption_bytes: usize,
}

impl Collector {
    pub(super) fn new(bytes: &[u8], opf_dir: &str) -> Result<Self, IngestError> {
        let mut r = Reader::from_reader(bytes);
        let mut buf = Vec::new();
        let mut depth = 0usize;
        let mut manifest_at = None;
        let mut metadata_at = None;
        let mut ids = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut declared = BTreeMap::new();
        let mut cover_v3 = BTreeSet::new();
        let mut cover_v2 = BTreeSet::new();
        loop {
            match r.read_event_into(&mut buf) {
                Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                    let starts = matches!(&event, Event::Start(_));
                    let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                    match e.local_name().as_ref() {
                        b"manifest" if depth == 1 && starts => manifest_at = Some(depth + 1),
                        b"metadata" if depth == 1 && starts => metadata_at = Some(depth + 1),
                        b"item" if manifest_at == Some(depth) => {
                            let Some(id) = attr_val(&e, b"id").filter(|x| !x.is_empty() && x.len() <= MAX_METADATA) else {
                                return Err(issue("EPUB 资源登记 ID 无效"));
                            };
                            let href = attr_val(&e, b"href").ok_or_else(|| issue("EPUB 资源登记缺少 href"))?;
                            let member = resolve_member(opf_dir, &href);
                            if ids.insert(id.clone(), member.clone()).is_some() {
                                return Err(issue("EPUB 资源登记 ID 重复"));
                            }
                            if attr_val(&e, b"properties").is_some_and(|p| p.split_ascii_whitespace().any(|s| s == "cover-image")) {
                                cover_v3.insert(id.clone());
                            }
                            if let Some(member) = member {
                                if !seen.insert(member.clone()) { return Err(issue("EPUB 资源登记路径重复")); }
                                if let Some(raster) = attr_val(&e, b"media-type").and_then(|m| Raster::from_mime(&m)) {
                                    declared.insert(member, Declared { id, raster });
                                }
                            }
                        }
                        b"meta" if metadata_at == Some(depth) && attr_val(&e, b"name").as_deref() == Some("cover") => {
                            if let Some(id) = attr_val(&e, b"content").filter(|x| !x.is_empty() && x.len() <= MAX_METADATA) {
                                cover_v2.insert(id);
                            }
                        }
                        _ => {}
                    }
                    depth += usize::from(starts);
                }
                Ok(Event::End(_)) => {
                    if manifest_at == Some(depth) { manifest_at = None; }
                    if metadata_at == Some(depth) { metadata_at = None; }
                    depth = depth.saturating_sub(1);
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(issue(format!("EPUB 图片登记 XML 无效：{e}"))),
                _ => {}
            }
            buf.clear();
        }
        let mut manifest = EpubArtManifest { version: 1, ..EpubArtManifest::default() };
        let cover_ids = if cover_v3.is_empty() { &cover_v2 } else { &cover_v3 };
        let cover = if cover_ids.len() == 1 {
            let chosen = ids.get(cover_ids.iter().next().unwrap()).and_then(Clone::clone);
            if chosen.is_none() { manifest.omitted.insert("invalid_cover", 1); }
            chosen
        } else {
            if cover_ids.len() > 1 { manifest.omitted.insert("ambiguous_cover", 1); }
            None
        };
        Ok(Self { declared, cover, loaded: BTreeMap::new(), assets: Vec::new(), manifest,
            expanded: 0, placements_seen: 0, caption_bytes: 0 })
    }

    fn omit(&mut self, reason: &'static str) {
        *self.manifest.omitted.entry(reason).or_default() += 1;
    }

    fn load<R: Read + Seek>(&mut self, archive: &mut ZipArchive<R>, member: &str) -> Result<Option<String>, IngestError> {
        if let Some(cached) = self.loaded.get(member) { return Ok(cached.clone()); }
        let Some(Declared { id, raster }) = self.declared.get(member) else {
            self.omit("not_declared_supported_raster");
            return Ok(None);
        };
        let mut input = match archive.by_name(member) {
            Ok(input) => input,
            Err(zip::result::ZipError::FileNotFound) => {
                self.omit("missing_member");
                self.loaded.insert(member.into(), None);
                return Ok(None);
            }
            Err(err) => return Err(issue(format!("EPUB 无法打开图片：{err}"))),
        };
        let limit = MAX_IMAGE.min(MAX_ART - self.expanded);
        if input.size() > limit { return Err(issue("EPUB 图片解压大小超过上限")); }
        let mut bytes = Vec::new();
        (&mut input).take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit { return Err(issue("EPUB 图片解压大小超过上限")); }
        self.expanded += bytes.len() as u64;
        if !raster.plausible(&bytes) {
            self.omit("invalid_raster");
            self.loaded.insert(member.into(), None);
            return Ok(None);
        }
        let filename = format!("image-{:04}.{}", self.assets.len() + 1, raster.extension());
        self.manifest.images.push(EpubArtImage {
            filename: filename.clone(), source_member: member.into(), manifest_id: id.clone(),
            media_type: raster.mime(), bytes: bytes.len(), blake3: content_fingerprint(&bytes),
        });
        self.assets.push(EpubArtAsset { filename: filename.clone(), bytes });
        self.loaded.insert(member.into(), Some(filename.clone()));
        Ok(Some(filename))
    }

    // Called only for the effective source spine in document order.
    pub(super) fn document<R: Read + Seek>(
        &mut self, archive: &mut ZipArchive<R>, spine_index: usize, source: &str, bytes: &[u8],
    ) -> Result<(), IngestError> {
        let mut r = NsReader::from_reader(bytes);
        let mut buf = Vec::new();
        let mut depth = 0usize;
        let mut body_at = None;
        let mut ignored_at = None;
        let mut image_index = 0usize;
        let mut figure = None::<Figure>;
        const INLINE_CAPTION: &[&[u8]] = &[
            b"a", b"abbr", b"b", b"bdi", b"bdo", b"cite", b"code", b"em",
            b"i", b"mark", b"q", b"s", b"small", b"span", b"strong", b"sub", b"sup", b"u",
        ];
        loop {
            match r.read_event_into(&mut buf) {
                Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                    let starts = matches!(&event, Event::Start(_));
                    let (Event::Start(e) | Event::Empty(e)) = event else { unreachable!() };
                    let local = e.local_name();
                    let mut direct_figure_image = false;
                    if body_at.is_some() && ignored_at.is_none() {
                        if let Some(f) = &mut figure {
                            let direct = depth == f.depth;
                            match local.as_ref() {
                                b"figure" => f.ambiguous = true,
                                b"img" => {
                                    f.image_count += 1;
                                    direct_figure_image = direct && xhtml_element(&r, &e, &[b"img"]);
                                    if !direct_figure_image || f.caption_depth.is_some() {
                                        f.ambiguous = true;
                                    }
                                }
                                b"figcaption" => {
                                    f.caption_count += 1;
                                    if direct && starts && xhtml_element(&r, &e, &[b"figcaption"])
                                        && f.caption_count == 1 {
                                        f.caption_depth = Some(depth + 1);
                                    } else {
                                        f.ambiguous = true;
                                    }
                                }
                                b"br" if f.caption_depth.is_some() && xhtml_element(&r, &e, &[b"br"]) => f.append(Some(" ")),
                                _ if f.caption_depth.is_some() && !xhtml_element(&r, &e, INLINE_CAPTION) => {
                                    f.ambiguous = true;
                                }
                                _ => {}
                            }
                        } else if starts && xhtml_element(&r, &e, &[b"figure"]) {
                            figure = Some(Figure { depth: depth + 1, ..Default::default() });
                        }
                    }
                    match local.as_ref() {
                        b"body" if depth == 1 && starts => body_at = Some(depth + 1),
                        b"script" | b"style" | b"template" | b"svg" | b"math" if starts && ignored_at.is_none() => {
                            ignored_at = Some(depth + 1);
                        }
                        b"img" if body_at.is_some() && ignored_at.is_none() => {
                            let ix = image_index;
                            image_index += 1;
                            self.placements_seen += 1;
                            if self.placements_seen > MAX_PLACEMENTS {
                                return Err(issue("EPUB 图片引用数超过上限"));
                            }
                            let src = attr_val(&e, b"src").and_then(|h| resolve_member(parent_dir(source), &h));
                            if let Some(src) = src {
                                if let Some(filename) = self.load(archive, &src)? {
                                    if direct_figure_image {
                                        if let Some(figure) = &mut figure { figure.image_index = Some(ix); }
                                    }
                                    self.manifest.placements.push(EpubArtPlacement {
                                        spine_index, source_member: source.into(), image_index: ix, filename,
                                        source_id: attr_val(&e, b"id").filter(|s| s.len() <= MAX_METADATA),
                                        alt: attr_val(&e, b"alt").filter(|s| s.len() <= MAX_METADATA),
                                    });
                                }
                            } else { self.omit("non_local_or_invalid_reference"); }
                        }
                        _ => {}
                    }
                    depth += usize::from(starts);
                }
                Ok(Event::Text(t)) => {
                    if let Some(f) = &mut figure { f.append(t.unescape().ok().as_deref()); }
                }
                Ok(Event::CData(t)) => {
                    if let Some(f) = &mut figure { f.append(std::str::from_utf8(t.as_ref()).ok()); }
                }
                Ok(Event::End(_)) => {
                    if let Some(f) = &mut figure {
                        if f.caption_depth == Some(depth) { f.caption_depth = None; }
                    }
                    if figure.as_ref().is_some_and(|f| f.depth == depth) {
                        let f = figure.take().unwrap();
                        if !f.ambiguous && f.image_count == 1 && f.caption_count == 1 {
                            if let Some(image_index) = f.image_index {
                                let source_text = normalize_xhtml_flow(&f.caption);
                                if !source_text.is_empty() && self.caption_bytes + source_text.len() <= MAX_CAPTION_TOTAL {
                                    self.caption_bytes += source_text.len();
                                    self.manifest.captions.push(EpubArtCaption {
                                        spine_index, image_index, source_text, status: "source_declared_unverified",
                                    });
                                }
                            }
                        }
                    }
                    if body_at == Some(depth) { body_at = None; }
                    if ignored_at == Some(depth) { ignored_at = None; }
                    depth = depth.saturating_sub(1);
                }
                Ok(Event::Eof) => return Ok(()),
                Err(e) => return Err(issue(format!("EPUB 图片定位 XML 无效：{e}"))),
                _ => {}
            }
            buf.clear();
        }
    }

    pub(super) fn finish<R: Read + Seek>(mut self, archive: &mut ZipArchive<R>) -> Result<(EpubArtManifest, Vec<EpubArtAsset>), IngestError> {
        if let Some(member) = self.cover.take() { self.manifest.cover = self.load(archive, &member)?; }
        Ok((self.manifest, self.assets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};
    use zip::write::SimpleFileOptions;

    const PNG: &[u8] = &[
        137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,6,0,0,0,31,21,196,137,
        0,0,0,13,73,68,65,84,8,215,99,248,207,192,240,31,0,5,0,1,255,137,153,61,29,
        0,0,0,0,73,69,78,68,174,66,96,130,
    ];

    fn fixture(name: &str, opf: &str, first: &str, bad: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("abf-epub-art-{}-{name}.epub", std::process::id()));
        let mut zip = zip::ZipWriter::new(File::create(&p).unwrap());
        let container = br#"<container><rootfiles><rootfile full-path="ops/b.opf"/></rootfiles></container>"#;
        let last = br#"<html><body><img src="art/hero.png" alt=""/><p>Last</p></body></html>"#;
        for (member, body) in [
            ("META-INF/container.xml", container.as_slice()), ("ops/b.opf", opf.as_bytes()),
            ("ops/z.xhtml", first.as_bytes()), ("ops/a.xhtml", last.as_slice()),
            ("ops/art/hero.png", PNG), ("ops/art/bad.png", bad), ("ops/art/undeclared.png", PNG),
        ] {
            zip.start_file(member, SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        p
    }

    const OPF: &str = r#"<package><metadata><title>Art</title></metadata><manifest>
        <item id="last" href="a.xhtml" media-type="application/xhtml+xml"/>
        <item id="first" href="z.xhtml" media-type="application/xhtml+xml"/>
        <item id="hero" href="art/hero.png" media-type="image/png" properties="cover-image"/>
        <item id="bad" href="art/bad.png" media-type="image/png"/>
        <item id="lost" href="art/missing.jpg" media-type="image/jpeg"/>
    </manifest><spine><itemref idref="first"/><itemref idref="last"/></spine></package>"#;

    #[test]
    fn exact_bytes_cover_and_ordered_spine_placements() {
        let p = fixture("spine", OPF, r#"<html><head><img src="art/hero.png"/></head><body>
          <p>First</p><img id="art" alt="A &amp; B" src="art/hero.png"/>
          <img src="https://example.invalid/x"/><img src="art/undeclared.png"/>
          <img src="art/missing.jpg"/><img src="art/bad.png"/>
          <template><img src="art/hero.png"/></template><img src="art/hero.png"/>
          </body></html>"#, b"Not PNG");
        let bundle = super::super::read_epub_art(&p).unwrap();
        assert_eq!(bundle.book, super::super::normalize_epub(&p).unwrap());
        assert_eq!(bundle.assets.len(), 1);
        assert_eq!(bundle.assets[0].bytes, PNG);
        assert_eq!(bundle.manifest.cover.as_deref(), Some("image-0001.png"));
        let first = &bundle.manifest.images[0];
        assert_eq!(first.blake3, content_fingerprint(PNG));
        assert_eq!(first.source_member, "ops/art/hero.png");
        let placements = &bundle.manifest.placements;
        assert_eq!(placements.iter().map(|p| (p.spine_index, p.image_index)).collect::<Vec<_>>(),
            [(0, 0), (0, 5), (1, 0)]);
        assert_eq!(placements[0].alt.as_deref(), Some("A & B"));
        assert_eq!(placements[0].source_id.as_deref(), Some("art"));
        assert_eq!(placements[1].alt, None);
        assert_eq!(placements[2].alt.as_deref(), Some(""));
        assert_eq!(bundle.manifest.omitted.values().sum::<usize>(), 4);
        assert_eq!(bundle.manifest.omitted["invalid_raster"], 1);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn preserves_unambiguous_source_figure_captions_by_image_occurrence() {
        let body = format!(r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:x="urn:foreign"><body>
          <p>Body prose is not a caption.</p>
          <figure><img src="art/hero.png" alt="Description A"/>
            <figcaption>Plate <em>A</em> &amp; detail. <small>Source credit A.</small></figcaption>
          </figure>
          <figure><figcaption>Plate&#160;B. <small>Source credit B.</small></figcaption><img src="art/hero.png" alt=""/></figure>
          <figure><img src="art/hero.png"/><img src="https://example.invalid/not-used"/><figcaption>Two images</figcaption></figure>
          <x:figure><img src="art/hero.png"/><figcaption>Foreign grouping</figcaption></x:figure>
          <figure><img src="https://example.invalid/omitted"/><figcaption>No local image</figcaption></figure>
          <figure><figure><img src="art/hero.png"/><figcaption>Nested figure</figcaption></figure></figure>
          <figure><img src="art/hero.png"/><x:figcaption>Foreign caption</x:figcaption></figure>
          <figure><img src="art/hero.png"/><figcaption>First</figcaption><figcaption>Second</figcaption></figure>
          <figure><img src="art/hero.png"/><figcaption><em>{}</em></figcaption></figure>
          <figure><img src="art/hero.png"/><figcaption><script>not shown</script>Unsafe mixed markup</figcaption></figure>
        </body></html>"#, "x".repeat(MAX_METADATA + 1));
        let p = fixture("captions", OPF, &body, b"unused");
        let before = std::fs::read(&p).unwrap();
        let bundle = super::super::read_epub_art(&p).unwrap();
        assert_eq!(bundle.assets.len(), 1);
        assert_eq!(bundle.assets[0].bytes, PNG);
        assert_eq!(bundle.manifest.captions.iter().map(|c| (c.spine_index, c.image_index, c.source_text.as_str(), c.status))
            .collect::<Vec<_>>(), [
            (0, 0, "Plate A & detail. Source credit A.", "source_declared_unverified"),
            (0, 1, "Plate\u{a0}B. Source credit B.", "source_declared_unverified"),
        ]);
        let placements = &bundle.manifest.placements;
        assert_eq!(placements[0].filename, placements[1].filename);
        assert_eq!(placements[0].alt.as_deref(), Some("Description A"));
        assert_eq!(placements[1].alt.as_deref(), Some(""));
        assert_eq!(std::fs::read(&p).unwrap(), before);
        assert_eq!(bundle.book, super::super::normalize_epub(&p).unwrap());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn ambiguous_or_oversized_art_rejected() {
        let duplicate = OPF.replace("</manifest>",
            r#"<item id="dupe" href="art/hero.png" media-type="image/png"/></manifest>"#);
        let p = fixture("duplicate", &duplicate, "<html><body/></html>", b"bad");
        assert!(super::super::read_epub_art(&p).unwrap_err().to_string().contains("路径重复"));
        std::fs::remove_file(p).unwrap();
        let p = fixture("oversized", OPF, r#"<html><body><img src="art/bad.png"/></body></html>"#,
            &vec![0; MAX_IMAGE as usize + 1]);
        assert!(super::super::read_epub_art(&p).unwrap_err().to_string().contains("解压大小"));
        std::fs::remove_file(p).unwrap();
    }
}
