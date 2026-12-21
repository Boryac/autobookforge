//! Create-only starters for the six PRD publishing categories.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::bookfile::DEFAULT_BOOKFILE;
use crate::{Bookfile, Category, ProjectError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarterCategory {
    Novel,
    Textbook,
    Academic,
    Children,
    Poetry,
    Script,
}

impl StarterCategory {
    pub const ALL: [Self; 6] = [
        Self::Novel,
        Self::Textbook,
        Self::Academic,
        Self::Children,
        Self::Poetry,
        Self::Script,
    ];

    pub fn template(self) -> &'static str {
        match self {
            Self::Novel => "penguin-minimal",
            Self::Textbook => "textbook-exercises",
            Self::Academic => "bilingual-academic",
            Self::Children => "children-picture",
            Self::Poetry => "poetry-special",
            Self::Script => "script-dialogue",
        }
    }

    pub fn layout_category(self) -> Category {
        match self {
            Self::Novel | Self::Script => Category::Novel,
            Self::Textbook => Category::Textbook,
            Self::Academic => Category::Academic,
            Self::Children => Category::Children,
            Self::Poetry => Category::Poetry,
        }
    }

    fn chapters(self) -> &'static [(&'static str, &'static str, &'static str)] {
        match self {
            Self::Novel => &[
                ("chapter-01.md", "第一章", "从一次变化或一个动作写起。"),
                ("chapter-02.md", "第二章", "让人物为上一章的选择承担后果。"),
            ],
            Self::Textbook => &[
                (
                    "lesson-01.md",
                    "第一课",
                    "## 学习目标\n\n列出本课的目标。\n\n## 示例\n\n写出一个示例。",
                ),
                ("exercises-01.md", "练习", "1. 写出一道与第一课相关的练习。"),
            ],
            Self::Academic => &[
                (
                    "introduction.md",
                    "导论",
                    "## 研究问题\n\n陈述研究问题与范围。",
                ),
                (
                    "method.md",
                    "方法",
                    "## 材料与方法\n\n记录材料来源与分析方法。",
                ),
            ],
            Self::Children => &[
                (
                    "spread-01.md",
                    "第一个跨页",
                    "写一段适合朗读的短句。\n\n## 插图记录\n\n描述画面，不要遗漏替代文本。",
                ),
                ("spread-02.md", "第二个跨页", "用一个可见的动作推进故事。"),
            ],
            Self::Poetry => &[
                ("poem-01.md", "第一首", "为第一首诗保留换行。"),
                ("poem-02.md", "第二首", "在此写第二首诗。"),
            ],
            Self::Script => &[
                ("cast.md", "人物表", "记录角色名称、关系和首次登场。"),
                (
                    "act-01.md",
                    "第一幕",
                    "## 第一场\n\n（舞台提示）\n\n角色：在此写台词。",
                ),
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct StarterRequest {
    pub title: String,
    pub author: Option<String>,
    pub language: Option<String>,
    pub category: StarterCategory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedProject {
    pub root: PathBuf,
    pub bookfile_path: PathBuf,
    pub chapter_paths: Vec<PathBuf>,
    /// Digests describe the bytes written by this call, not a later disk read.
    pub bookfile_blake3: String,
    pub chapter_blake3: Vec<String>,
}

#[derive(Debug, Error)]
pub enum StarterError {
    #[error("starter destination must be a new named directory with an existing parent")]
    InvalidDestination,
    #[error("cannot create project entry {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot encode starter Bookfile: {0}")]
    Export(#[from] toml::ser::Error),
    #[error("invalid starter Bookfile: {0}")]
    Bookfile(#[from] ProjectError),
}

/// Creates a project only if the destination does not already exist. No files
/// are overwritten. Bookfile is written last; if disk I/O fails after creation,
/// the error states the path and leaves the partial new directory for inspection.
pub fn create_starter(
    destination: &Path,
    request: &StarterRequest,
) -> Result<CreatedProject, StarterError> {
    if destination.file_name().is_none()
        || destination
            .components()
            .any(|part| part == Component::ParentDir)
    {
        return Err(StarterError::InvalidDestination);
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(StarterError::InvalidDestination);
    }

    // Serialize metadata rather than interpolating user text into TOML syntax.
    let mut metadata = toml::Table::new();
    metadata.insert("title".into(), request.title.trim().into());
    if let Some(author) = &request.author {
        metadata.insert("author".into(), author.trim().into());
    }
    if let Some(language) = &request.language {
        metadata.insert("language".into(), language.trim().into());
    }
    let mut style = toml::Table::new();
    style.insert(
        "category".into(),
        request.category.layout_category().id().into(),
    );
    style.insert("template".into(), request.category.template().into());
    let mut root = toml::Table::new();
    root.insert("book".into(), toml::Value::Table(metadata));
    root.insert("style".into(), toml::Value::Table(style));
    let chapters = request.category.chapters();
    let chapter_entries = chapters
        .iter()
        .map(|(path, title, _)| {
            let mut entry = toml::Table::new();
            entry.insert("source".into(), format!("manuscript/{path}").into());
            entry.insert("title".into(), (*title).into());
            toml::Value::Table(entry)
        })
        .collect::<Vec<_>>();
    root.insert("chapters".into(), toml::Value::Array(chapter_entries));
    let toml = toml::to_string_pretty(&root)?;
    Bookfile::parse_validated(&toml)?;

    mkdir(destination)?;
    let root = destination
        .canonicalize()
        .map_err(|source| StarterError::Io {
            path: destination.into(),
            source,
        })?;
    let manuscript = root.join("manuscript");
    mkdir(&manuscript)?;
    mkdir(&root.join("assets"))?;
    let mut chapter_paths = Vec::new();
    let mut chapter_blake3 = Vec::new();
    for (basename, title, guidance) in chapters {
        let chapter = manuscript.join(basename);
        let written = format!("# {title}\n\n{guidance}\n");
        write_new(&chapter, &written)?;
        chapter_blake3.push(blake3::hash(written.as_bytes()).to_hex().to_string());
        chapter_paths.push(chapter);
    }
    let bookfile_path = root.join(DEFAULT_BOOKFILE);
    write_new(&bookfile_path, &toml)?;
    Ok(CreatedProject {
        root,
        bookfile_path,
        chapter_paths,
        bookfile_blake3: blake3::hash(toml.as_bytes()).to_hex().to_string(),
        chapter_blake3,
    })
}

fn mkdir(path: &Path) -> Result<(), StarterError> {
    fs::create_dir(path).map_err(|source| StarterError::Io {
        path: path.into(),
        source,
    })
}

fn write_new(path: &Path, text: &str) -> Result<(), StarterError> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|source| StarterError::Io {
            path: path.into(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let parent =
            std::env::temp_dir().join(format!("abf-starter-{}-{time}", std::process::id()));
        mkdir(&parent).unwrap();
        parent
    }

    fn request(category: StarterCategory) -> StarterRequest {
        StarterRequest {
            title: "书名 \"甲\"".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            category,
        }
    }

    #[test]
    fn creates_all_six_valid_category_projects_with_distinct_templates() {
        let parent = test_root();
        for category in StarterCategory::ALL {
            let path = parent.join(category.template());
            let result = create_starter(&path, &request(category)).unwrap();
            let book = Bookfile::load_validated(&result.bookfile_path).unwrap();
            assert_eq!(book.book.title, "书名 \"甲\"");
            assert_eq!(book.style.category, category.layout_category());
            assert_eq!(book.style.template.as_deref(), Some(category.template()));
            assert!(result.root.join("assets").is_dir());
            assert_eq!(book.chapters.len(), 2);
            for (entry, chapter_path) in book.chapters.iter().zip(result.chapter_paths) {
                assert_eq!(
                    Bookfile::resolve_chapter_path(&result.root, entry),
                    chapter_path
                );
                assert!(fs::read_to_string(chapter_path).unwrap().starts_with("# "));
            }
        }
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn rejects_existing_or_invalid_destinations_without_writes() {
        let parent = test_root();
        let path = parent.join("existing");
        mkdir(&path).unwrap();
        let bookfile = path.join(DEFAULT_BOOKFILE);
        fs::write(&bookfile, "Existing contents").unwrap();
        let err = create_starter(&path, &request(StarterCategory::Script)).unwrap_err();
        assert!(
            matches!(err, StarterError::Io { source, .. } if source.kind() == io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_to_string(bookfile).unwrap(), "Existing contents");
        assert!(!path.join("assets").exists());

        let invalid = parent.join("invalid-title");
        let mut invalid_request = request(StarterCategory::Novel);
        invalid_request.title = "  ".into();
        assert!(matches!(
            create_starter(&invalid, &invalid_request),
            Err(StarterError::Bookfile(_))
        ));
        assert!(!invalid.exists());
        fs::remove_dir_all(parent).unwrap();
    }
}
