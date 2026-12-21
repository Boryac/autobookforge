//! Conditional Book IR generation for textbook builds (PRD #03).
//!
//! Existing ingest retains 【答案】 in an Exercise block, and imported EPUB text
//! may retain it in a plain paragraph. 【教师】 and 【教师用】 mark teacher notes.
//! Private markers must start their own nonempty blocks. Unmarked text is public;
//! this pass does not infer whether a paragraph contains answers.

use abf_ir::{Block, BlockKind, Book, Chapter, Span};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextbookEdition {
    Student,
    Teacher,
    AnswerBooklet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Audience {
    Public,
    Teacher,
    Answer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextbookBuild {
    pub book: Book,
    pub omitted_chapters: usize,
    pub omitted_blocks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid textbook section in chapter {chapter_id}, block {block_index}: {reason}")]
pub struct TextbookError {
    pub chapter_id: String,
    /// Zero-based Book IR block index.
    pub block_index: usize,
    pub span: Option<Span>,
    pub reason: &'static str,
}

fn marker(line: &str) -> Option<(Audience, &str)> {
    let line = line.trim_start();
    [
        ("【答案】", Audience::Answer),
        ("【教师用】", Audience::Teacher),
        ("【教师】", Audience::Teacher),
    ]
    .into_iter()
    .find_map(|(tag, audience)| line.strip_prefix(tag).map(|body| (audience, body)))
}

fn classify_text(text: &str) -> Result<Audience, &'static str> {
    let mut lines = text.trim_start().lines();
    let first = lines.next().unwrap_or_default();
    let head = marker(first);
    if lines.any(|line| marker(line).is_some()) {
        return Err("a private marker must start its own separate block");
    }
    if let Some((audience, first_payload)) = head {
        if first_payload.trim().is_empty()
            && text
                .trim_start()
                .lines()
                .skip(1)
                .all(|line| line.trim().is_empty())
        {
            return Err("an answer or teacher note must contain text");
        }
        Ok(audience)
    } else {
        Ok(Audience::Public)
    }
}

fn classify_audience(block: &Block) -> Result<Audience, &'static str> {
    let source = classify_text(&block.text)?;
    if let Some(translation) = block.translation.as_deref() {
        let translated = classify_text(translation)?;
        if translated != Audience::Public && translated != source {
            return Err("translation private marker does not match the source block");
        }
    }
    if source != Audience::Public
        && !matches!(
            block.kind,
            BlockKind::Exercise
                | BlockKind::Paragraph
                | BlockKind::Sidebar
                | BlockKind::KnowledgeBox
        )
    {
        return Err("answers and teacher notes must be independent prose blocks");
    }
    Ok(source)
}

/// Create a new Book IR without modifying any source text or source anchors.
/// Call after applying editorial overlays and before preflight/render/cache-key
/// generation. Do not reuse a teacher/answer export cache for a student build.
///
/// Editions preserve chapter order, ids, block kinds, text, translations and source spans.
/// Alternate teacher/answer editions are intentionally left without an ISBN:
/// publishers must assign edition identifiers before distribution.
pub fn compile_textbook_edition(
    manuscript: &Book,
    edition: TextbookEdition,
) -> Result<TextbookBuild, TextbookError> {
    let mut meta = manuscript.meta.clone();
    match edition {
        TextbookEdition::Student => {}
        TextbookEdition::Teacher | TextbookEdition::AnswerBooklet => {
            let suffix = if edition == TextbookEdition::Teacher {
                "（教师版）"
            } else {
                "（答案分册）"
            };
            meta.title.push_str(suffix);
            meta.isbn = None;
        }
    }
    let mut book = Book::new(meta);
    let mut omitted_blocks = 0;
    let mut omitted_chapters = 0;
    for chapter in &manuscript.chapters {
        let mut selected = Chapter::new(&chapter.id, &chapter.title);
        selected.span = chapter.span;
        for (block_index, block) in chapter.blocks.iter().enumerate() {
            let audience = classify_audience(block).map_err(|reason| TextbookError {
                chapter_id: chapter.id.clone(),
                block_index,
                span: block.span,
                reason,
            })?;
            let keep = match edition {
                TextbookEdition::Student => audience == Audience::Public,
                TextbookEdition::Teacher => true,
                TextbookEdition::AnswerBooklet => audience == Audience::Answer,
            };
            if keep {
                selected.blocks.push(block.clone());
            } else {
                omitted_blocks += 1;
            }
        }
        if selected.blocks.is_empty() {
            omitted_chapters += 1;
        } else {
            book.push(selected);
        }
    }
    Ok(TextbookBuild {
        book,
        omitted_chapters,
        omitted_blocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    fn sample() -> Book {
        let mut book = Book::new(BookMeta {
            title: "代数".into(),
            isbn: Some("9780306406157".into()),
            ..Default::default()
        });
        let mut body = Chapter::new("algebra", "方程").with_span(Span::new(0, 104));
        body.push(Block::paragraph("方法"));
        body.push(Block::exercise("【习题】求 x"));
        body.push(
            Block::exercise("【答案】x = 3")
                .with_span(Span::new(31, 55))
                .with_translation("x = 3"),
        );
        body.push(Block::paragraph("【教师用】讨论等式两侧"));
        book.push(body);
        let mut extra = Chapter::new("notes", "教学手记");
        extra.push(Block::paragraph("【教师】先复习"));
        book.push(extra);
        book
    }

    #[test]
    fn produces_distinct_teacher_student_and_answer_outputs_with_source_anchors() {
        let src = sample();
        let original = src.clone();
        let student = compile_textbook_edition(&src, TextbookEdition::Student).unwrap();
        let teacher = compile_textbook_edition(&src, TextbookEdition::Teacher).unwrap();
        let answers = compile_textbook_edition(&src, TextbookEdition::AnswerBooklet).unwrap();
        assert_eq!(student.book.chapters[0].blocks, src.chapters[0].blocks[..2]);
        assert_eq!((student.omitted_blocks, student.omitted_chapters), (3, 1));
        assert_eq!(teacher.book.chapters, src.chapters);
        assert_eq!(teacher.book.meta.title, "代数（教师版）");
        assert_eq!(teacher.book.meta.isbn, None);
        assert_eq!(answers.book.meta.title, "代数（答案分册）");
        assert_eq!(
            answers.book.chapters[0].blocks,
            src.chapters[0].blocks[2..3]
        );
        assert_eq!(answers.book.chapters[0].span, src.chapters[0].span);
        assert_eq!((answers.omitted_blocks, answers.omitted_chapters), (4, 1));
        assert_eq!(src, original);
    }

    #[test]
    fn catches_answer_marker_embedded_in_mixed_multiline_block() {
        let mut src = sample();
        src.chapters[0].blocks[0] =
            Block::paragraph("题目\n 【答案】3").with_span(Span::new(0, 12));
        let err = compile_textbook_edition(&src, TextbookEdition::Student).unwrap_err();
        assert_eq!(
            (err.chapter_id.as_str(), err.block_index, err.span),
            ("algebra", 0, Some(Span::new(0, 12)))
        );
    }

    #[test]
    fn rejects_private_translation_of_public_block() {
        let mut src = sample();
        src.chapters[0].blocks[0] = Block::paragraph("正文").with_translation("【答案】solution");
        assert!(compile_textbook_edition(&src, TextbookEdition::Student).is_err());
    }

    #[test]
    fn exact_paragraph_start_is_required_and_empty_marker_is_rejected() {
        let mut src = sample();
        src.chapters[0].blocks[0] = Block::paragraph("正文中引用「【答案】」");
        let student = compile_textbook_edition(&src, TextbookEdition::Student).unwrap();
        assert_eq!(
            student.book.chapters[0].blocks[0].text,
            "正文中引用「【答案】」"
        );
        src.chapters[0].blocks[0] = Block::exercise("【答案】 ");
        assert!(compile_textbook_edition(&src, TextbookEdition::Student).is_err());
    }
}
