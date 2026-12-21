//! Explicit offline Studio preview of one selected chapter, not audio synthesis.
use abf_ir::{Book, BookMeta, Chapter};
use serde::Serialize;

use super::{block_from_dto, ChapterDto};

const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
const MAX_BLOCKS: usize = 2_000;

#[derive(Debug, Serialize)]
pub struct ChapterSsmlPreview {
    pub chapter_id: String,
    pub document: String,
}

pub fn preview(chapter: ChapterDto, language: Option<String>) -> Result<ChapterSsmlPreview, String> {
    if chapter.id.trim().is_empty()
        || chapter.id.len() > 256
        || chapter.id.chars().any(char::is_control)
        || chapter.blocks.len() > MAX_BLOCKS
        || language.as_ref().is_some_and(|tag| tag.len() > 96)
    {
        return Err("a bounded selected chapter and language are required".into());
    }
    let mut bytes = chapter.title.len();
    for block in &chapter.blocks {
        if block.translation.is_some() || !matches!(block.kind.as_str(),
            "heading" | "paragraph" | "quote" | "separator" | "verse" | "dialogue"
            | "stage_direction" | "exercise" | "knowledge" | "sidebar")
        {
            return Err("chapter narration accepts only the original supported text blocks".into());
        }
        bytes = bytes.checked_add(block.text.len()).ok_or("chapter narration is too large")?;
        if bytes > MAX_INPUT_BYTES {
            return Err("chapter narration exceeds its input limit".into());
        }
    }
    if bytes > MAX_INPUT_BYTES {
        return Err("chapter narration exceeds its input limit".into());
    }
    if !chapter.blocks.iter().any(|block| block.kind != "separator" && !block.text.trim().is_empty()) {
        return Err("no speakable text in this chapter".into());
    }
    let mut book = Book::new(BookMeta { language, ..Default::default() });
    let mut selected = Chapter::new(chapter.id, chapter.title);
    for block in &chapter.blocks {
        selected.push(block_from_dto(block));
    }
    book.push(selected);
    let rendered = abf_export::render_ssml_chapters(&book, None).pop().ok_or("chapter narration is not available")?;
    if rendered.document.len() > MAX_OUTPUT_BYTES {
        return Err("chapter narration exceeds its preview limit".into());
    }
    Ok(ChapterSsmlPreview { chapter_id: rendered.chapter_id, document: rendered.document })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BlockDto;

    fn chapter() -> ChapterDto {
        let block = |kind: &str, text: &str| BlockDto {
            kind: kind.into(), level: None, text: text.into(), translation: None,
        };
        ChapterDto {
            id: "exact-ch-2".into(), title: "雨 & 风".into(), word_count: 0,
            blocks: vec![
                block("verse", "停一下\n下一行"),
                block("separator", "***"),
                block("paragraph", "<audio src='literal'/> & text"),
            ],
        }
    }

    #[test]
    fn studio_chapter_uses_exact_offline_ssml_and_guards_scope() {
        let result = preview(chapter(), Some("zh-Hant-TW".into())).unwrap();
        assert_eq!(result.chapter_id, "exact-ch-2");
        assert!(result.document.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(result.document.contains("xml:lang=\"zh-Hant-TW\""));
        assert!(result.document.contains("<p>雨 &amp; 风</p>"));
        assert!(result.document.contains("停一下<break strength=\"medium\"/>下一行"));
        assert!(result.document.contains("<break strength=\"strong\"/>"));
        assert!(result.document.contains("&lt;audio src=&apos;literal&apos;/&gt; &amp; text"));
        assert!(!result.document.contains("<audio"));
        let mut invalid = chapter();
        invalid.blocks[0].translation = Some("not authorized".into());
        assert!(preview(invalid, None).is_err());
        let mut too_large = chapter();
        too_large.blocks[0].text = "雨".repeat(MAX_INPUT_BYTES);
        assert!(preview(too_large, None).is_err());
        let mut blank = chapter();
        blank.blocks.clear();
        assert!(preview(blank, None).is_err());
        assert!(preview(chapter(), Some("x".repeat(97))).is_err());
    }
}
