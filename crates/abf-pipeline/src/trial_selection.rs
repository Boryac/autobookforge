use abf_ir::{Book, BookMeta};
use std::fmt;

const MAX_TRIAL_CHAPTERS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialSelectionError {
    ZeroCount,
    CountAboveLimit,
    CountCoversMaster,
    BlankTitle,
}

impl fmt::Display for TrialSelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCount => f.write_str("trial selection count must be at least 1"),
            Self::CountAboveLimit => {
                write!(f, "trial selection count must be at most {MAX_TRIAL_CHAPTERS}")
            }
            Self::CountCoversMaster => {
                f.write_str("trial selection must leave at least one master chapter out")
            }
            Self::BlankTitle => f.write_str("trial selection requires a non-blank public title"),
        }
    }
}

impl std::error::Error for TrialSelectionError {}

pub fn select_trial_prefix(
    master: &Book,
    count: usize,
    public_meta: BookMeta,
) -> Result<Book, TrialSelectionError> {
    if count == 0 {
        return Err(TrialSelectionError::ZeroCount);
    }
    if count > MAX_TRIAL_CHAPTERS {
        return Err(TrialSelectionError::CountAboveLimit);
    }
    if count >= master.chapters.len() {
        return Err(TrialSelectionError::CountCoversMaster);
    }
    if public_meta.title.trim().is_empty() {
        return Err(TrialSelectionError::BlankTitle);
    }

    Ok(Book {
        meta: public_meta,
        chapters: master.chapters[..count].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, Chapter};

    fn chapter(id: &str, title: &str) -> Chapter {
        let mut chapter = Chapter::new(id, title);
        chapter.blocks.push(Block::paragraph("fixture body"));
        chapter
    }

    fn master() -> Book {
        Book {
            meta: BookMeta {
                title: "Master".into(),
                author: Some("Author".into()),
                language: Some("en".into()),
                ..BookMeta::default()
            },
            chapters: vec![
                chapter("ch-1", "One"),
                chapter("ch-2", "Two"),
                chapter("ch-3", "Three"),
            ],
        }
    }

    fn public_meta() -> BookMeta {
        BookMeta {
            title: "Trial".into(),
            author: None,
            language: Some("zh".into()),
            ..BookMeta::default()
        }
    }

    #[test]
    fn selects_prefix_with_exact_public_meta_and_leaves_master_untouched() {
        let source = master();
        let snapshot = source.clone();

        let trial = select_trial_prefix(&source, 2, public_meta()).unwrap();

        assert_eq!(trial.meta.title, "Trial");
        assert_eq!(trial.meta.author, None);
        assert_eq!(trial.meta.language.as_deref(), Some("zh"));
        assert!(trial.chapters == source.chapters[..2].to_vec());
        assert!(source == snapshot);
    }

    #[test]
    fn rejects_invalid_counts_and_blank_title() {
        let source = master();

        assert_eq!(
            select_trial_prefix(&source, 0, public_meta()).err(),
            Some(TrialSelectionError::ZeroCount)
        );
        assert_eq!(
            select_trial_prefix(&source, 17, public_meta()).err(),
            Some(TrialSelectionError::CountAboveLimit)
        );
        assert_eq!(
            select_trial_prefix(&source, 3, public_meta()).err(),
            Some(TrialSelectionError::CountCoversMaster)
        );
        let blank = BookMeta {
            title: "   ".into(),
            author: None,
            language: None,
            ..BookMeta::default()
        };
        assert_eq!(
            select_trial_prefix(&source, 1, blank).err(),
            Some(TrialSelectionError::BlankTitle)
        );
    }
}
