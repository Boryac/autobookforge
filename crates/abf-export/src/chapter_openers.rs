//! Explicit, source-bound chapter-opening plates. No automatic placement.

use abf_ir::{content_fingerprint, Block, BlockKind, Book, Chapter};
use abf_layout::LayoutSettings;
use std::collections::BTreeMap;

use super::chapter_note_plan;
use crate::editorial_figures::{ApprovedMetFigure, VerifiedFigureCredit, MET_70033_SOURCE_SHA256};
use crate::{
    escape_html, figure_block_fingerprint, met_figure_asset_key, ExportError, FigureCaption,
    FigurePlacement,
};

/// An explicit first-visible heading anchor, independent of mid-chapter art.
/// The caller still binds these placements to the exact manuscript revision.
pub struct MetChapterOpener<'a> {
    pub bytes: &'a [u8],
    pub placements: &'a [FigurePlacement],
}

const GETTY_JPEG_BYTES: usize = 4_520_570;
const GETTY_SHA256: &str = "9c3a87af3cb89b164ecf96bafb3c07092913c4b0171e1c481b0121de9230a230";
const GETTY_BLAKE3: &str = "d3cf59109e254ccbab0061f306625e5b30bf2058c9cec46b0db6e895b2aba9dc";

const SHEN_JPEG_BYTES: usize = 7_527_146;
const SHEN_SHA256: &str = "1c0fd22096f823e9c46c65498465feef3512195d447e423895718a267a88d272";
const SHEN_BLAKE3: &str = "4a408230af247ade7b471ead94df322f3ae230fd37458be024b3906ed1156c9a";

fn exact_jpeg(bytes: &[u8], length: usize, digest: &str) -> bool {
    bytes.len() == length
        && bytes.starts_with(b"\xff\xd8\xff")
        && bytes.ends_with(b"\xff\xd9")
        && content_fingerprint(bytes) == digest
}

/// A closed opener-only allowlist. Other JPGs (and other Getty/Met records)
/// are not accepted by declaring a matching museum or credit string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChapterOpenerAsset {
    Met70033,
    Getty104Jbv,
    ClevelandTigerHill196437110,
}

impl ChapterOpenerAsset {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "met-70033" => Some(Self::Met70033),
            "getty-104jbv" => Some(Self::Getty104Jbv),
            "cma-1964.371.10" => Some(Self::ClevelandTigerHill196437110),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Met70033 => "met-70033",
            Self::Getty104Jbv => "getty-104jbv",
            Self::ClevelandTigerHill196437110 => "cma-1964.371.10",
        }
    }

    pub fn input_limit(self) -> u64 {
        match self {
            Self::Met70033 => 768_168,
            Self::Getty104Jbv => GETTY_JPEG_BYTES as u64,
            Self::ClevelandTigerHill196437110 => SHEN_JPEG_BYTES as u64,
        }
    }

    pub fn source_sha256(self) -> &'static str {
        match self {
            Self::Met70033 => MET_70033_SOURCE_SHA256,
            Self::Getty104Jbv => GETTY_SHA256,
            Self::ClevelandTigerHill196437110 => SHEN_SHA256,
        }
    }

    fn validate(self, bytes: &[u8]) -> Result<(), ExportError> {
        let valid = match self {
            Self::Met70033 => met_figure_asset_key(bytes)? == "met-70033",
            Self::Getty104Jbv => exact_jpeg(bytes, GETTY_JPEG_BYTES, GETTY_BLAKE3),
            Self::ClevelandTigerHill196437110 => exact_jpeg(bytes, SHEN_JPEG_BYTES, SHEN_BLAKE3),
        };
        if !valid {
            return Err(ExportError::Layout(format!(
                "Chapter opener art: bytes are not the exact selected verified source ({})",
                self.key()
            )));
        }
        Ok(())
    }

    fn on_page_credit(self) -> &'static str {
        match self {
            Self::Met70033 => self.credit().label,
            Self::Getty104Jbv => "Alfred Stieglitz · Getty, 1902",
            Self::ClevelandTigerHill196437110 => "沈周 · Cleveland Museum of Art",
        }
    }

    pub(crate) fn credit(self) -> VerifiedFigureCredit {
        match self {
            Self::Met70033 => ApprovedMetFigure::Waves70033.into(),
            Self::Getty104Jbv => VerifiedFigureCredit {
                label: "Alfred Stieglitz, The Hand of Man, 1902, photogravure. J. Paul Getty Museum, 84.XM.695.22. Getty Open Content Program (CC0).",
                source_url: "https://www.getty.edu/art/collection/object/104JBV",
            },
            Self::ClevelandTigerHill196437110 => VerifiedFigureCredit {
                label: "Shen Zhou (沈周), Tiger-Flight Spring at the Back Gate, from Twelve Views of Tiger Hill, Suzhou, after 1490. Cleveland Museum of Art, Leonard C. Hanna Jr. Fund, 1964.371.10. Museum print JPEG (CC0 1.0).",
                source_url: "https://www.clevelandart.org/art/1964.371.10",
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct ApprovedChapterOpener<'a> {
    pub asset: ChapterOpenerAsset,
    pub bytes: &'a [u8],
    pub placements: &'a [FigurePlacement],
}

impl<'a> From<&MetChapterOpener<'a>> for ApprovedChapterOpener<'a> {
    fn from(selection: &MetChapterOpener<'a>) -> Self {
        Self {
            asset: ChapterOpenerAsset::Met70033,
            bytes: selection.bytes,
            placements: selection.placements,
        }
    }
}

pub(crate) struct PreparedChapterOpeners<'a> {
    pub path: String,
    pub bytes: &'a [u8],
    pub credit: VerifiedFigureCredit,
    on_page_credit: &'static str,
    asset: ChapterOpenerAsset,
    by_heading: BTreeMap<(usize, usize), &'a FigurePlacement>,
}

/// Only a real first visible heading with a source span qualifies. A title
/// synthesized by the reader renderer or a later heading cannot become an anchor.
pub fn chapter_opener_anchor_candidate<'a>(
    chapter: &'a Chapter,
    settings: &LayoutSettings,
) -> Option<(usize, &'a Block)> {
    chapter_note_plan(chapter, settings)
        .body_blocks
        .into_iter()
        .next()
        .filter(|(_, block)| {
            matches!(block.kind, BlockKind::Heading { .. })
                && !block.text.trim().is_empty()
                && block.span.is_some_and(|span| !span.is_empty())
        })
}

pub fn validate_met_chapter_openers(
    book: &Book,
    settings: &LayoutSettings,
    selection: &MetChapterOpener<'_>,
) -> Result<(), ExportError> {
    PreparedChapterOpeners::new(book, settings, selection).map(|_| ())
}

pub fn validate_approved_chapter_openers(
    book: &Book,
    settings: &LayoutSettings,
    selection: &ApprovedChapterOpener<'_>,
) -> Result<(), ExportError> {
    PreparedChapterOpeners::new_approved(book, settings, *selection).map(|_| ())
}

fn valid_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count()<=max && !text.chars().any(|c|
        c.is_control() || matches!(c,'\u{fffe}'|'\u{ffff}'|'\u{2028}'|'\u{2029}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl<'a> PreparedChapterOpeners<'a> {
    pub(crate) fn new(
        book: &Book,
        settings: &LayoutSettings,
        selection: &MetChapterOpener<'a>,
    ) -> Result<Self, ExportError> {
        Self::new_approved(book, settings, selection.into())
    }

    pub(crate) fn new_approved(
        book: &Book,
        settings: &LayoutSettings,
        selection: ApprovedChapterOpener<'a>,
    ) -> Result<Self, ExportError> {
        let invalid = |why: &str| ExportError::Layout(format!("Chapter opener art: {why}"));
        if !(1..=64).contains(&selection.placements.len()) {
            return Err(invalid("declare one to 64 authored chapter-opener anchors"));
        }
        selection.asset.validate(selection.bytes)?;
        let mut ids = BTreeMap::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            if ids.insert(chapter.id.as_str(), index).is_some() {
                return Err(invalid("chapter IDs must be unique"));
            }
        }
        let mut by_heading = BTreeMap::new();
        for placement in selection.placements {
            if !valid_text(&placement.chapter_id, 256)
                || !valid_text(&placement.alt, 500)
                || matches!(&placement.caption,FigureCaption::Text(caption) if !valid_text(caption,1000))
            {
                return Err(invalid(
                    "explicit accessible alt text and an explicit caption decision are required",
                ));
            }
            let index = *ids
                .get(placement.chapter_id.as_str())
                .ok_or_else(|| invalid("unknown chapter id"))?;
            let (anchor, block) = chapter_opener_anchor_candidate(&book.chapters[index], settings)
                .ok_or_else(|| invalid("chapter does not start with a visible authored heading"))?;
            if anchor != placement.block_index
                || figure_block_fingerprint(block) != placement.block_fingerprint
            {
                return Err(invalid(
                    "opener does not match the exact authorized first heading",
                ));
            }
            if by_heading.insert((index, anchor), placement).is_some() {
                return Err(invalid("duplicate opener assignment"));
            }
        }
        Ok(Self {
            path: format!("images/figure-{}.jpg", content_fingerprint(selection.bytes)),
            bytes: selection.bytes,
            credit: selection.asset.credit(),
            on_page_credit: selection.asset.on_page_credit(),
            asset: selection.asset,
            by_heading,
        })
    }

    pub(crate) fn gallery_captions(&self) -> impl Iterator<Item = (usize, usize, &str)> + '_ {
        self.by_heading.iter().filter_map(|(&(chapter, block), placement)| match &placement.caption {
            FigureCaption::Text(text) => Some((chapter, block, text.as_str())),
            FigureCaption::Omitted => None,
        })
    }

    pub(crate) fn append_styles(&self, css: &mut String) {
        css.push_str(OPENER_ART_CSS);
        if self.asset == ChapterOpenerAsset::ClevelandTigerHill196437110 {
            css.push_str(TIGER_HILL_NARROW_CSS);
        }
    }

    pub(crate) fn before_heading(&self, chapter: usize, block: usize, wide_stage: bool) -> Option<String> {
        let placement = self.by_heading.get(&(chapter, block))?;
        let caption = match &placement.caption {
            FigureCaption::Text(text) => format!("{}<br/>", escape_html(text)),
            FigureCaption::Omitted => String::new(),
        };
        let stage_class = opening_display_class(self.asset, wide_stage);
        Some(format!(
            r#"<figure class="abf-chapter-opener-art{stage_class}"><img src="../{}" alt="{}" width="{width}"/><figcaption>{caption}<small>{}</small></figcaption></figure>"#,
            self.path,
            escape_html(&placement.alt),
            escape_html(self.on_page_credit),
            width = crate::editorial_figures::FIGURE_UNSTYLED_WIDTH
        ))
    }
}

fn opening_display_class(asset: ChapterOpenerAsset, wide_stage: bool) -> &'static str {
    match asset {
        ChapterOpenerAsset::Getty104Jbv if wide_stage => " abf-wide-opener-stage",
        ChapterOpenerAsset::ClevelandTigerHill196437110 => " abf-tiger-hill-narrow-opener",
        _ => "",
    }
}

const TIGER_HILL_NARROW_CSS: &str = r#"
@media screen and (max-width:34em) {
  .abf-candidate figure.abf-tiger-hill-narrow-opener { margin-block:.68em .96em; }
  .abf-candidate figure.abf-tiger-hill-narrow-opener > img { width:68%; max-width:13rem; height:auto; }
  .abf-candidate figure.abf-tiger-hill-narrow-opener > figcaption { margin-block-start:.42em; }
}
"#;

const OPENER_ART_CSS: &str = r#"
.abf-candidate .abf-chapter-opener-art { margin:1.15em auto 1.55em; width:auto; max-width:29em; break-inside:avoid; }
.abf-candidate .abf-chapter-opener-art img { display:block; width:100%; max-width:25em; height:auto; margin:0 auto; }
.abf-candidate .abf-chapter-opener-art figcaption { font-size:.84em; line-height:1.5; color:#343f42; margin:.6em auto 0; max-width:30em; text-align:center; }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editorial_figures::{MetFigureEdition, PreparedFigures},
        html::render_candidate_chapters_with_openers,
        premium_candidate::Candidate,
        AnnotationPlacement,
    };
    use abf_ir::{BookMeta, Span};

    const OPENER_JPEG: &[u8] =
        include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg");
    const BODY_JPEG: &[u8] =
        include_bytes!("../../../assets/premium-open-art/met-54400-original.jpg");

    fn manuscript() -> Book {
        let mut book = Book::new(BookMeta {
            title: "潮痕与镂纸".into(),
            ..Default::default()
        });
        let mut wave = Chapter::new("ch000", "潮痕");
        wave.push(Block::heading(1, "潮痕").with_span(Span::new(0, 8)));
        wave.push(Block::paragraph("前段：潮水印在旧纸上。").with_span(Span::new(9, 45)));
        wave.push(Block::paragraph("◇").with_span(Span::new(46, 49)));
        wave.push(Block::paragraph("后段：此处另谈扇面。").with_span(Span::new(50, 80)));
        book.push(wave);
        let mut plain = Chapter::new("ch001", "扇骨");
        plain.push(Block::heading(1, "扇骨").with_span(Span::new(81, 90)));
        plain.push(Block::paragraph("未经选图，不显示占位。").with_span(Span::new(91, 123)));
        book.push(plain);
        let mut fallback = Chapter::new("ch002", "无首行标题");
        fallback.push(
            Block::paragraph("没有第一标题就只能使用文字呈现。").with_span(Span::new(124, 164)),
        );
        fallback.push(Block::heading(2, "后面的标题").with_span(Span::new(165, 184)));
        book.push(fallback);
        book
    }

    fn exact_anchor(book: &Book, chapter: usize, block: usize) -> FigurePlacement {
        FigurePlacement {
            chapter_id: book.chapters[chapter].id.clone(),
            block_index: block,
            block_fingerprint: figure_block_fingerprint(&book.chapters[chapter].blocks[block]),
            alt: "波纹纸模 <原物>".into(),
            caption: FigureCaption::Text("纹样与开篇同题；原馆藏纸模。".into()),
        }
    }

    #[test]
    fn opener_is_before_live_heading_even_without_css_and_existing_mid_chapter_art_stays_anchored()
    {
        let book = manuscript();
        let settings = LayoutSettings::default();
        let hero = [exact_anchor(&book, 0, 0)];
        let mid = [exact_anchor(&book, 0, 2)];
        let opener = MetChapterOpener {
            bytes: OPENER_JPEG,
            placements: &hero,
        };
        let body = MetFigureEdition {
            bytes: BODY_JPEG,
            placements: &mid,
        };
        let opener = PreparedChapterOpeners::new(&book, &settings, &opener).unwrap();
        assert!(!opener.before_heading(0, 0, true).unwrap().contains("abf-wide-opener-stage"));
        let body = PreparedFigures::new(&book, &settings, &body).unwrap();
        let style = Candidate::new("illustration-lead", true).unwrap();
        let docs = render_candidate_chapters_with_openers(
            &book,
            &settings,
            "abf",
            "zh-CN",
            &style,
            Some(&body),
            AnnotationPlacement::ChapterNotes,
            true,
            Some(&opener),
        );
        assert_eq!(docs.len(), 3);
        let raw = &docs[0].content;
        let hero = raw
            .find("<figure class=\"abf-chapter-opener-art\">")
            .unwrap();
        let heading = raw.find("<h1").unwrap();
        let before_mid = raw.find("◇").unwrap();
        let mid = raw
            .find("<figure class=\"abf-editorial-figure abf-scene-plate\">")
            .expect("the existing mid-chapter role must remain a scene plate");
        let after_mid = raw.find("后段：此处另谈扇面。").unwrap();
        assert!(
            hero < heading && heading < before_mid && before_mid < mid && mid < after_mid,
            "{raw}"
        );
        assert!(
            raw.contains("width=\"240\"/>")
                && raw.contains("alt=\"波纹纸模 &lt;原物&gt;\"")
        );
        assert!(raw.contains(&opener.path) && raw.contains(&body.path));
        assert!(
            raw.contains("纹样与开篇同题；原馆藏纸模。")
                && raw.contains("53.101.50")
                && raw.contains("JP1812")
        );
        assert_eq!(docs[1].content.matches("<figure").count(), 0);
        assert!(docs[1].content.contains("未经选图，不显示占位。"));
        assert_eq!(docs[2].content.matches("<figure").count(), 0);
        assert!(docs[2].content.contains("无首行标题") && docs[2].content.contains("后面的标题"));
    }

    #[test]
    fn reject_stale_or_unapproved_or_nonopening_art_without_moving_existing_content() {
        let book = manuscript();
        let settings = LayoutSettings::default();
        assert!(chapter_opener_anchor_candidate(&book.chapters[2], &settings).is_none());
        let current = exact_anchor(&book, 0, 0);
        let mut changed_fingerprint = current.clone();
        changed_fingerprint.block_fingerprint = "stale".into();
        let mut no_alt = current.clone();
        no_alt.alt = " ".into();
        let cases = [
            vec![changed_fingerprint],
            vec![no_alt],
            vec![exact_anchor(&book, 0, 1)],
            vec![exact_anchor(&book, 2, 1)],
            vec![current.clone(), current.clone()],
        ];
        for anchors in cases {
            assert!(validate_met_chapter_openers(
                &book,
                &settings,
                &MetChapterOpener {
                    bytes: OPENER_JPEG,
                    placements: &anchors
                }
            )
            .is_err());
        }
        assert!(validate_met_chapter_openers(
            &book,
            &settings,
            &MetChapterOpener {
                bytes: BODY_JPEG,
                placements: &[current.clone()]
            }
        )
        .is_err());
        let mut bad = OPENER_JPEG.to_vec();
        bad[100] ^= 1;
        assert!(validate_met_chapter_openers(
            &book,
            &settings,
            &MetChapterOpener {
                bytes: &bad,
                placements: &[current]
            }
        )
        .is_err());
        assert_eq!(book, manuscript());
    }

    #[test]
    fn cleveland_tiger_hill_uses_a_closed_identity_and_accurate_credit() {
        let asset = ChapterOpenerAsset::from_key("cma-1964.371.10").unwrap();
        assert_eq!(asset.key(), "cma-1964.371.10");
        assert_eq!(asset.input_limit(), 7_527_146);
        assert_eq!(asset.source_sha256(), SHEN_SHA256);
        assert_eq!(opening_display_class(asset, false), " abf-tiger-hill-narrow-opener");
        assert_eq!(opening_display_class(asset, true), opening_display_class(asset, false));
        assert_eq!(opening_display_class(ChapterOpenerAsset::Met70033, false), "");
        assert_eq!(opening_display_class(ChapterOpenerAsset::Getty104Jbv, false), "");
        assert!(TIGER_HILL_NARROW_CSS.contains("@media screen and (max-width:34em)"));
        assert!(TIGER_HILL_NARROW_CSS.contains("height:auto"));
        assert!(!TIGER_HILL_NARROW_CSS.contains("object-fit"));
        assert_eq!(asset.credit().source_url, "https://www.clevelandart.org/art/1964.371.10");
        assert!(asset.credit().label.contains("Museum print JPEG (CC0 1.0)"));
        assert!(ChapterOpenerAsset::from_key("cma-1985.71.4").is_none());
        assert!(asset.validate(OPENER_JPEG).is_err());
        let mut different_jpeg = vec![0; SHEN_JPEG_BYTES];
        different_jpeg[..3].copy_from_slice(b"\xff\xd8\xff");
        different_jpeg[SHEN_JPEG_BYTES-2..].copy_from_slice(b"\xff\xd9");
        assert!(asset.validate(&different_jpeg).is_err());
    }

    #[test]
    fn exact_getty_original_is_a_distinct_landscape_opener_not_a_met_or_body_asset() {
        let book = manuscript();
        let settings = LayoutSettings::default();
        let bytes =
            include_bytes!("../../../assets/premium-open-art/getty-84.XM.695.22-original.jpg");
        let placement = [exact_anchor(&book, 0, 0)];
        let approved = ApprovedChapterOpener {
            asset: ChapterOpenerAsset::Getty104Jbv,
            bytes,
            placements: &placement,
        };
        let ready = PreparedChapterOpeners::new_approved(&book, &settings, approved).unwrap();
        let markup = ready.before_heading(0, 0, false).unwrap();
        let staged = ready.before_heading(0, 0, true).unwrap();
        assert!(!markup.contains("abf-wide-opener-stage"));
        assert_eq!(staged.replace(" abf-wide-opener-stage", ""), markup);
        assert!(staged.contains("abf-chapter-opener-art abf-wide-opener-stage"));
        assert!(
            markup.contains("width=\"240\"/>")
                && markup.contains("<small>Alfred Stieglitz · Getty, 1902</small>")
        );
        assert!(!markup.contains("Metropolitan Museum"));
        assert!(!markup.contains("84.XM.695.22"));
        assert!(markup.contains("纹样与开篇同题；原馆藏纸模。"));
        assert!(ready.credit.label.contains("J. Paul Getty Museum, 84.XM.695.22"));
        assert!(ready.credit.label.contains("Getty Open Content Program (CC0)"));
        assert_eq!(
            ready.credit.source_url,
            "https://www.getty.edu/art/collection/object/104JBV"
        );
        assert_eq!(ready.bytes, bytes);
        assert!(met_figure_asset_key(bytes).is_err());
        assert!(validate_met_chapter_openers(
            &book,
            &settings,
            &MetChapterOpener {
                bytes,
                placements: &placement
            }
        )
        .is_err());
        assert!(validate_approved_chapter_openers(
            &book,
            &settings,
            &ApprovedChapterOpener {
                asset: ChapterOpenerAsset::Met70033,
                ..approved
            }
        )
        .is_err());
        let mut different = bytes.to_vec();
        different[300] ^= 1;
        assert!(validate_approved_chapter_openers(
            &book,
            &settings,
            &ApprovedChapterOpener {
                bytes: &different,
                ..approved
            }
        )
        .is_err());
        let mut stale = placement.clone();
        stale[0].block_fingerprint = "stale".into();
        assert!(validate_approved_chapter_openers(
            &book,
            &settings,
            &ApprovedChapterOpener {
                placements: &stale,
                ..approved
            }
        )
        .is_err());
    }
}
