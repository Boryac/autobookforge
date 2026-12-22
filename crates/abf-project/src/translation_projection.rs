//! Bind precisely selected, current reviewed local translations to a new Book IR.
use super::{language, TranslationError, TranslationMemory};
use abf_ir::{content_fingerprint, BlockKind, Book};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BilingualSelection {
    pub schema_version: u8,
    pub source_language: String,
    pub target_language: String,
    pub units: Vec<BilingualUnit>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BilingualUnit {
    pub chapter_id: String,
    /// Zero-based Book IR block position, including headings and notes.
    pub block: usize,
    pub paragraph_id: String,
    pub source_revision: u64,
}

/// No rendering, file writes, language guessing, or updates to the memory.
/// Book metadata keeps its original language; v1 Book IR has no per-run language field.
pub fn project_reviewed_bilingual(
    book: &Book,
    memory: &TranslationMemory,
    selection: &BilingualSelection,
) -> Result<Book, TranslationError> {
    let invalid=TranslationError::Invalid;
    if selection.schema_version!=1 || !(1..=512).contains(&selection.units.len())
        || book.chapters.is_empty() || book.chapters.len()>4096
        || selection.source_language.len()>64 || selection.target_language.len()>64
    {
        return Err(invalid("invalid or excessive bilingual selection"));
    }
    let source=language(&selection.source_language)?;
    let target=language(&selection.target_language)?;
    let book_language=book.meta.language.as_deref().ok_or(invalid("book has no declared source language"))?;
    if book_language.len()>64 || language(book_language)?!=source || source==target {
        return Err(invalid("edition requires the exact declared source and a different target language"));
    }

    let mut chapters = BTreeMap::new();
    for (index, chapter) in book.chapters.iter().enumerate() {
        if chapter.id.trim().is_empty() || chapters.insert(chapter.id.as_str(), index).is_some() {
            return Err(invalid("invalid or ambiguous chapter ID"));
        }
        if chapter.blocks.iter().any(|block| block.translation.is_some()) {
            return Err(invalid("source already contains translations; use the untranslated Book IR"));
        }
    }
    let (mut positions, mut paragraphs)=(BTreeSet::new(),BTreeSet::new());
    let mut rows=Vec::with_capacity(selection.units.len());
    let mut translation_bytes=0usize;
    for unit in &selection.units {
        if unit.chapter_id.len()>256 || unit.paragraph_id.len()>128 || unit.source_revision==0 {
            return Err(invalid("invalid bilingual source anchor"));
        }
        let chapter=*chapters.get(unit.chapter_id.as_str()).ok_or(invalid("chapter ID not found"))?;
        if !positions.insert((chapter,unit.block)) || !paragraphs.insert(unit.paragraph_id.as_str()) {
            return Err(invalid("duplicate selected source block or memory paragraph"));
        }
        let block=book.chapters[chapter].blocks.get(unit.block).ok_or(invalid("block position not found"))?;
        if block.kind!=BlockKind::Paragraph || block.text.trim().is_empty() || block.text.len()>65536 || ["[^", "注：", "注:"].iter().any(|prefix| block.text.trim_start().starts_with(*prefix)) {
            return Err(invalid("selected block is not a bounded body paragraph"));
        }
        if memory.exact_source_matches(&unit.paragraph_id,&source,unit.source_revision,&content_fingerprint(block.text.as_bytes()))?!=Some(true) {
            return Err(invalid("source paragraph language, revision, or exact text does not match memory"));
        }
        let reviewed=memory.reviewed_for_export(&unit.paragraph_id,&target).ok_or(invalid("selected translation is not currently reviewed"))?;
        if reviewed.len()>65536 {
            return Err(invalid("reviewed translation exceeds paragraph limit"));
        }
        translation_bytes=translation_bytes.saturating_add(reviewed.len());
        if translation_bytes>4*1024*1024 {
            return Err(invalid("reviewed translations exceed edition limit"));
        }
        rows.push((chapter,unit.block,reviewed));
    }
    let mut derived=book.clone();
    for (chapter,block,text) in rows {
        derived.chapters[chapter].blocks[block].translation=Some(text.to_owned());
    }
    Ok(derived)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter, Span};

    #[test]
    fn exact_projection_keeps_source_and_refuses_stale_or_unreviewed() {
        let mut book=Book::new(BookMeta{title:"Local bilingual trial".into(),language:Some("en-GB".into()),..BookMeta::default()});
        let mut chapter=Chapter::new("chapter-a","Opening");
        chapter.push(Block::heading(1,"Opening"));
        chapter.push(Block::paragraph("First excerpt[^1].").with_span(Span::new(10,28)));
        chapter.push(Block::paragraph("Unselected source."));
        book.push(chapter);
        let orig=book.clone();
        let mut memory=TranslationMemory::default();
        memory.set_source("tm-1","en-GB",3,"First excerpt[^1].").unwrap();
        memory.set_draft("tm-1","fr-FR",3,"Premier & <texte>.").unwrap();
        let selection=BilingualSelection{schema_version:1,source_language:"en-GB".into(),target_language:"fr-FR".into(),units:vec![BilingualUnit{
            chapter_id:"chapter-a".into(),block:1,paragraph_id:"tm-1".into(),source_revision:3,
        }]};
        assert!(project_reviewed_bilingual(&book,&memory,&selection).is_err());
        memory.review("tm-1","fr-FR",3,"Premier & <texte>.").unwrap();
        let mut expected=book.clone();
        expected.chapters[0].blocks[1].translation=Some("Premier & <texte>.".into());
        assert_eq!(project_reviewed_bilingual(&book,&memory,&selection).unwrap(),expected);
        assert_eq!(book,orig);
        assert!(project_reviewed_bilingual(&expected,&memory,&selection).is_err());

        let mut stale=selection.clone();stale.units[0].source_revision=2;
        assert!(project_reviewed_bilingual(&book,&memory,&stale).is_err());
        let mut selected_heading=selection.clone();selected_heading.units[0].block=0;
        assert!(project_reviewed_bilingual(&book,&memory,&selected_heading).is_err());
        let mut duplicated=selection.clone();duplicated.units.push(selection.units[0].clone());
        assert!(project_reviewed_bilingual(&book,&memory,&duplicated).is_err());
        let mut changed=book.clone();changed.chapters[0].blocks[1].text.push('x');
        assert!(project_reviewed_bilingual(&changed,&memory,&selection).is_err());
    }
}

