//! Opt-in editorial art direction: fixed authored shapes, no resource imports.

use abf_ir::{Block, BlockKind, Book, Chapter};
use abf_layout::LayoutSettings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::ExportError;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenerMotif {
    #[default]
    Linen,
    Ledger,
    Orbit,
}

impl OpenerMotif {
    fn class(self) -> &'static str {
        match self {
            Self::Linen => "linen",
            Self::Ledger => "ledger",
            Self::Orbit => "orbit",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialoguePresentation {
    #[default]
    Plain,
    Bubbles,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemPresentation {
    #[default]
    Plain,
    Panel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterEditorialOverride {
    pub chapter_id: String,
    pub motif: OpenerMotif,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialEdition {
    pub motif: OpenerMotif,
    pub dialogue: DialoguePresentation,
    pub system: SystemPresentation,
    #[serde(default)]
    pub chapters: Vec<ChapterEditorialOverride>,
}

pub(crate) struct EditorialPlan<'a> {
    edition: &'a EditorialEdition,
    motifs: BTreeMap<&'a str, OpenerMotif>,
}

impl<'a> EditorialPlan<'a> {
    pub(crate) fn new(book: &Book, edition: &'a EditorialEdition) -> Result<Self, ExportError> {
        let mut existing = BTreeSet::new();
        let mut ambiguous = BTreeSet::new();
        for ch in &book.chapters {
            if !existing.insert(ch.id.as_str()) {
                ambiguous.insert(ch.id.as_str());
            }
        }
        let mut motifs = BTreeMap::new();
        for ch in &edition.chapters {
            if ch.chapter_id.trim().is_empty()
                || !existing.contains(ch.chapter_id.as_str())
                || ambiguous.contains(ch.chapter_id.as_str())
                || motifs.insert(ch.chapter_id.as_str(), ch.motif).is_some()
            {
                return Err(ExportError::Layout(
                    "editorial override needs a unique existing chapter id".into(),
                ));
            }
        }
        Ok(Self { edition, motifs })
    }

    pub(crate) fn opening(&self, chapter: &Chapter) -> String {
        format!("{}<div class=\"abf-editorial-opener\" aria-hidden=\"true\"><span></span><span></span><span></span></div>\n", self.section(chapter, false))
    }

    pub(crate) fn section(&self, chapter: &Chapter, illustrated: bool) -> String {
        let motif = self.motifs.get(chapter.id.as_str()).copied().unwrap_or(self.edition.motif);
        let dialogue = match self.edition.dialogue {
            DialoguePresentation::Plain => "",
            DialoguePresentation::Bubbles => " abf-editorial-bubbles",
        };
        let illustrated = if illustrated { " abf-editorial-illustrated" } else { "" };
        format!("<section class=\"abf-chapter abf-editorial abf-editorial-{}{dialogue}{illustrated}\">\n", motif.class())
    }

    pub(crate) fn system_class(&self, block: &Block) -> bool {
        self.edition.system == SystemPresentation::Panel
            && block.kind == BlockKind::Paragraph
            && ["【系统】", "[SYSTEM]"]
                .iter()
                .any(|prefix| block.text.starts_with(prefix))
    }
}

// Screen-safe solid backgrounds; opener detail uses tiny generated border geometry,
// not gradients, raster files, URL resources, or reader-dependent generated text.
pub(crate) const CSS: &str = r#"
.abf-editorial { color:#222629; --abf-color-text:#222629; --abf-color-muted:#46525b; --abf-color-accent:#3d4e58; padding:1em; }
.abf-editorial-linen { background-color:#f6f2e9; }
.abf-editorial-ledger { background-color:#eef4ef; }
.abf-editorial-orbit { background-color:#eff2f8; }
.abf-editorial-opener { color:#46525b; margin:0 0 1em; min-height:1.4em; text-align:center; }
.abf-editorial-opener span { display:inline-block; margin:0 .14em; vertical-align:middle; }
.abf-editorial-linen .abf-editorial-opener span { width:1.25em; height:.44em; border-top:.08em solid; border-bottom:.08em solid; }
.abf-editorial-ledger .abf-editorial-opener span { width:1.1em; height:.55em; border:.06em solid; border-left-width:.2em; }
.abf-editorial-orbit .abf-editorial-opener span { width:.65em; height:.65em; border:.08em solid; border-radius:50%; }
.abf-editorial-orbit .abf-editorial-opener span:nth-child(2) { width:1em; height:1em; }
.abf-editorial-bubbles .abf-dialogue { color:#242a30; background-color:#e2eaf0; padding:.45em .7em; border-radius:.72em; border-left:.2em solid #506a7c; margin:.45em 0; }
.abf-editorial .abf-editorial-system { color:#242a30; background-color:#e9e4f0; padding:.45em .7em; border:.075em solid #605475; border-radius:.15em; margin:.45em 0; }
@media print {
  .abf-chapter.abf-editorial { color:#151515; --abf-color-text:#151515; --abf-color-muted:#303030; --abf-color-accent:#303030; background: white !important; }
  .abf-editorial .abf-editorial-opener { color:#303030; }
  .abf-editorial .abf-editorial-system, .abf-editorial-bubbles .abf-dialogue { background:white !important; color:#151515; border:.08em solid #303030; }
}
"#;

/// Standalone print-oriented HTML preview of the same semantic editorial body used in EPUB.
/// `base_css` is the caller's trusted compiled stylesheet, not manifest input.
pub fn render_editorial_html(
    book: &Book,
    base_css: &str,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
    edition: &EditorialEdition,
) -> Result<String, ExportError> {
    let plan = EditorialPlan::new(book, edition)?;
    let css = format!("{base_css}\n{CSS}").replace('<', "\\3c ");
    Ok(crate::html::render_print_editorial(
        book, &css, settings, body_class, lang, &plan,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};
    use std::io::Read;

    fn fixture() -> (Book, EditorialEdition) {
        let mut book = Book::new(BookMeta {
            title: "Editorial proof".into(),
            ..Default::default()
        });
        let mut a = Chapter::new("first", "First");
        a.push(Block::heading(1, "First"));
        a.push(Block::paragraph("First real text [^1]."));
        let mut dialogue = Block::paragraph("Someone: & <safe words>");
        dialogue.kind = BlockKind::Dialogue;
        a.push(dialogue);
        a.push(Block::paragraph("【系统】 Keep this label."));
        a.push(Block::paragraph("[^1]: Note & detail"));
        let mut b = Chapter::new("second", "Second");
        b.push(Block::heading(1, "Second"));
        b.push(Block::paragraph("Not a system label: [SYSTEM] later."));
        book.push(a);
        book.push(b);
        let edition = EditorialEdition {
            motif: OpenerMotif::Linen,
            dialogue: DialoguePresentation::Bubbles,
            system: SystemPresentation::Panel,
            chapters: vec![ChapterEditorialOverride {
                chapter_id: "second".into(),
                motif: OpenerMotif::Orbit,
            }],
        };
        (book, edition)
    }

    #[test]
    fn exact_chapter_epub_css_and_literal_order() {
        let (book, edition) = fixture();
        let settings = LayoutSettings::default();
        let path = std::env::temp_dir().join(format!("abf-editorial-{}.epub", std::process::id()));
        let normal = path.with_extension("unmodified.epub");
        let renderer = crate::EpubExporter::new("", "abf", settings.clone(), "en");
        renderer.export(&book, None, &normal).unwrap();
        renderer
            .export_with_editorial(&book, None, &edition, &path)
            .unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        assert!(!zip.file_names().any(|n| n.starts_with("OEBPS/images/")));
        let mut entry = |name| {
            let mut buf = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut buf).unwrap();
            buf
        };
        let a = entry("OEBPS/text/chapter-000.xhtml");
        let b = entry("OEBPS/text/chapter-001.xhtml");
        let css = entry("OEBPS/style.css");
        assert!(
            a.contains("abf-editorial-linen abf-editorial-bubbles")
                && !a.contains("abf-editorial-orbit")
        );
        assert!(
            b.contains("abf-editorial-orbit abf-editorial-bubbles")
                && !b.contains("abf-editorial-linen")
        );
        assert!(a.contains(r#"<div class="abf-editorial-opener" aria-hidden="true"><span></span><span></span><span></span></div>"#));
        assert!(a.contains(r#"<p class="abf-dialogue">Someone: &amp; &lt;safe words&gt;</p>"#));
        assert!(
            a.contains("<p class=\"abf-editorial-system ")
                && b.matches("abf-editorial-system").count() == 0
        );
        assert!(a.contains("href=\"#fn-ch0-1\"") && a.contains("id=\"fn-ch0-1\""));
        for pair in [
            "First real text",
            "Someone:",
            "Keep this label.",
            "Note &amp; detail",
        ]
        .windows(2)
        {
            assert!(a.find(pair[0]).unwrap() < a.find(pair[1]).unwrap());
        }
        assert!(css.contains("abf-editorial-ledger") && css.contains("@media print"));
        assert!(!css.contains("url(") && !css.contains("@import") && !css.contains("content:"));
        let mut ordinary = zip::ZipArchive::new(std::fs::File::open(&normal).unwrap()).unwrap();
        let mut plain = String::new();
        ordinary
            .by_name("OEBPS/text/chapter-000.xhtml")
            .unwrap()
            .read_to_string(&mut plain)
            .unwrap();
        assert!(!plain.contains("abf-editorial"));
        drop((zip, ordinary));
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&normal).unwrap();

        let html = render_editorial_html(&book, "", &settings, "abf", "en", &edition).unwrap();
        assert!(html.contains("abf-editorial-linen") && html.contains("abf-editorial-orbit"));
    }

    #[test]
    fn override_validation_and_dark_foregrounds_on_quiet_surfaces() {
        let (mut book, mut recipe) = fixture();
        book.chapters.swap(0, 1);
        let plan = EditorialPlan::new(&book, &recipe).unwrap();
        assert!(plan
            .opening(&book.chapters[0])
            .contains("abf-editorial-orbit"));
        assert!(plan
            .opening(&book.chapters[1])
            .contains("abf-editorial-linen"));
        recipe.chapters.push(recipe.chapters[0].clone());
        assert!(EditorialPlan::new(&book, &recipe).is_err());
        recipe.chapters.truncate(1);
        recipe.chapters[0].chapter_id = "typo".into();
        assert!(EditorialPlan::new(&book, &recipe).is_err());
        for foreground in ["#222629", "#46525b", "#3d4e58", "#242a30"] {
            for background in ["#f6f2e9", "#eef4ef", "#eff2f8", "#e2eaf0", "#e9e4f0"] {
                assert!(crate::a11y::contrast_ratio(foreground, background).unwrap() >= 4.5);
            }
        }
    }
}
