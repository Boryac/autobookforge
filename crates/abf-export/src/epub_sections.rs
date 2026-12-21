//! Typed chapter subtrees for the explicitly selected Markdown EPUB route.
use abf_ir::{BlockKind, Book};
use crate::{escape_html, ExportError};
use std::fmt::Write as _;

#[derive(Debug)]
struct Heading {
    block_index: usize,
    label: String,
}

#[derive(Debug)]
struct Section {
    heading: Heading,
    subsections: Vec<Heading>,
}

pub(crate) struct SectionNavigation {
    chapters: Vec<Vec<Section>>,
}

fn valid_label(label: &str) -> bool {
    !label.trim().is_empty() && label.len() <= 512
        && !label.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}

pub(crate) fn fragment(chapter: usize, block: usize) -> String {
    format!("abf-section-{chapter:03}-{block}")
}

impl SectionNavigation {
    pub(crate) fn prepare(book: &Book) -> Result<Self, ExportError> {
        let invalid = |why: &str| ExportError::Layout(format!("EPUB section navigation: {why}"));
        if book.chapters.is_empty() || book.chapters.len() > 4096 {
            return Err(invalid("requires 1 to 4096 authored chapters"));
        }
        let mut chapters = Vec::with_capacity(book.chapters.len());
        let mut total = 0;
        for chapter in &book.chapters {
            let Some(first) = chapter.blocks.first() else {
                return Err(invalid("each chapter must start with an authored level-one heading"));
            };
            if first.kind != (BlockKind::Heading { level: 1 }) || !valid_label(&first.text) {
                return Err(invalid("each chapter must start with a bounded nonblank level-one heading"));
            }
            let mut sections: Vec<Section> = Vec::new();
            for (block_index, block) in chapter.blocks.iter().enumerate().skip(1) {
                let BlockKind::Heading { level } = block.kind else { continue; };
                total += 1;
                if total > 256 || !valid_label(&block.text) {
                    return Err(invalid("at most 256 bounded nonblank section labels are supported"));
                }
                let heading = Heading { block_index, label: block.text.clone() };
                match level {
                    2 => sections.push(Section { heading, subsections: Vec::new() }),
                    3 => sections.last_mut().ok_or_else(|| invalid("level-three heading has no level-two parent in its chapter"))?.subsections.push(heading),
                    _ => return Err(invalid("each chapter supports only level-two and level-three section headings")),
                }
            }
            chapters.push(sections);
        }
        if total == 0 {
            return Err(invalid("requires at least one authored level-two heading"));
        }
        Ok(Self { chapters })
    }

    pub(crate) fn write_children(&self, out: &mut String, chapter: usize, document: &str) -> bool {
        let Some(sections) = self.chapters.get(chapter).filter(|sections| !sections.is_empty()) else {
            return false;
        };
        let link = |out: &mut String, heading: &Heading| {
            let _ = write!(out, "<a href=\"{}#{}\">{}</a>", escape_html(document),
                fragment(chapter, heading.block_index), escape_html(&heading.label));
        };
        out.push_str("<ol>");
        for section in sections {
            out.push_str("<li>");
            link(out, &section.heading);
            if !section.subsections.is_empty() {
                out.push_str("<ol>");
                for subsection in &section.subsections {
                    out.push_str("<li>");
                    link(out, subsection);
                    out.push_str("</li>");
                }
                out.push_str("</ol>");
            }
            out.push_str("</li>");
        }
        out.push_str("</ol>");
        true
    }
}
