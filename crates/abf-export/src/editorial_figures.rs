//! Exact approved local JPEG and explicit reflowable figure anchors.
//! Each exact approved original has an independent anchor and provenance policy.

use abf_ir::{content_fingerprint, Block, BlockKind, Book};
use abf_layout::LayoutSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{escape_html, html::chapter_note_plan, ExportError};

const MET_70033_BYTES: usize = 768_168;
/// Published provenance for the local original. The runtime byte identity also
/// needs the BLAKE3 pin computed from these SHA-256-verified exact local bytes.
pub const MET_70033_SOURCE_SHA256: &str =
    "6e67d6d230a544a03fb9b59618591a0ef75880ffcaf6c67873e0d7d3c491b095";
// Independently derived by existing abf_ir BLAKE3 from the SHA-256-verified original.
const MET_70033_BLAKE3: &str = "931c85e61c330fb20d376c208f5bb770ad176c2aeb7b17cd09eff912f2f6c42f";
pub const MET_54400_SOURCE_SHA256: &str =
    "ccbe9fc76e09a0f83688bfd51c8be8acf5e83ba84626ff2769bed097818af578";
const MET_54400_BLAKE3: &str = "4b39316dd21545f39417a731de405fe046f4e92564dace59e870e1b44e7977cd";

pub const MIN_ZHEN_PRINT_BYTES: u64 = 5_080_992;
pub const MIN_ZHEN_PRINT_SOURCE_SHA256: &str = "fc8a792a9f9e47c04b43efffd7ce263a18a72019e1e901cc977995c0031577b3";
pub const CHURCH_FERN_SCREEN_BYTES: u64 = 70_736;
pub const CHURCH_FERN_SCREEN_SHA256: &str = "f31a3c55233c36e3e69705dbd649318fd225c5769660730d04998bd276b520e6";
const CHURCH_FERN_SCREEN_BLAKE3: &str = "1b4d575e896e73d63da3e36f195de96d314ec263437b2463b95d8f89712bd823";
const MIN_ZHEN_PRINT_BLAKE3: &str = "314d817a5c0a1ecbda30ce0f93123de7423dcf4104cf6a47e3d79eb4e31154dc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApprovedMetFigure {
    Waves70033,
    Fans54400,
    ClevelandMinZhen1985714,
    CooperHewittFern1917431BScreen,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerifiedFigureCredit {
    pub label: &'static str,
    pub source_url: &'static str,
}
impl From<ApprovedMetFigure> for VerifiedFigureCredit {
    fn from(asset: ApprovedMetFigure) -> Self {
        Self { label: asset.credit(), source_url: asset.source_url() }
    }
}
impl ApprovedMetFigure {
    fn key(self) -> &'static str {
        match self {
            Self::Waves70033 => "met-70033",
            Self::Fans54400 => "met-54400",
            Self::ClevelandMinZhen1985714 => "cma-1985.71.4",
            Self::CooperHewittFern1917431BScreen => "smithsonian-1917-4-431-b-screen",
        }
    }
    fn fingerprint(self) -> &'static str {
        match self {
            Self::Waves70033 => MET_70033_BLAKE3,
            Self::Fans54400 => MET_54400_BLAKE3,
            Self::ClevelandMinZhen1985714 => MIN_ZHEN_PRINT_BLAKE3,
            Self::CooperHewittFern1917431BScreen => CHURCH_FERN_SCREEN_BLAKE3,
        }
    }
    pub(crate) fn credit(self) -> &'static str {
        match self {
            Self::Waves70033 => "Stencil with Pattern of Waves · The Metropolitan Museum of Art, 53.101.50 · Gift of Clarence McKenzie Lewis, 1953 · CC0 1.0",
            Self::CooperHewittFern1917431BScreen => "Frederic Edwin Church, Botanical Sketch of Ferns, Jamaica, August 1865. Cooper Hewitt, Smithsonian Design Museum, Gift of Louis P. Church, 1917-4-431-b. Museum screen JPEG (980 × 575 px; CC0 1.0).",
            Self::ClevelandMinZhen1985714 => "Min Zhen (閔貞), Landscape after Mi Fu, 1788. Cleveland Museum of Art, John L. Severance Fund, 1985.71.4. Museum print JPEG (CC0 1.0).",
            Self::Fans54400 => "Two Fan Designs: Plum Blossom and Wave · Totoya Hokkei · The Metropolitan Museum of Art, JP1812 · H. O. Havemeyer Collection, Bequest of Mrs. H. O. Havemeyer, 1929 · CC0 1.0",
        }
    }
    pub(crate) fn source_url(self) -> &'static str {
        match self {
            Self::Waves70033 => "https://www.metmuseum.org/art/collection/search/70033",
            Self::Fans54400 => "https://www.metmuseum.org/art/collection/search/54400",
            Self::ClevelandMinZhen1985714 => "https://www.clevelandart.org/art/1985.71.4",
            Self::CooperHewittFern1917431BScreen => "https://access.si.edu/object/chndm_1917-4-431-b",
        }
    }
}

fn verified_figure(bytes: &[u8], whole_book: bool) -> Result<ApprovedMetFigure, ExportError> {
    let invalid = || {
        ExportError::Layout(
            "Editorial figure: expected the exact locally verified JPEG for this export role".into(),
        )
    };
    let asset = match bytes.len() {
        MET_70033_BYTES => ApprovedMetFigure::Waves70033,
        3_507_546 => ApprovedMetFigure::Fans54400,
        n if whole_book && n as u64 == CHURCH_FERN_SCREEN_BYTES => ApprovedMetFigure::CooperHewittFern1917431BScreen,
        n if whole_book && n as u64 == MIN_ZHEN_PRINT_BYTES => ApprovedMetFigure::ClevelandMinZhen1985714,
        _ => return Err(invalid()),
    };
    if !bytes.starts_with(b"\xff\xd8\xff")
        || !bytes.ends_with(b"\xff\xd9")
        || content_fingerprint(bytes) != asset.fingerprint()
    {
        return Err(invalid());
    }
    Ok(asset)
}

/// Match the caller's explicitly declared local asset key to the actual verified bytes.
pub fn met_figure_asset_key(bytes: &[u8]) -> Result<&'static str, ExportError> {
    verified_figure(bytes, false).map(ApprovedMetFigure::key)
}

/// Exact whole-book body figure key, independent of the chapter opener registry.
pub fn whole_book_figure_asset_key(bytes: &[u8]) -> Result<&'static str, ExportError> {
    verified_figure(bytes, true).map(ApprovedMetFigure::key)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureCaption {
    Text(String),
    Omitted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FigurePlacement {
    pub chapter_id: String,
    /// Zero-based index into the complete author IR, including note definitions.
    pub block_index: usize,
    pub block_fingerprint: String,
    pub alt: String,
    /// Mandatory decision: nonblank plain text or explicitly omitted.
    pub caption: FigureCaption,
}

/// Exact local JPEG and source-bound placements, never a URL. The legacy Met
/// entry point remains Met-only; whole-book rendering also permits registered archives.
pub struct MetFigureEdition<'a> {
    pub bytes: &'a [u8],
    pub placements: &'a [FigurePlacement],
}

/// One authored, visible prose companion immediately after a reviewed plate.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialPlateCommentary {
    pub chapter_id: String,
    pub block_index: usize,
    pub block_fingerprint: String,
}

pub(crate) struct PreparedFigures<'a> {
    pub path: String,
    pub bytes: &'a [u8],
    pub texture: Option<&'a [u8]>,
    pub asset: ApprovedMetFigure,
    compact_scene_credit: bool,
    editorial_pair: Option<(usize, usize, usize)>,
    by_block: BTreeMap<(usize, usize), &'a FigurePlacement>,
}

fn field(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

/// Identifies the exact meaning-bearing block; excludes disk/source offsets
/// but changes for a kind, heading level, text or translation change.
pub fn figure_block_fingerprint(block: &Block) -> String {
    let (kind, level) = match block.kind {
        BlockKind::Heading { level } => ("heading", level),
        BlockKind::Paragraph => ("paragraph", 0),
        BlockKind::Quote => ("quote", 0),
        BlockKind::Separator => ("separator", 0),
        BlockKind::Verse => ("verse", 0),
        BlockKind::Dialogue => ("dialogue", 0),
        BlockKind::StageDirection => ("stage-direction", 0),
        BlockKind::Exercise => ("exercise", 0),
        BlockKind::KnowledgeBox => ("knowledge-box", 0),
        BlockKind::Sidebar => ("sidebar", 0),
    };
    let mut value = b"abf-figure-block-v1\0".to_vec();
    field(&mut value, kind.as_bytes());
    value.push(level);
    field(&mut value, block.text.as_bytes());
    if let Some(ref translation) = block.translation {
        value.push(1);
        field(&mut value, translation.as_bytes());
    } else {
        value.push(0);
    }
    content_fingerprint(&value)
}

fn valid_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max
        && !text.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{fffe}' | '\u{ffff}' | '\u{2028}' | '\u{2029}')
        })
}

/// Checks the exact authorized local asset, stable block anchors and accessibility
/// fields without creating artifacts. Pass the same settings as actual export.
pub fn validate_met_figure_edition(
    book: &Book,
    settings: &LayoutSettings,
    selection: &MetFigureEdition<'_>,
) -> Result<(), ExportError> {
    PreparedFigures::new(book, settings, selection).map(|_| ())
}

/// Non-writing validator for exactly the body figures supported in a whole-book edition.
pub fn validate_whole_book_figures(
    book: &Book,
    settings: &LayoutSettings,
    selection: &MetFigureEdition<'_>,
) -> Result<(), ExportError> {
    PreparedFigures::new_whole_book(book, settings, selection).map(|_| ())
}

pub(crate) fn validate_whole_book_figures_for_profile(
    book: &Book,
    settings: &LayoutSettings,
    selection: &MetFigureEdition<'_>,
    profile: &str,
) -> Result<(), ExportError> {
    PreparedFigures::new_whole_book(book, settings, selection)?.validate_profile(profile)
}

impl<'a> PreparedFigures<'a> {
    pub(crate) fn new(
        book: &Book,
        settings: &LayoutSettings,
        selection: &'a MetFigureEdition<'a>,
    ) -> Result<Self, ExportError> {
        Self::prepare(book, settings, selection, false)
    }

    pub(crate) fn new_whole_book(
        book: &Book,
        settings: &LayoutSettings,
        selection: &'a MetFigureEdition<'a>,
    ) -> Result<Self, ExportError> {
        Self::prepare(book, settings, selection, true)
    }

    fn prepare(
        book: &Book,
        settings: &LayoutSettings,
        selection: &'a MetFigureEdition<'a>,
        whole_book: bool,
    ) -> Result<Self, ExportError> {
        let invalid = |why: &str| ExportError::Layout(format!("Editorial figure: {why}"));
        if !(1..=64).contains(&selection.placements.len()) {
            return Err(invalid("declare one to 64 explicit figure placements"));
        }
        let asset = verified_figure(selection.bytes, whole_book)?;
        let mut by_block = BTreeMap::new();
        let mut chapters = BTreeMap::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            if chapters.insert(chapter.id.as_str(), index).is_some() {
                return Err(invalid("chapter IDs must be unique"));
            }
        }
        // Build each chapter's real visible-block projection at most once.
        let mut visible = BTreeMap::new();
        for placement in selection.placements {
            if !valid_text(&placement.chapter_id, 256)
                || !valid_text(&placement.alt, 500)
                || matches!(&placement.caption, FigureCaption::Text(text) if !valid_text(text, 1000))
            {
                return Err(invalid(
                    "chapter id, alternative text or caption is invalid",
                ));
            }
            let chapter_index = *chapters
                .get(placement.chapter_id.as_str())
                .ok_or_else(|| invalid("unknown chapter id"))?;
            let chapter = &book.chapters[chapter_index];
            let actual = visible.entry(chapter_index).or_insert_with(|| {
                match asset {
                    ApprovedMetFigure::Waves70033 => figure_anchor_candidates(chapter, settings),
                    ApprovedMetFigure::ClevelandMinZhen1985714 | ApprovedMetFigure::CooperHewittFern1917431BScreen => archival_figure_anchor_candidates(chapter, settings),
                    ApprovedMetFigure::Fans54400 => {
                        scene_figure_anchor_candidates(chapter, settings)
                    }
                }
                .into_iter()
                .collect::<BTreeMap<_, _>>()
            });
            let block = actual
                .get(&placement.block_index)
                .ok_or_else(|| invalid("anchor is not a visible manuscript block"))?;
            if figure_block_fingerprint(block) != placement.block_fingerprint
                || by_block
                    .insert((chapter_index, placement.block_index), placement)
                    .is_some()
            {
                return Err(invalid("stale or duplicate block anchor"));
            }
        }
        Ok(Self {
            path: format!("images/figure-{}.jpg", asset.fingerprint()),
            bytes: selection.bytes,
            texture: None,
            asset,
            compact_scene_credit: false,
            editorial_pair: None,
            by_block,
        })
    }

    pub(crate) fn bind_editorial_pair(
        &mut self, book: &Book, settings: &abf_layout::LayoutSettings, pair: &EditorialPlateCommentary,
    ) -> Result<(), ExportError> {
        let reject = |why: &str| ExportError::Layout(format!("Editorial plate commentary: {why}"));
        if settings.vertical || !self.is_archival() || self.by_block.len() != 1 {
            return Err(reject("requires the exact Min Zhen archival body plate and one placement"));
        }
        let (&(chapter_index, image_after), placement) = self.by_block.iter().next()
            .ok_or_else(|| reject("missing plate"))?;
        let chapter = &book.chapters[chapter_index];
        if chapter.id != pair.chapter_id || image_after.checked_add(1) != Some(pair.block_index) {
            return Err(reject("must identify the authored block immediately after the selected plate anchor"));
        }
        if !matches!(&placement.caption, FigureCaption::Text(body) if body.chars().count() <= 120) {
            return Err(reject("requires an authored plate caption of at most 120 characters"));
        }
        let block = crate::html::chapter_note_plan(chapter, settings).body_blocks.into_iter()
            .find_map(|(index, block)| (index == pair.block_index).then_some(block))
            .ok_or_else(|| reject("companion is not visible body content"))?;
        if block.kind != BlockKind::Paragraph || block.translation.is_some()
            || !block.span.is_some_and(|span| !span.is_empty()) || block.text.trim().is_empty()
            || block.text.chars().count() > 180 || figure_block_fingerprint(block) != pair.block_fingerprint
        {
            return Err(reject("companion must be the exact authored prose block of at most 180 characters"));
        }
        self.editorial_pair = Some((chapter_index, image_after, pair.block_index));
        Ok(())
    }

    pub(crate) fn starts_editorial_pair(&self, chapter: usize, block: usize) -> bool {
        self.editorial_pair.is_some_and(|(ch, start, _)| ch == chapter && start == block)
    }

    pub(crate) fn ends_editorial_pair(&self, chapter: usize, block: usize) -> bool {
        self.editorial_pair.is_some_and(|(ch, _, end)| ch == chapter && end == block)
    }

    pub(crate) fn use_compact_scene_credit(&mut self) {
        self.compact_scene_credit = true;
    }

    pub(crate) fn validate_profile(&self, profile: &str) -> Result<(), ExportError> {
        if self.is_screen_study() && !matches!(profile, "learning-objectives" | "scholarly-reader") {
            return Err(ExportError::Layout("Editorial figure: the Smithsonian screen study is limited to learning or scholarly whole-book EPUB profiles".into()));
        }
        Ok(())
    }

    pub(crate) fn is_screen_study(&self) -> bool {
        self.asset == ApprovedMetFigure::CooperHewittFern1917431BScreen
    }

    pub(crate) fn is_archival(&self) -> bool {
        self.asset == ApprovedMetFigure::ClevelandMinZhen1985714
    }

    pub(crate) fn single_archival_placement(&self) -> Option<(usize, usize, &FigurePlacement)> {
        if !self.is_archival() || self.by_block.len() != 1 { return None; }
        let (&(chapter, block), &placement) = self.by_block.first_key_value()?;
        Some((chapter, block, placement))
    }

    pub(crate) fn gallery_captions(&self) -> impl Iterator<Item = (usize, usize, &str)> + '_ {
        self.by_block.iter().filter_map(|(&(chapter, block), placement)| match &placement.caption {
            FigureCaption::Text(text) => Some((chapter, block, text.as_str())),
            FigureCaption::Omitted => None,
        })
    }

    pub(crate) fn after_block(&self, chapter: usize, block: usize, companion: bool, compact_waves_credit: bool) -> Option<String> {
        let placement = self.by_block.get(&(chapter, block))?;
        let (caption, caption_class) = match &placement.caption {
            FigureCaption::Text(s) if companion => (
                format!("<span class=\"abf-author-figure-caption\">{}</span><br/>", escape_html(s)),
                " class=\"abf-caption-companion\"",
            ),
            FigureCaption::Text(s) => (format!("{}<br/>", escape_html(s)), ""),
            FigureCaption::Omitted => (String::new(), ""),
        };
        let (scene_class, on_page_credit) = match self.asset {
            ApprovedMetFigure::Fans54400 if self.compact_scene_credit => (
                " abf-scene-plate", "Totoya Hokkei · The Met · JP1812 · CC0 1.0"
            ),
            ApprovedMetFigure::Fans54400 => (" abf-scene-plate", self.asset.credit()),
            ApprovedMetFigure::Waves70033 if compact_waves_credit => ("", "The Metropolitan Museum of Art · 53.101.50 · CC0 1.0"),
            ApprovedMetFigure::Waves70033 => ("", self.asset.credit()),
            ApprovedMetFigure::ClevelandMinZhen1985714 => (" abf-archival-plate", "閔貞 · Cleveland Museum of Art"),
            ApprovedMetFigure::CooperHewittFern1917431BScreen => (" abf-screen-study-plate", "Frederic Edwin Church · Smithsonian · 1865"),
        };
        Some(format!(
            r#"<figure class="abf-editorial-figure{scene_class}"><img src="../{}" alt="{}" width="{FIGURE_UNSTYLED_WIDTH}"/><figcaption{caption_class}>{caption}<small>{}</small></figcaption></figure>"#,
            self.path,
            escape_html(&placement.alt),
            escape_html(on_page_credit),
        ))
    }
}

/// No figure disappearance under a stylesheet-off reading environment.
// Width-only HTML fallback fits a 320px reader with its ordinary figure inset and scrollbar.
// Keep the intrinsic image ratio; CSS-capable readers use the existing responsive styles.
pub(crate) const FIGURE_UNSTYLED_WIDTH: usize = 240;

// The original figure and authored prose stay in unmodified lexical order.
pub(crate) const EDITORIAL_PLATE_COMPANION_CSS: &str = r#"
.abf-candidate-editorial-spread > .abf-editorial-plate-companion > .abf-paragraph { margin:.55em 0 .88em; text-indent:0; overflow-wrap:anywhere; }
@supports (column-span:all) and (display:grid) and (width:min(100%,16em)) {
 @media screen and (min-width:46em) {
  .abf-candidate-editorial-spread > .abf-editorial-plate-companion {
   column-span:all; display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,16em),1fr));
   align-items:start; gap:.9em 1.35em; margin:1.3em 0 1.7em;
  }
  .abf-candidate-editorial-spread > .abf-editorial-plate-companion > .abf-editorial-figure { margin:0; min-width:0; max-width:100%; }
  .abf-candidate-editorial-spread > .abf-editorial-plate-companion > .abf-paragraph { margin:0; min-width:0; }
 }
}
"#;

pub(crate) const ARCHIVAL_CSS: &str = r#"
.abf-whole-edition .abf-editorial-figure.abf-archival-plate { display:block; width:auto; max-width:22em; margin:1.65em auto 1.95em; }
.abf-whole-edition .abf-archival-plate img { width:100%; max-width:19em; height:auto; margin:0 auto; }
.abf-whole-edition .abf-archival-plate figcaption { border-left:0; line-height:1.5; word-wrap:break-word; overflow-wrap:anywhere; }
"#;

pub(crate) const SCREEN_STUDY_CSS: &str = r#"
.abf-whole-edition .abf-editorial-figure.abf-screen-study-plate { display:block; width:auto; max-width:34em; margin:1.5em auto 1.8em; }
.abf-whole-edition .abf-screen-study-plate img { width:100%; max-width:100%; height:auto; margin:0 auto; }
.abf-whole-edition .abf-screen-study-plate figcaption { border-left:0; padding:.4em .25em; line-height:1.5; word-wrap:break-word; overflow-wrap:anywhere; }
"#;

pub(crate) const FIGURE_CSS: &str = r#"
.abf-editorial-figure { margin:1em 0; break-inside:avoid; }
.abf-editorial-figure img { display:block; width:100%; height:auto; max-width:100%; margin:0 auto; }
.abf-editorial-figure figcaption { font-size:.86em; margin:.35em 0 0; text-align:center; }
.abf-chapter.abf-editorial-illustrated { background:#fff; max-width:37em; margin:0 auto; padding:0 1em 2.5em; }
.abf-editorial-illustrated .abf-figure-chapter-header { margin:0 0 2.2em; padding:3.5em 1em 3.25em; text-align:center; background-color:#f4f0e7; color:#273133; }
.abf-editorial-ledger.abf-editorial-illustrated .abf-figure-chapter-header { background-color:#eaf0ea; }
.abf-editorial-orbit.abf-editorial-illustrated .abf-figure-chapter-header { background-color:#edf1f6; }
.abf-figure-chapter-header .abf-figure-chapter-number { font-size:.75em; letter-spacing:.2em; font-weight:bold; color:#46525b; }
.abf-figure-chapter-header h1, .abf-figure-chapter-header h2, .abf-figure-chapter-header h3, .abf-figure-chapter-header h4, .abf-figure-chapter-header h5, .abf-figure-chapter-header h6, .abf-figure-chapter-header .abf-figure-opener-title { color:#273133; font-size:2.15em; line-height:1.23; font-weight:normal; text-indent:0; margin:.45em 0 0; text-align:center; }
.abf-figure-heading-rule { display:block; width:2.5em; margin:1.18em auto 0; border-top:1px solid #526367; }
.abf-editorial-illustrated .abf-editorial-figure { max-width:25em; margin:1.9em auto 2em; padding:.55em; border:1px solid #b0ada5; }
.abf-editorial-illustrated .abf-editorial-figure figcaption { padding:.45em .1em .15em; line-height:1.45; color:#425053; }
.abf-editorial-illustrated.abf-editorial-bubbles .abf-dialogue { display:table; max-width:85%; margin:.6em auto .6em 0; }
@media print {
  .abf-editorial-illustrated .abf-figure-chapter-header { background:white !important; border-bottom:1px solid #303030; }
}

"#;

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn editorial_plate_commentary_requires_exact_adjacent_authored_prose() {
        let mut book = Book::new(abf_ir::BookMeta::default());
        let mut ch = abf_ir::Chapter::new("study", "Art study");
        let anchor = Block::paragraph("The chosen source paragraph.").with_span(abf_ir::Span::new(1, 29));
        let prose = Block::paragraph("Authored commentary describes the picture.").with_span(abf_ir::Span::new(30, 74));
        let pair = EditorialPlateCommentary {
            chapter_id: "study".to_owned(), block_index: 1, block_fingerprint: figure_block_fingerprint(&prose),
        };
        let heading = Block::heading(2, "Order changes here.").with_span(abf_ir::Span::new(75, 98));
        ch.push(anchor.clone());
        ch.push(prose);
        ch.push(heading);
        book.push(ch);
        let placement = FigurePlacement {
            chapter_id: "study".into(), block_index: 0, block_fingerprint: figure_block_fingerprint(&anchor),
            alt: "Verified portrait-format page.".into(), caption: FigureCaption::Text("Authored label.".into()),
        };
        let mut prepared = PreparedFigures {
            path: String::new(), bytes: &[], texture: None,
            asset: ApprovedMetFigure::ClevelandMinZhen1985714,
            by_block: BTreeMap::from([((0, 0), &placement)]),
            compact_scene_credit: false, editorial_pair: None,
        };
        let settings = LayoutSettings::default();
        let stale = EditorialPlateCommentary { block_fingerprint: "stale".into(), ..pair };
        assert!(prepared.bind_editorial_pair(&book, &settings, &stale).is_err());
        let pair = EditorialPlateCommentary { block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[1]), ..stale };
        assert!(prepared.bind_editorial_pair(&book, &settings, &pair).is_ok());
        assert!(prepared.starts_editorial_pair(0, 0) && prepared.ends_editorial_pair(0, 1));
        assert!(!prepared.starts_editorial_pair(1, 0) && !prepared.ends_editorial_pair(0, 2));
        book.chapters[0].blocks[1] = Block::paragraph("A".repeat(181)).with_span(abf_ir::Span::new(30, 211));
        let long = EditorialPlateCommentary { block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[1]), ..pair };
        assert!(prepared.bind_editorial_pair(&book, &settings, &long).is_err());
        book.chapters[0].blocks.remove(1);
        let not_prose = EditorialPlateCommentary { block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[1]), ..long };
        assert!(prepared.bind_editorial_pair(&book, &settings, &not_prose).is_err());
    }

    #[test]
    fn screen_study_assets_are_eligible_only_for_scholarly_or_learning_whole_books() {
        let f = PreparedFigures {
            path: String::new(),
            bytes: &[],
            texture: None,
            asset: ApprovedMetFigure::CooperHewittFern1917431BScreen,
            compact_scene_credit: false,
            editorial_pair: None,
            by_block: BTreeMap::new(),
        };
        for profile in ["learning-objectives", "scholarly-reader"] {
            assert!(f.validate_profile(profile).is_ok());
        }
        for profile in ["folio-quiet", "illustration-lead", "standard", ""] {
            assert!(f.validate_profile(profile).is_err());
        }
        assert!(f.asset.credit().contains("980 × 575 px; CC0 1.0"));
    }

    #[test]
    fn archive_anchors_require_authored_prose_and_do_not_admit_headings_or_scene_markers() {
        let span = abf_ir::Span::new(1, 10);
        let mut c = abf_ir::Chapter::new("one", "Chapter");
        c.push(Block::heading(1, "Opening").with_span(span));
        c.push(Block::paragraph("The archive comes after this prose.").with_span(span));
        c.push(Block::paragraph("◇").with_span(span));
        c.push(Block::paragraph("Generated without a source span."));
        let a = archival_figure_anchor_candidates(&c, &LayoutSettings::default());
        assert_eq!(a.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [1]);
        let mut wrong = vec![0; MIN_ZHEN_PRINT_BYTES as usize];
        wrong[..3].copy_from_slice(b"\xff\xd8\xff");
        let n = wrong.len();
        wrong[n-2..].copy_from_slice(b"\xff\xd9");
        assert!(whole_book_figure_asset_key(&wrong).is_err());
        assert!(met_figure_asset_key(&wrong).is_err());
    }

    #[test]
    fn scene_markers_require_exact_token_and_authored_span() {
        let marker = Block::paragraph("◇").with_span(abf_ir::Span::new(8, 11));
        let mut with_translation = marker.clone();
        with_translation.translation = Some("spot".into());
        assert!(explicit_scene_marker(&marker));
        assert!(!explicit_scene_marker(&with_translation));
        assert!(!explicit_scene_marker(&Block::paragraph("◇")));
        assert!(!explicit_scene_marker(&Block::paragraph("前文 ◇").with_span(abf_ir::Span::new(0, 12))));
        assert!(!explicit_scene_marker(&Block::paragraph("◇\n◇").with_span(abf_ir::Span::new(0, 7))));
    }

    #[test]
    fn fingerprint_not_sensitive_to_source_offsets_but_sensitive_to_content() {
        let base = Block::paragraph("A main line.");
        let mut bilingual = base.clone();
        bilingual.translation = Some("翻译".to_owned());
        assert_ne!(
            figure_block_fingerprint(&base),
            figure_block_fingerprint(&bilingual)
        );
        assert_ne!(
            figure_block_fingerprint(&base),
            figure_block_fingerprint(&Block::heading(1, &base.text))
        );
        assert_ne!(
            figure_block_fingerprint(&Block::heading(1, &base.text)),
            figure_block_fingerprint(&Block::heading(2, &base.text))
        );
        assert_eq!(figure_block_fingerprint(&base).len(), 64);
    }
}

pub fn figure_anchor_candidates<'a>(
    chapter: &'a abf_ir::Chapter,
    settings: &LayoutSettings,
) -> Vec<(usize, &'a Block)> {
    chapter_note_plan(chapter, settings)
        .body_blocks
        .into_iter()
        .filter(|(_, block)| {
            !block.text.trim().is_empty()
                && !explicit_scene_marker(block)
                && !matches!(
                    abf_layout::classify(block, settings),
                    abf_layout::BlockClass::Separator
                )
        })
        .collect()
}

/// Archives require an explicit visible prose or quotation span, never a heading or scene marker.
pub fn archival_figure_anchor_candidates<'a>(
    chapter: &'a abf_ir::Chapter,
    settings: &LayoutSettings,
) -> Vec<(usize, &'a Block)> {
    figure_anchor_candidates(chapter, settings)
        .into_iter()
        .filter(|(_, block)| {
            matches!(block.kind, BlockKind::Paragraph | BlockKind::Quote)
                && block.span.is_some_and(|span| !span.is_empty())
        })
        .collect()
}

fn explicit_scene_marker(block: &Block) -> bool {
    let text = block.text.trim();
    block
        .span
        .is_some_and(|span| !span.is_empty() && span.len() >= text.len())
        && block.translation.is_none()
        && !text.is_empty()
        && !block.text.contains(['\r', '\n'])
        && (matches!(block.kind, BlockKind::Separator)
            || matches!(block.kind, BlockKind::Paragraph)
                && matches!(text, "◇" | "* * *" | "***" | "---"))
}

/// Author-owned separators only, never prose lookalikes, notes or inferred scene breaks.
pub fn scene_figure_anchor_candidates<'a>(
    chapter: &'a abf_ir::Chapter,
    settings: &LayoutSettings,
) -> Vec<(usize, &'a Block)> {
    chapter_note_plan(chapter, settings)
        .body_blocks
        .into_iter()
        .filter(|(_, block)| explicit_scene_marker(block))
        .collect()
}

pub(crate) fn chapter_header(index: usize, heading_markup: &str) -> String {
    format!(
        r#"<header class="abf-figure-chapter-header"><span class="abf-figure-chapter-number" aria-hidden="true">{:02}</span>{heading_markup}<span class="abf-figure-heading-rule" aria-hidden="true"></span></header>"#,
        index + 1,
    )
}

const PAPER_FIBER_BLAKE3: &str = "bed93c602d9896dbb3cd8815993e0cdf8021aa31f54c5af4920e97f9dde5cfc5";

/// Validate the exact reviewed local 384×384 grayscale CC0 paper derivative.
pub fn validate_editorial_texture(bytes: &[u8]) -> Result<(), ExportError> {
    if bytes.len() == 76_850
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && content_fingerprint(bytes) == PAPER_FIBER_BLAKE3
    {
        Ok(())
    } else {
        Err(ExportError::Layout(
            "expected exact locally verified Paper001 fiber PNG".into(),
        ))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires the locally verified original and texture; never downloads"]
fn approved_assets_both_package_at_the_exact_anchor() {
    use crate::{ChapterEditorialOverride, EditorialEdition, EpubExporter, OpenerMotif};
    use abf_ir::{BookMeta, Chapter};
    use std::{io::Read, path::Path};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let jpg = std::fs::read(root.join("assets/premium-open-art/met-70033-original.jpg")).unwrap();
    let paper =
        std::fs::read(root.join("assets/premium-textures/paper-fiber-neutral.png")).unwrap();
    let mut book = Book::new(BookMeta {
        title: "A small atlas of waves".into(),
        ..Default::default()
    });
    let mut ch = Chapter::new("origins", "The Shape of Water");
    ch.push(Block::heading(1, "The Shape of Water"));
    ch.push(Block::paragraph("Long before the sea acquired a color on a printed map, it had a rhythm. Carvers and lacquerers translated that motion into repeated marks, carrying the suggestion of an entire coastline in the space of a single hand.[^2]"));
    ch.push(Block::paragraph("Look for the intervals between the arcs. The empty spaces keep their own time, and the cutting line is never quite still."));
    ch.push(Block::paragraph(
        "[^2]: A note on repeated motifs appears here, in the same reading order.",
    ));
    book.push(ch);
    let mut second = Chapter::new("pattern", "A Quiet Pattern");
    second.push(Block::heading(1, "A Quiet Pattern"));
    second.push(Block::paragraph(
        "The geometry of a leaf or a river bank gives a page an unexpected cadence.",
    ));
    book.push(second);
    let settings = LayoutSettings::default();
    let anchors = figure_anchor_candidates(&book.chapters[0], &settings);
    assert_eq!(
        anchors.iter().map(|(idx, _)| *idx).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    let placement = [FigurePlacement {
        chapter_id: "origins".into(),
        block_index: 1,
        block_fingerprint: figure_block_fingerprint(anchors[1].1),
        alt: "A paper stencil with repeating wave arcs & concentric whorls".into(),
        caption: FigureCaption::Text("Plate 1. Waves in a repeating stencil <detail>.".into()),
    }];
    let selection = MetFigureEdition {
        bytes: &jpg,
        placements: &placement,
    };
    let export = EpubExporter::new("body{font:16px Georgia,serif;color:#222629;line-height:1.6;margin:2em 0 0;}p{text-align:left;}", "abf", settings, "en");
    let editorial = EditorialEdition {
        chapters: vec![ChapterEditorialOverride {
            chapter_id: "pattern".into(),
            motif: OpenerMotif::Orbit,
        }],
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!("abf-local-figure-{}.epub", std::process::id()));
    let plain = path.with_extension("plain.epub");
    let bad = path.with_extension("bad.epub");
    export
        .export_with_editorial_figures_and_texture(
            &book, None, &editorial, &selection, &paper, &path,
        )
        .unwrap();
    export.export(&book, None, &plain).unwrap();
    let mut stale = placement.clone();
    stale[0].block_index = 2;
    let stale = MetFigureEdition {
        bytes: &jpg,
        placements: &stale,
    };
    assert!(export
        .export_with_editorial_and_figures(&book, None, &editorial, &stale, &bad)
        .is_err());
    assert!(export
        .export_with_editorial_figures_and_texture(
            &book,
            None,
            &editorial,
            &selection,
            &paper[1..],
            &bad
        )
        .is_err());
    assert!(!bad.exists());
    let zip = |file: &Path, name: &str| {
        let mut ar = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
        let mut data = Vec::new();
        ar.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data
    };
    let rel = format!("images/figure-{MET_70033_BLAKE3}.jpg");
    assert_eq!(zip(&path, &format!("OEBPS/{rel}")), jpg);
    assert_eq!(zip(&path, "OEBPS/images/editorial-paper.png"), paper);
    let entry = |file, name| String::from_utf8(zip(file, name)).unwrap();
    let opf = entry(&path, "OEBPS/content.opf");
    assert!(opf.contains(&format!("href=\"{rel}\" media-type=\"image/jpeg\"")));
    assert!(opf.contains("href=\"images/editorial-paper.png\" media-type=\"image/png\""));
    let c = entry(&path, "OEBPS/text/chapter-000.xhtml");
    assert!(c.contains("<figcaption>Plate 1. Waves in a repeating stencil &lt;detail&gt;."));
    assert!(c.contains(&format!("<img src=\"../{rel}\" alt=\"A paper stencil with repeating wave arcs &amp; concentric whorls\"")));
    assert!(c.contains(r#"width="240"/>"#));
    assert!(c.contains("The Metropolitan Museum of Art, 53.101.50") && c.contains("CC0 1.0"));
    for p in [
        "Long before",
        "<figure",
        "Look for the intervals",
        "A note on repeated motifs",
    ]
    .windows(2)
    {
        assert!(c.find(p[0]).unwrap() < c.find(p[1]).unwrap());
    }
    assert!(c.contains("#fn-ch0-2") && c.contains("#ref-ch0-2"));
    assert_eq!(c.matches("The Shape of Water</h1>").count(), 1);
    assert!(!entry(&plain, "OEBPS/content.opf").contains("editorial-figure"));
    assert!(entry(&path, "OEBPS/style.css")
        .contains("background-image:url(images/editorial-paper.png)"));
    for p in [path, plain] {
        std::fs::remove_file(p).unwrap();
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires the exact locally verified original; no downloads"]
fn east_scene_plate_uses_exact_separate_provenance_and_anchor() {
    use abf_ir::{BookMeta, Chapter, Span};
    use std::{io::Read, path::Path};
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/premium-open-art");
    let fans = std::fs::read(base.join("met-54400-original.jpg")).unwrap();
    let waves = std::fs::read(base.join("met-70033-original.jpg")).unwrap();
    assert_eq!(met_figure_asset_key(&fans).unwrap(), "met-54400");
    assert_eq!(met_figure_asset_key(&waves).unwrap(), "met-70033");
    assert!(met_figure_asset_key(&fans[..fans.len() - 1]).is_err());
    let mut book = Book::new(BookMeta {
        title: "东行手记".into(),
        ..Default::default()
    });
    let mut ch = Chapter::new("gates", "东门");
    ch.push(Block::heading(1, "东门"));
    ch.push(Block::paragraph("上场：街巷的风。"));
    ch.push(Block::paragraph("◇").with_span(Span::new(45, 48)));
    ch.push(Block::paragraph("下场：茶屋的书信。"));
    ch.push(Block::paragraph("◇ also in running text"));
    ch.push(Block::paragraph("◇")); // untraceable synthetic marker is not eligible.
    ch.push(Block::paragraph("[^2]: real note body."));
    book.push(ch);
    let defaults = LayoutSettings::default();
    assert_eq!(
        scene_figure_anchor_candidates(&book.chapters[0], &defaults)
            .iter()
            .map(|(i, _)| *i)
            .collect::<Vec<_>>(),
        [2]
    );
    let placements = [FigurePlacement {
        chapter_id: "gates".into(),
        block_index: 2,
        block_fingerprint: figure_block_fingerprint(&book.chapters[0].blocks[2]),
        alt: "两把扇面的梅花与波纹".into(),
        caption: FigureCaption::Text("转场画页 & 原图".into()),
    }];
    let selection = MetFigureEdition {
        bytes: &fans,
        placements: &placements,
    };
    let inappropriate = MetFigureEdition {
        bytes: &waves,
        placements: &placements,
    };
    assert!(validate_met_figure_edition(&book, &defaults, &inappropriate).is_err());
    let dup = [placements[0].clone(), placements[0].clone()];
    assert!(validate_met_figure_edition(
        &book,
        &defaults,
        &MetFigureEdition {
            bytes: &fans,
            placements: &dup
        }
    )
    .is_err());
    let mut stale = placements.clone();
    stale[0].block_fingerprint.push('a');
    assert!(validate_met_figure_edition(
        &book,
        &defaults,
        &MetFigureEdition {
            bytes: &fans,
            placements: &stale
        }
    )
    .is_err());
    let mut prose = placements.clone();
    prose[0].block_index = 1;
    prose[0].block_fingerprint = figure_block_fingerprint(&book.chapters[0].blocks[1]);
    assert!(validate_met_figure_edition(
        &book,
        &defaults,
        &MetFigureEdition {
            bytes: &fans,
            placements: &prose
        }
    )
    .is_err());

    let options = crate::WholeBookOptions::default();
    let edition = crate::WholeBookEdition {
        profile_id: "illustration-lead",
        options: &options,
        figures: Some(&selection),
    };
    let out = std::env::temp_dir().join(format!("abf-p22-scene-{}.epub", std::process::id()));
    crate::EpubExporter::new("", "abf", defaults, "zh-CN")
        .export_with_whole_book_edition(&book, None, &[], &[], &edition, &out)
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut get = |name: &str| {
        let mut buf = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut buf).unwrap();
        buf
    };
    assert_eq!(
        get(&format!("OEBPS/images/figure-{MET_54400_BLAKE3}.jpg")),
        fans
    );
    let c = String::from_utf8(get("OEBPS/text/chapter-000.xhtml")).unwrap();
    assert!(
        c.contains("width=\"240\"/>")
            && c.contains("abf-scene-plate")
            && c.contains("alt=\"两把扇面的梅花与波纹\"")
    );
    assert!(c.contains("转场画页 &amp; 原图"));
    assert!(
        c.find("上场：").unwrap() < c.find("◇").unwrap()
            && c.find("◇").unwrap() < c.find("abf-scene-plate").unwrap()
            && c.find("abf-scene-plate").unwrap() < c.find("下场：").unwrap()
    );
    let rear = String::from_utf8(get("OEBPS/text/figure-credits.xhtml")).unwrap();
    assert!(
        rear.contains("Totoya Hokkei")
            && rear.contains("JP1812")
            && rear.contains("/search/54400")
            && !rear.contains("53.101.50")
    );
    drop(zip);
    std::fs::remove_file(out).unwrap();
}
