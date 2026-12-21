//! Opt-in scholarly HTML edition with logical references and an exact-position term index.
//! Numeric print-page indexes require a separately measured page map; this HTML does not invent one.

use abf_ir::Book;
use abf_layout::{
    classify,
    scholarly::{compile_scholarly, IndexEntry, LinkMode, Run, ScholarlyBlock, ScholarlyError},
    BlockClass, LayoutSettings,
};
use std::fmt::Write as _;

use crate::html::{escape_html, xhtml_document, RenderedDoc};

fn render_runs(runs: &[Run], from: usize, lang: &str, verse: bool, mode: LinkMode, out: &mut String) {
    for run in runs {
        match run {
            Run::Text(text) => {
                let rendered = escape_html(text);
                if verse { out.push_str(&rendered.replace('\n', "<br/>")); }
                else { out.push_str(&rendered); }
            }
            Run::Reference(target) => {
                write!(
                    out, "<a class=\"abf-xref\" href=\"{}\">{}</a>",
                    escape_html(&target.href(from, mode)),
                    escape_html(&target.label(lang)),
                ).expect("writing to String cannot fail");
            }
            Run::IndexMarker(occurrence) => {
                write!(out, "<span class=\"abf-index-anchor\" id=\"{}\"></span>", escape_html(&occurrence.anchor))
                    .expect("writing to String cannot fail");
            }
        }
    }
}

/// Generate one self-contained scholarly HTML document. Numbered references and
/// index entries resolve to this document's real IDs, including bilingual runs.
/// Malformed or unresolved references are reported rather than emitted as dead links.
pub fn render_scholarly_html(
    book: &Book,
    settings: &LayoutSettings,
    language: &str,
) -> Result<String, ScholarlyError> {
    let plan = compile_scholarly(book)?;
    let language = if language.trim().is_empty() {
        book.meta.language.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("zh-CN")
    } else {
        language
    };
    let title = escape_html(&book.meta.title);
    let mut out = format!(
        r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><title>{title}</title><style>body{{margin:auto;max-width:72ch;padding:1rem;font-family:system-ui,sans-serif;line-height:1.6}}.abf-quote{{border-inline-start:3px solid #777;padding-inline-start:1em}}.abf-translation{{display:block;color:#494949}}.abf-xref-label{{font-weight:650}}.abf-index-anchor{{scroll-margin-top:2em}}.abf-index-anchor:target{{border-inline-start:3px solid #164fa5}}a:focus-visible{{outline:2px solid #164fa5}}@media print{{body{{max-width:none}}}}</style></head><body><header><h1>{title}</h1></header><nav aria-label="目录"><ol>"#,
        escape_html(language)
    );
    for (i, chapter) in book.chapters.iter().enumerate() {
        writeln!(out, r##"<li><a href="#abf-scholarly-chapter-{i}">{}</a></li>"##, escape_html(&chapter.title)).unwrap();
    }
    if !plan.index.is_empty() {
        out.push_str("<li><a href=\"#abf-scholarly-index\">术语索引</a></li>\n");
    }
    out.push_str("</ol></nav><main>\n");

    for (i, (chapter, planned)) in book.chapters.iter().zip(&plan.chapters).enumerate() {
        render_section(chapter, planned, i, settings, language, LinkMode::SingleDocument, &mut out);
    }

    if !plan.index.is_empty() {
        render_index(&plan.index, LinkMode::SingleDocument, &mut out);
    }
    out.push_str("</main></body></html>\n");
    Ok(out)
}

fn render_section(
    chapter: &abf_ir::Chapter,
    planned: &[ScholarlyBlock],
    i: usize,
    settings: &LayoutSettings,
    language: &str,
    mode: LinkMode,
    out: &mut String,
) {
    writeln!(out, "<section id=\"abf-scholarly-chapter-{i}\" aria-labelledby=\"abf-scholarly-title-{i}\"><h2 id=\"abf-scholarly-title-{i}\">{}</h2>", escape_html(&chapter.title)).unwrap();
    for (block, rendered) in chapter.blocks.iter().zip(planned) {
        let class = classify(block, settings);
        let tag: &str = match class {
            BlockClass::Heading { level: 1 | 2 | 3 } => "h3",
            BlockClass::Heading { level: 4 } => "h4",
            BlockClass::Heading { level: 5 } => "h5",
            BlockClass::Heading { .. } => "h6",
            BlockClass::Quote => "blockquote",
            BlockClass::Sidebar => "aside",
            BlockClass::KnowledgeBox | BlockClass::Exercise => "div",
            _ => "p",
        };
        write!(out, "<{tag} class=\"{}\"", class.css_class()).unwrap();
        if let Some(target) = &rendered.target {
            write!(out, " id=\"{}\"", escape_html(&target.anchor)).unwrap();
        }
        out.push('>');
        if let Some(target) = &rendered.target {
            write!(out, "<span class=\"abf-xref-label\">{}</span> ", escape_html(&target.label(language))).unwrap();
        }
        let verse = class == BlockClass::Verse;
        render_runs(&rendered.source, i, language, verse, mode, out);
        if let Some(translated) = &rendered.translation {
            out.push_str("<span class=\"abf-translation\">");
            render_runs(translated, i, language, verse, mode, out);
            out.push_str("</span>");
        }
        writeln!(out, "</{tag}>").unwrap();
    }
    out.push_str("</section>\n");
}

fn render_index(index: &[IndexEntry], mode: LinkMode, out: &mut String) {
    out.push_str("<section id=\"abf-scholarly-index\"><h2>术语索引</h2><dl>\n");
    for entry in index {
        let term = escape_html(&entry.term);
        writeln!(out, "<dt>{term}</dt>").unwrap();
        for (i, occurrence) in entry.occurrences.iter().enumerate() {
            let chapter = occurrence.location.chapter + 1;
            let number = i + 1;
            writeln!(
                out, "<dd><a aria-label=\"{term}，第 {number} 处出现\" href=\"{}\">第 {chapter} 章 · 第 {number} 处</a></dd>",
                escape_html(&occurrence.href(usize::MAX, mode))
            ).unwrap();
        }
    }
    out.push_str("</dl></section>\n");
}

/// Chapter XHTML documents and optional linked index for the scholarly EPUB spine.
pub(crate) fn render_scholarly_xhtml(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    language: &str,
) -> Result<Vec<RenderedDoc>, ScholarlyError> {
    let plan = compile_scholarly(book)?;
    let mut docs = Vec::with_capacity(plan.chapters.len() + usize::from(!plan.index.is_empty()));
    for (i, (chapter, planned)) in book.chapters.iter().zip(&plan.chapters).enumerate() {
        let mut body = String::from("<main id=\"bodymatter\" epub:type=\"bodymatter\">\n");
        render_section(chapter, planned, i, settings, language, LinkMode::ChapterXhtml, &mut body);
        body.push_str("</main>\n");
        docs.push(RenderedDoc {
            path: format!("text/chapter-{i:03}.xhtml"),
            title: chapter.title.clone(),
            content: xhtml_document(&chapter.title, body_class, language, &body),
            in_toc: true,
        });
    }
    if !plan.index.is_empty() {
        let mut body = String::new();
        render_index(&plan.index, LinkMode::ChapterXhtml, &mut body);
        docs.push(RenderedDoc {
            path: "text/scholarly-index.xhtml".into(),
            title: "术语索引".into(),
            content: xhtml_document("术语索引", body_class, language, &body),
            in_toc: true,
        });
    }
    Ok(docs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    #[test]
    fn html_resolves_references_and_exact_index_locations_with_escaping() {
        let mut book = Book::new(BookMeta { title: "< 讲义 >".into(), ..BookMeta::default() });
        let mut first = Chapter::new("intro", "导读");
        first.push(Block::paragraph("详见 [[ref:fig:demo]] 与 <script>。[[idx:A&B]]"));
        book.push(first);
        let mut second = Chapter::new("demo", "图例");
        second.push(Block::paragraph("{#fig:demo} 示例图[[idx:A&B]]").with_translation("Figure [[ref:fig:demo]]"));
        book.push(second);
        let html = render_scholarly_html(&book, &LayoutSettings::default(), "zh-CN").unwrap();
        assert_eq!(html.matches("href=\"#abf-xref-fig-demo\">图 2.1").count(), 2);
        assert_eq!(html.matches("id=\"abf-xref-fig-demo\"").count(), 1);
        for index in 1..=2 {
            assert!(html.contains(&format!("id=\"abf-index-{index}\"")));
            assert!(html.contains(&format!("href=\"#abf-index-{index}\"")));
        }
        assert!(html.contains("<dt>A&amp;B</dt>"));
        assert!(html.contains("第 2 章 · 第 2 处"));
        assert!(!html.contains("<script"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("[[ref:") && !html.contains("{#fig:"));
        assert!(html.contains("class=\"abf-translation\""));
    }

    #[test]
    fn html_rejects_unresolved_targets_instead_of_linking_nowhere() {
        let mut book = Book::default();
        let mut ch = Chapter::new("intro", "导读");
        ch.push(Block::paragraph("[[ref:sec:missing]]"));
        book.push(ch);
        assert!(matches!(
            render_scholarly_html(&book, &LayoutSettings::default(), "zh-CN"),
            Err(ScholarlyError::UnknownTarget { .. })
        ));
    }
}
