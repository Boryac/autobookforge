//! Authored EPUB navigation groups are presentation only and never reorder documents.
use std::collections::{BTreeMap, BTreeSet};

use abf_ir::Book;
use serde::Serialize;

use crate::{html::chapter_doc_path, escape_html, ExportError, RenderedDoc};

/// Author-owned volume membership, keyed to stable chapter IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EpubVolume {
    pub id: String,
    pub name: String,
    pub chapter_ids: Vec<String>,
}

pub struct EpubVolumeNav<'a> {
    by_path: BTreeMap<String, &'a EpubVolume>,
}

impl<'a> EpubVolumeNav<'a> {
    /// Validates everything against this effective book before deriving output paths.
    pub fn new(book: &Book, volumes: &'a [EpubVolume]) -> Result<Self, ExportError> {
        let invalid = |what: &str| ExportError::Layout(format!("Invalid EPUB volume navigation: {what}"));
        let mut indices = BTreeMap::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            if chapter.id.is_empty() || indices.insert(chapter.id.as_str(), index).is_some() {
                return Err(invalid("chapter IDs must be nonempty and unique"));
            }
        }
        if volumes.len() > 200 { return Err(invalid("too many volumes")); }
        let mut ids = BTreeSet::new();
        let mut by_path = BTreeMap::new();
        for volume in volumes {
            if volume.id.is_empty() || volume.id.len() > 48
                || !volume.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || !ids.insert(volume.id.as_str()) || volume.name.trim().is_empty()
                || volume.name.len() > 400 || volume.name.chars().any(char::is_control)
            { return Err(invalid("invalid or duplicate volume ID or invalid title")); }
            for member in &volume.chapter_ids {
                let index = *indices.get(member.as_str()).ok_or_else(|| invalid("unknown member chapter"))?;
                if by_path.insert(chapter_doc_path(index), volume).is_some() {
                    return Err(invalid("duplicate chapter membership"));
                }
            }
        }
        Ok(Self { by_path })
    }

    fn volume(&self, doc: &RenderedDoc) -> Option<&'a EpubVolume> {
        self.by_path.get(doc.path.as_str()).copied()
    }

    pub(crate) fn items(&self, docs: &[RenderedDoc], lang: &str) -> String {
        // Only consecutive spine-order runs share a parent. Reappearing groups may
        // repeat as continuations; chapter targets are emitted exactly once.
        let mut items = String::new();
        let mut open: Option<&str> = None;
        let mut seen = BTreeSet::new();
        let suffix = if lang.get(..2).is_some_and(|s| s.eq_ignore_ascii_case("zh")) { "（续）" } else { " (continued)" };
        for doc in docs.iter().filter(|doc| doc.in_toc) {
            let group = self.volume(doc);
            let id = group.map(|v| v.id.as_str());
            if id != open {
                if open.is_some() { items.push_str("        </ol></li>\n"); }
                if let Some(group) = group {
                    let marker = if seen.insert(group.id.as_str()) { "" } else { suffix };
                    items.push_str(&format!("      <li><span>{}{marker}</span><ol>\n", escape_html(&group.name)));
                }
                open = id;
            }
            let indent = if open.is_some() { "          " } else { "      " };
            items.push_str(&format!("{indent}<li><a href=\"{}\">{}</a></li>\n",
                escape_html(&doc.path), escape_html(&doc.title)));
        }
        if open.is_some() { items.push_str("        </ol></li>\n"); }
        items
    }
}

