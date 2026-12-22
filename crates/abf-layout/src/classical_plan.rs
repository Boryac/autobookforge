//! Explicit author-selected chapter pacing for a classical reflow edition.
use abf_ir::{Book, BlockKind, content_fingerprint, text_fingerprint};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassicalOpening { Threshold, Record, Return }

impl ClassicalOpening {
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Threshold => "abf-classical-threshold",
            Self::Record => "abf-classical-record",
            Self::Return => "abf-classical-return",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassicalStanza {
    /// Zero-based index in the effective chapter's authored blocks, before rendering.
    pub block_index: usize,
    pub text_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassicalChapter {
    pub chapter_id: String,
    pub expected_title: String,
    pub opening: ClassicalOpening,
    #[serde(default)]
    pub stanza: Option<ClassicalStanza>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassicalChapterPlan {
    pub schema_version: u16,
    pub manuscript_blake3: String,
    pub chapters: Vec<ClassicalChapter>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedClassicalChapter {
    pub opening: ClassicalOpening,
    pub stanza_block_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClassicalPlanError {
    #[error("classical layout plan has an unsupported version or an invalid size")]
    InvalidPlan,
    #[error("classical layout plan does not match this manuscript version")]
    StaleManuscript,
    #[error("classical layout plan refers to a missing, repeated, or changed chapter")]
    InvalidChapter,
    #[error("classical layout stanza must exactly match the selected multiline verse")]
    InvalidStanza,
}

impl ClassicalChapterPlan {
    /// Resolve author choices against exact source bytes and the effective book.
    /// The returned slots follow effective chapter order, never plan order.
    pub fn resolve(&self, source: &[u8], book: &Book) -> Result<Vec<Option<ResolvedClassicalChapter>>, ClassicalPlanError> {
        if self.schema_version != 1 || source.is_empty() || source.len() > 32 * 1024 * 1024
            || self.chapters.is_empty() || self.chapters.len() > 256 || book.chapters.len() > 4096 {
            return Err(ClassicalPlanError::InvalidPlan);
        }
        if self.manuscript_blake3 != content_fingerprint(source) {
            return Err(ClassicalPlanError::StaleManuscript);
        }
        let mut by_id = BTreeMap::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            if !valid_field(&chapter.id, 256) || by_id.insert(chapter.id.as_str(), (index, chapter)).is_some() {
                return Err(ClassicalPlanError::InvalidChapter);
            }
        }
        let mut resolved = vec![None; book.chapters.len()];
        for selection in &self.chapters {
            let (index, chapter) = by_id.get(selection.chapter_id.as_str()).copied()
                .ok_or(ClassicalPlanError::InvalidChapter)?;
            if resolved[index].is_some() || !valid_field(&selection.expected_title, 1024)
                || chapter.title != selection.expected_title {
                return Err(ClassicalPlanError::InvalidChapter);
            }
            if let Some(stanza) = &selection.stanza {
                let block = chapter.blocks.get(stanza.block_index).ok_or(ClassicalPlanError::InvalidStanza)?;
                if block.kind != BlockKind::Verse || block.text.len() > 8192
                    || !valid_lines(&block.text) || text_fingerprint(&block.text) != stanza.text_blake3 {
                    return Err(ClassicalPlanError::InvalidStanza);
                }
            }
            resolved[index] = Some(ResolvedClassicalChapter {
                opening: selection.opening,
                stanza_block_index: selection.stanza.as_ref().map(|stanza| stanza.block_index),
            });
        }
        Ok(resolved)
    }
}

fn valid_field(field: &str, max_bytes: usize) -> bool {
    !field.trim().is_empty() && field.len() <= max_bytes && !field.chars().any(char::is_control)
}

fn valid_lines(text: &str) -> bool {
    let mut count = 0;
    for line in text.split('\n') {
        if !valid_field(line, 1024) { return false; }
        count += 1;
    }
    (2..=64).contains(&count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn fixture() -> (Book, ClassicalChapterPlan) {
        let mut book = Book::new(BookMeta::default());
        let mut record = Chapter::new("record", "记水");
        record.push(Block::paragraph("因记四句："));
        record.push(Block::verse(["霜薄收桥影，", "船迟认旧灯。", "水低石有字，", "不刻是来春。"]));
        book.push(Chapter::new("first", "薄霜"));
        book.push(record);
        book.push(Chapter::new("last", "归扇"));
        let plan = ClassicalChapterPlan { schema_version: 1, manuscript_blake3: content_fingerprint(b"actual bytes"), chapters: vec![
            ClassicalChapter { chapter_id: "last".into(), expected_title: "归扇".into(), opening: ClassicalOpening::Return, stanza: None },
            ClassicalChapter { chapter_id: "record".into(), expected_title: "记水".into(), opening: ClassicalOpening::Record,
                stanza: Some(ClassicalStanza { block_index: 1, text_blake3: text_fingerprint(&book.chapters[1].blocks[1].text) }) },
        ] };
        (book, plan)
    }

    #[test]
    fn preserves_order_leaves_unspecified_chapter_alone_and_selects_only_the_authored_stanza() {
        let (book, plan) = fixture();
        let original = book.clone();
        let slots = plan.resolve(b"actual bytes", &book).unwrap();
        assert_eq!(slots, [None, Some(ResolvedClassicalChapter { opening: ClassicalOpening::Record, stanza_block_index: Some(1) }),
            Some(ResolvedClassicalChapter { opening: ClassicalOpening::Return, stanza_block_index: None })]);
        assert_eq!(book, original);
    }

    #[test]
    fn refuses_changed_source_duplicate_chapter_or_stale_live_title() {
        let (mut book, mut plan) = fixture();
        assert_eq!(plan.resolve(b"other bytes", &book), Err(ClassicalPlanError::StaleManuscript));
        book.chapters[1].title.push('!');
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidChapter));
        book.chapters[1].title.pop();
        plan.chapters.push(plan.chapters[0].clone());
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidChapter));
        plan.chapters.pop();
        book.chapters[0].id = book.chapters[1].id.clone();
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidChapter));
    }

    #[test]
    fn never_promotes_prose_or_retargets_a_moved_stanza() {
        let (mut book, plan) = fixture();
        book.chapters[1].blocks.swap(0, 1);
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidStanza));
        book.chapters[1].blocks.swap(0, 1);
        book.chapters[1].blocks[1].kind = BlockKind::Paragraph;
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidStanza));
        book.chapters[1].blocks[1].kind = BlockKind::Verse;
        book.chapters[1].blocks[1].text.push('!');
        assert_eq!(plan.resolve(b"actual bytes", &book), Err(ClassicalPlanError::InvalidStanza));
    }
}

