use std::{fs::File, path::Path};

use abf_ingest::epub::{normalize_epub_with_note_review_from_file, EpubDuplicateNoteReview};

use crate::{book_to_ast, BookAst};

#[derive(serde::Serialize)]
pub struct EpubNoteIntake {
    pub manuscript: BookAst,
    pub epub_note_review: EpubDuplicateNoteReview,
}

/// The caller provides the already opened, protected ordinary local handle.
pub fn inspect_open_epub_notes(file: File, display_name: &Path) -> Result<EpubNoteIntake, String> {
    let (book, epub_note_review) = normalize_epub_with_note_review_from_file(file, display_name)
        .map_err(|_| "Could not inspect duplicate EPUB note references in the selected file.".to_string())?;
    Ok(EpubNoteIntake { manuscript: book_to_ast(&book, "epub", None, None), epub_note_review })
}
