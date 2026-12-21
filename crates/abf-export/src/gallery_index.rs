//! Whole-book illustration navigation over already verified named placements.
use std::collections::BTreeMap;

use crate::editorial_figures::PreparedFigures;
use super::{chapter_doc_path, escape_html, chapter_openers::PreparedChapterOpeners};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum GalleryKind { Opener, Body }

pub(super) struct GalleryIndex<'a> {
    entries: BTreeMap<(usize, usize, GalleryKind), &'a str>,
}

fn figure_id(chapter: usize, block: usize, kind: GalleryKind) -> String {
    let role = match kind { GalleryKind::Opener => "opener", GalleryKind::Body => "body" };
    format!("abf-gallery-{role}-{chapter:03}-{block}")
}

impl<'a> GalleryIndex<'a> {
    pub(super) fn new(figures: Option<&'a PreparedFigures<'_>>, openers: Option<&'a PreparedChapterOpeners<'_>>) -> Option<Self> {
        let mut entries = BTreeMap::new();
        if let Some(openers) = openers {
            entries.extend(openers.gallery_captions().map(|(chapter, block, caption)| ((chapter, block, GalleryKind::Opener), caption)));
        }
        if let Some(figures) = figures {
            entries.extend(figures.gallery_captions().map(|(chapter, block, caption)| ((chapter, block, GalleryKind::Body), caption)));
        }
        (entries.len() >= 2).then_some(Self { entries })
    }

    pub(super) fn nav(&self, lang: &str) -> String {
        let label = if zh(lang) { "图版索引" } else { "List of illustrations" };
        let mut items = String::new();
        for (&(chapter, block, kind), caption) in &self.entries {
            let path = chapter_doc_path(chapter);
            let Some(sibling) = path.strip_prefix("text/") else { continue; };
            items.push_str(&format!(
                "<li><a href=\"{}#{}\">{}</a></li>\n",
                escape_html(sibling), figure_id(chapter, block, kind), escape_html(caption),
            ));
        }
        format!("<nav epub:type=\"loi\" id=\"abf-gallery-index\" class=\"abf-gallery-index\" aria-labelledby=\"abf-gallery-heading\" tabindex=\"-1\"><h2 id=\"abf-gallery-heading\">{label}</h2><ol>\n{items}</ol></nav>\n")
    }

    pub(super) fn attach(&self, chapter: usize, block: usize, kind: GalleryKind, figure: String, lang: &str) -> String {
        if !self.entries.contains_key(&(chapter, block, kind)) {
            return figure;
        }
        // The prefix belongs to the verified native figure renderer, never to source HTML.
        let Some(content) = figure.strip_prefix("<figure ") else { return figure; };
        let label = if zh(lang) { "返回图版索引" } else { "Back to the list of illustrations" };
        let id = figure_id(chapter, block, kind);
        format!("<figure id=\"{id}\" tabindex=\"-1\" {content}\n<p class=\"abf-gallery-return\"><a href=\"chapter-000.xhtml#abf-gallery-index\">{label}</a></p>")
    }
}

fn zh(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("zh") || lang.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("zh-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_orders_verified_roles_and_attaches_only_indexed_targets() {
        let plan = GalleryIndex { entries: BTreeMap::from([
            ((1, 2, GalleryKind::Body), "B < original"),
            ((0, 0, GalleryKind::Body), "After heading"),
            ((0, 0, GalleryKind::Opener), "Before heading"),
        ]) };
        let nav = plan.nav("en");
        assert!(nav.find("Before heading").unwrap() < nav.find("After heading").unwrap());
        assert!(nav.find("After heading").unwrap() < nav.find("B &lt; original").unwrap());
        assert!(nav.contains("chapter-001.xhtml#abf-gallery-body-001-2"));
        let figure = "<figure class=\"native\"><figcaption>original</figcaption></figure>";
        let indexed = plan.attach(1, 2, GalleryKind::Body, figure.into(), "en");
        assert!(indexed.contains("id=\"abf-gallery-body-001-2\" tabindex=\"-1\""));
        assert!(indexed.contains("<figcaption>original</figcaption>"));
        assert!(indexed.contains("chapter-000.xhtml#abf-gallery-index"));
        assert_eq!(plan.attach(1, 2, GalleryKind::Opener, figure.into(), "en"), figure);
    }
}
