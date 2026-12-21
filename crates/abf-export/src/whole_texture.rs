
use crate::{whole_book::WholeBookOptions, RenderedDoc};

pub(crate) struct WholePackage<'a> {
    pub options: &'a WholeBookOptions,
    pub edition_history: Option<&'a [crate::PublicEditionHistoryEntry]>,
    pub nav_style: crate::whole_nav::WholeNavStyle,
    /// Already validated by the existing exact Paper001 byte guard.
    pub texture: Option<&'a [u8]>,
    pub chapter_papers: Option<&'a PreparedChapterPapers<'a>>,
    pub opener_asset: Option<(&'a str, &'a [u8], crate::editorial_figures::VerifiedFigureCredit)>,
}

pub(crate) const CSS: &str = r#"
/* Paper001 grayscale derivative (ambientCG, CC0 1.0); decorative, no added text. */
.abf-whole-textured .abf-candidate-opener {
  background-color:#f6f2e8;
  background-image:url(images/editorial-paper.png);
  background-repeat:repeat;
  background-size:14em 14em;
  background-blend-mode:multiply;
  box-sizing:border-box;
  padding-inline:1em;
}
@media print {
  .abf-whole-textured .abf-candidate-opener { background:white !important; }
}
"#;

pub(crate) fn credits(body_class: &str, lang: &str) -> RenderedDoc {
    let zh = lang.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("zh"));
    let title = if zh { "章首纸纹来源" } else { "Chapter paper credit" };
    let detail = if zh {
        "章首背景使用 ambientCG Paper001 的本地灰阶衍生纸纹。正文未加纹理。"
    } else {
        "Chapter openers use a local grayscale derivative of ambientCG Paper001. The reading body is untextured."
    };
    let fragment = format!(
        "<section epub:type=\"backmatter credits\" class=\"abf-whole-rear\"><h1>{title}</h1><p>{detail}</p><p><a href=\"https://ambientcg.com/view?id=Paper001\">ambientCG Paper001</a> · <a href=\"https://creativecommons.org/publicdomain/zero/1.0/\">CC0 1.0</a></p></section>"
    );
    RenderedDoc { path: "text/paper-credits.xhtml".into(), title: title.into(),
        content: crate::html::xhtml_document(title, body_class, lang, &fragment), in_toc: true }
}

/// Explicit opener paper treatments for one exact whole-book manuscript.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterPaper {
    None,
    Paper001,
    Paper003,
    Paper003Soft,
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterPaperAssignment {
    pub chapter_id: String,
    pub heading_fingerprint: String,
    pub paper: ChapterPaper,
}

/// Source-bound choices and exact local asset bytes; no implicit paper or fetch.
pub struct ChapterPaperPlan<'a> {
    pub source_blake3: &'a str,
    pub assignments: &'a [ChapterPaperAssignment],
    pub paper001: Option<&'a [u8]>,
    pub paper003: Option<&'a [u8]>,
}

const PAPER003_BLAKE3: &str =
    "438f2f7f3d5814bc3bc964b61d9cd5884916adf121bb0a6d158d46cb90608fd1";

pub(crate) struct PreparedChapterPapers<'a> {
    slots: Vec<ChapterPaper>,
    pub paper001: Option<&'a [u8]>,
    pub paper003: Option<&'a [u8]>,
}

/// Check the manuscript, heading anchors, and exact required asset set without writing.
pub fn validate_chapter_papers(
    book: &abf_ir::Book, settings: &abf_layout::LayoutSettings,
    source: &[u8], plan: &ChapterPaperPlan<'_>,
) -> Result<(), crate::ExportError> {
    PreparedChapterPapers::new(book, settings, source, plan).map(|_| ())
}

impl<'a> PreparedChapterPapers<'a> {
    pub(crate) fn new(
        book: &abf_ir::Book, settings: &abf_layout::LayoutSettings,
        source: &[u8], plan: &ChapterPaperPlan<'a>,
    ) -> Result<Self, crate::ExportError> {
        use abf_ir::content_fingerprint;
        let invalid = |why: &str| crate::ExportError::Layout(format!("Chapter paper: {why}"));
        if source.is_empty() || source.len() > 8 * 1024 * 1024
            || content_fingerprint(source) != plan.source_blake3
        {
            return Err(invalid("source fingerprint does not match the exact manuscript"));
        }
        if !(1..=64).contains(&book.chapters.len()) || plan.assignments.len() != book.chapters.len() {
            return Err(invalid("provide one explicit paper treatment for each of 1–64 chapters"));
        }
        let mut ids = std::collections::BTreeMap::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            if chapter.id.trim().is_empty() || ids.insert(chapter.id.as_str(), index).is_some() {
                return Err(invalid("each chapter needs a unique nonblank ID"));
            }
        }
        let mut slots = vec![None; book.chapters.len()];
        for assignment in plan.assignments {
            let index = *ids.get(assignment.chapter_id.as_str())
                .ok_or_else(|| invalid("unknown chapter ID"))?;
            let (_, heading) = crate::chapter_opener_anchor_candidate(&book.chapters[index], settings)
                .ok_or_else(|| invalid("chapter needs a real first visible authored heading"))?;
            if crate::figure_block_fingerprint(heading) != assignment.heading_fingerprint
                || slots[index].replace(assignment.paper).is_some()
            {
                return Err(invalid("stale or duplicate chapter heading assignment"));
            }
        }
        let slots = slots.into_iter().collect::<Option<Vec<_>>>()
            .ok_or_else(|| invalid("missing chapter treatment"))?;
        let uses_crease = slots.iter().any(|paper| matches!(paper, ChapterPaper::Paper003 | ChapterPaper::Paper003Soft));
        if slots.contains(&ChapterPaper::Paper001) != plan.paper001.is_some()
            || uses_crease != plan.paper003.is_some()
        {
            return Err(invalid("supply only the approved PNGs selected in the chapter treatments"));
        }
        if let Some(paper) = plan.paper001 { crate::validate_editorial_texture(paper)?; }
        if let Some(paper) = plan.paper003 {
            if paper.len() != 49_278 || !paper.starts_with(b"\x89PNG\r\n\x1a\n")
                || content_fingerprint(paper) != PAPER003_BLAKE3
            {
                return Err(invalid("expected exact locally verified Paper003 crease PNG"));
            }
        }
        Ok(Self { slots, paper001: plan.paper001, paper003: plan.paper003 })
    }

    pub(crate) fn has_texture(&self) -> bool {
        self.paper001.is_some() || self.paper003.is_some()
    }

    /// Modify only the renderer-owned opening body tag for the exact chapter leaf.
    pub(crate) fn mark_chapters(
        &self, docs: &mut [RenderedDoc], body_class: &str,
    ) -> Result<(), crate::ExportError> {
        let tag = format!("\n<body class=\"{}\">", crate::escape_html(body_class));
        for (index, paper) in self.slots.iter().enumerate() {
            let marker = match paper {
                ChapterPaper::None => continue,
                ChapterPaper::Paper001 => "abf-chapter-paper-fiber",
                ChapterPaper::Paper003 => "abf-chapter-paper-crease",
                ChapterPaper::Paper003Soft => "abf-chapter-paper-crease-soft",
            };
            let path = crate::html::chapter_doc_path(index);
            let doc = docs.get_mut(index).filter(|doc| doc.path == path && doc.content.contains(&tag))
                .ok_or_else(|| crate::ExportError::Layout("Chapter paper: could not identify the exact rendered chapter".into()))?;
            let styled = format!("\n<body class=\"{} {marker}\">", crate::escape_html(body_class));
            doc.content = doc.content.replacen(&tag, &styled, 1);
        }
        Ok(())
    }

    pub(crate) fn css(&self) -> String {
        let mut css = String::new();
        for (selected, class, image) in [
            (self.paper001.is_some(), "abf-chapter-paper-fiber", "images/editorial-paper.png"),
            (self.slots.contains(&ChapterPaper::Paper003), "abf-chapter-paper-crease", "images/editorial-paper-crease.png"),
        ] {
            if selected {
                css.push_str(&format!("\n.{class} .abf-candidate-opener {{background-color:#f6f2e8;background-image:url({image});background-repeat:repeat;background-size:14em 14em;background-blend-mode:multiply;box-sizing:border-box;padding-inline:1em;}}\n@media print {{ .{class} .abf-candidate-opener {{background:white !important;}} }}\n"));
            }
        }
        if self.slots.contains(&ChapterPaper::Paper003Soft) {
            // The uniform top fill softens the exact approved tile, without filtering or
            // replacing any file. Keep a muted solid fallback for readers without layer support.
            css.push_str("\n.abf-chapter-paper-crease-soft .abf-candidate-opener {background-color:#f6f2e8;background-image:linear-gradient(rgba(246,242,232,.68),rgba(246,242,232,.68)),url(images/editorial-paper-crease.png);background-repeat:no-repeat,repeat;background-size:100% 100%,14em 14em;background-blend-mode:normal,multiply;box-sizing:border-box;padding-inline:1em;}\n@media print { .abf-chapter-paper-crease-soft .abf-candidate-opener {background:white !important;} }\n");
        }
        css
    }

    pub(crate) fn credits(&self, body_class: &str, lang: &str) -> RenderedDoc {
        let zh = lang.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("zh"));
        let title = if zh { "章首纸纹来源" } else { "Chapter paper credits" };
        let detail = if zh { "指定章首使用本地灰阶纸纹；正文不使用纸纹。" }
            else { "Selected chapter openers use local grayscale paper derivatives. The reading body is untextured." };
        let mut links = String::new();
        for (present, id) in [(self.paper001.is_some(), "Paper001"), (self.paper003.is_some(), "Paper003")] {
            if present {
                links.push_str(&format!("<li><a href=\"https://ambientcg.com/view?id={id}\">ambientCG {id}</a> · <a href=\"https://creativecommons.org/publicdomain/zero/1.0/\">CC0 1.0</a></li>"));
            }
        }
        let fragment = format!("<section epub:type=\"backmatter credits\" class=\"abf-whole-rear\"><h1>{title}</h1><p>{detail}</p><ul>{links}</ul></section>");
        RenderedDoc { path: "text/paper-credits.xhtml".into(), title: title.into(),
            content: crate::html::xhtml_document(title, body_class, lang, &fragment), in_toc: true }
    }
}


#[cfg(test)]
mod chapter_paper_tests {
    use super::*;
    use crate::{EpubExporter, WholeBookEdition, WholeBookNotes};
    use abf_ir::{Block, Book, BookMeta, Chapter, Span};
    use abf_layout::LayoutSettings;
    use std::io::Read;
    use std::path::Path;

    const FIBER: &[u8] = include_bytes!("../../../assets/premium-textures/paper-fiber-neutral.png");
    const CREASE: &[u8] = include_bytes!("../../../assets/premium-textures/paper-crease-neutral.png");
    const SOURCE: &str = "# 河岸的薄紙\n\n遠處有水，近處有一頁乾紙。\n\n# 折疊的信\n\n折痕當中不藏另一行字。\n\n# 白頁的回聲\n\n把紙收好，再去看河。\n";

    fn fixture() -> (Book, Vec<ChapterPaperAssignment>) {
        let mut book = Book::new(BookMeta {
            title: "紙上三景".into(), language: Some("zh-TW".into()),
            rights: Some("本次試排文字為原創；章首紙紋另列來源。".into()), ..Default::default()
        });
        let treatments = [ChapterPaper::Paper001, ChapterPaper::Paper003, ChapterPaper::None];
        let mut plan = Vec::new();
        for (index, (part, paper)) in SOURCE.split("# ").filter(|p| !p.is_empty()).zip(treatments).enumerate() {
            let mut lines = part.lines().filter(|line| !line.is_empty());
            let title = lines.next().unwrap();
            let text = lines.next().unwrap();
            let start = SOURCE.find(title).unwrap();
            let id = format!("ch{index:03}");
            let heading = Block::heading(1, title).with_span(Span::new(start, start + title.len()));
            plan.push(ChapterPaperAssignment { chapter_id: id.clone(), heading_fingerprint: crate::figure_block_fingerprint(&heading), paper });
            let mut chapter = Chapter::new(&id, title);
            chapter.push(heading);
            chapter.push(Block::paragraph(text));
            book.push(chapter);
        }
        (book, plan)
    }

    fn files(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        (0..zip.len()).map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().to_owned(), data)
        }).collect()
    }

    #[test]
    fn actual_three_chapter_papers_are_exclusive_source_bound_and_do_not_change_text() {
        let (book, mut assignments) = fixture();
        let settings = LayoutSettings::default();
        let source = SOURCE.as_bytes();
        let digest = abf_ir::content_fingerprint(source);
        let plan = ChapterPaperPlan { source_blake3: &digest, assignments: &assignments, paper001: Some(FIBER), paper003: Some(CREASE) };
        validate_chapter_papers(&book, &settings, source, &plan).unwrap();
        assert!(validate_chapter_papers(&book, &settings, b"Stale manuscript", &plan).is_err());
        assert!(validate_chapter_papers(&book, &settings, source,
            &ChapterPaperPlan { paper003: None, ..plan }).is_err());
        let mut altered = CREASE.to_vec();
        altered[100] ^= 1;
        let invalid = ChapterPaperPlan { paper003: Some(&altered), ..plan };
        assert!(validate_chapter_papers(&book, &settings, source, &invalid).is_err());
        let mut stale = fixture().1; stale[0].heading_fingerprint = "bad".into();
        assert!(validate_chapter_papers(&book, &settings, source,
            &ChapterPaperPlan { assignments: &stale, ..plan }).is_err());
        let mut duplicate = fixture().1; duplicate[1].chapter_id = duplicate[0].chapter_id.clone();
        duplicate[1].heading_fingerprint = duplicate[0].heading_fingerprint.clone();
        assert!(validate_chapter_papers(&book, &settings, source,
            &ChapterPaperPlan { assignments: &duplicate, ..plan }).is_err());

        let own_dir = std::env::temp_dir().join(format!("abf-chapter-paper-test-{}", std::process::id()));
        std::fs::create_dir(&own_dir).unwrap();
        let opts = WholeBookOptions { cover_page: false, half_title: true,
            notes: WholeBookNotes::BookEndnotes, rear_rights: true, edition_note: None };
        let edition = WholeBookEdition { profile_id: "folio-quiet", options: &opts, figures: None };
        let exporter = EpubExporter::new("", "abf-cjk", settings, "zh-TW");
        let selected = own_dir.join("chapter-papers-three.epub");
        let plain = own_dir.join("chapter-papers-control.epub");
        let rejected = own_dir.join("chapter-papers-rejected.epub");
        exporter.export_with_whole_book_chapter_papers(&book, None, &[], &[], &edition, source, &plan, &selected).unwrap();
        exporter.export_with_whole_book_edition(&book, None, &[], &[], &edition, &plain).unwrap();
        assert!(exporter.export_with_whole_book_chapter_papers(&book, None, &[], &[], &edition, source, &invalid, &rejected).is_err());
        assert!(!rejected.exists());
        let styled = files(&selected);
        let standard = files(&plain);
        assert_eq!(styled["OEBPS/images/editorial-paper.png"], FIBER);
        assert_eq!(styled["OEBPS/images/editorial-paper-crease.png"], CREASE);
        let markup = |set: &std::collections::BTreeMap<String, Vec<u8>>, path: &str| {
            String::from_utf8(set[path].clone()).unwrap()
        };
        for (idx, class) in [" abf-chapter-paper-fiber", " abf-chapter-paper-crease", ""].iter().enumerate() {
            let path = format!("OEBPS/text/chapter-{idx:03}.xhtml");
            let leaf = markup(&styled, &path);
            assert_eq!(leaf.replace(class, ""), markup(&standard, &path));
        }
        assert_eq!(styled["OEBPS/text/rights.xhtml"], standard["OEBPS/text/rights.xhtml"]);
        let credit = markup(&styled, "OEBPS/text/paper-credits.xhtml");
        assert!(credit.contains("Paper001") && credit.contains("Paper003"));
        let css = markup(&styled, "OEBPS/style.css");
        assert!(css.contains(".abf-chapter-paper-fiber .abf-candidate-opener"));
        assert!(css.contains(".abf-chapter-paper-crease .abf-candidate-opener"));
        let opf = markup(&styled, "OEBPS/content.opf");
        assert!(opf.contains("images/editorial-paper-crease.png"));

        assignments[1].paper = ChapterPaper::Paper003Soft;
        let soft_plan = ChapterPaperPlan { source_blake3: &digest, assignments: &assignments, paper001: Some(FIBER), paper003: Some(CREASE) };
        assert!(validate_chapter_papers(&book, &exporter.settings, source,
            &ChapterPaperPlan { paper003: None, ..soft_plan }).is_err());
        let soft = own_dir.join("chapter-papers-soft.epub");
        exporter.export_with_whole_book_chapter_papers(&book, None, &[], &[], &edition, source, &soft_plan, &soft).unwrap();
        let softened = files(&soft);
        assert_eq!(softened.keys().collect::<Vec<_>>(), styled.keys().collect::<Vec<_>>());
        for (path, data) in &styled {
            if path != "OEBPS/style.css" && path != "OEBPS/text/chapter-001.xhtml" {
                assert_eq!(data, &softened[path], "{path}");
            }
        }
        assert_eq!(markup(&softened, "OEBPS/text/chapter-001.xhtml"),
            markup(&styled, "OEBPS/text/chapter-001.xhtml").replace(" abf-chapter-paper-crease", " abf-chapter-paper-crease-soft"));
        let css = markup(&softened, "OEBPS/style.css");
        assert!(css.contains(".abf-chapter-paper-crease-soft .abf-candidate-opener"));
        assert!(!css.contains(".abf-chapter-paper-crease .abf-candidate-opener"));
        assert!(css.contains("background:white !important"));

        assignments[1].paper = ChapterPaper::None;
        let fiber_only = ChapterPaperPlan { source_blake3: &digest, assignments: &assignments, paper001: Some(FIBER), paper003: None };
        let one = own_dir.join("chapter-papers-fiber-only.epub");
        exporter.export_with_whole_book_chapter_papers(&book, None, &[], &[], &edition, source, &fiber_only, &one).unwrap();
        let f = files(&one);
        assert!(!f.contains_key("OEBPS/images/editorial-paper-crease.png") && !markup(&f, "OEBPS/text/paper-credits.xhtml").contains("Paper003"));
        assert!(!markup(&f, "OEBPS/style.css").contains("editorial-paper-crease"));
        for slot in &mut assignments { slot.paper = ChapterPaper::None; }
        let none = ChapterPaperPlan { source_blake3: &digest, assignments: &assignments, paper001: None, paper003: None };
        let no_paper = own_dir.join("chapter-papers-explicit-none.epub");
        exporter.export_with_whole_book_chapter_papers(&book, None, &[], &[], &edition, source, &none, &no_paper).unwrap();
        assert_eq!(std::fs::read(&no_paper).unwrap(), std::fs::read(&plain).unwrap());
        // Opt-in local QA can retain the actual emitted artifacts, never overwrite.
        if let Some(folder) = std::env::var_os("ABF_P43_PROOF_OUT") {
            let folder = std::path::PathBuf::from(folder);
            for file in [&selected, &plain, &one, &no_paper] {
                let mut src = std::fs::File::open(file).unwrap();
                let mut dst = std::fs::File::create_new(folder.join(file.file_name().unwrap())).unwrap();
                std::io::copy(&mut src, &mut dst).unwrap();
            }
        }
        for file in &[(selected), (plain), (one), (no_paper), (soft)] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(own_dir).unwrap();
    }
}

