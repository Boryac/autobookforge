//! Explicit category-based starter for an existing local manuscript folder.
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use crate::bookfile::{
    BookSection, Bookfile, ChapterEntry, StylePreset, StyleSection, DEFAULT_BOOKFILE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterCategory {
    Novel,
    Reference,
    Classics,
}

impl std::str::FromStr for StarterCategory {
    type Err = StarterError;
    fn from_str(label: &str) -> Result<Self, Self::Err> {
        match label {
            "novel" => Ok(Self::Novel),
            "reference" => Ok(Self::Reference),
            "classics" => Ok(Self::Classics),
            _ => Err(StarterError::UnknownCategory),
        }
    }
}

impl StarterCategory {
    fn style(self) -> StylePreset {
        match self {
            Self::Novel => StylePreset::Literary,
            Self::Reference => StylePreset::Business,
            Self::Classics => StylePreset::Classic,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StarterError {
    #[error("category must be novel, reference, or classics")]
    UnknownCategory,
    #[error("a nonblank bounded single-line book title is required")]
    InvalidTitle,
    #[error("source must be a portable relative TXT or Markdown path within the project")]
    InvalidSource,
    #[error("select an absolute ordinary directory and an existing regular manuscript; links and reparse points are not accepted")]
    InvalidProject,
    #[error("Bookfile.toml already exists; it was not modified")]
    Occupied,
    #[error("could not create Bookfile.toml: {0}")]
    Create(io::Error),
    #[error(
        "writing the newly created Bookfile.toml failed; check that file before retrying: {0}"
    )]
    Write(io::Error),
    #[error("starter must round-trip through the native Bookfile schema")]
    Schema,
}

#[derive(Debug)]
pub struct StarterPlan {
    root: PathBuf,
    source: String,
    toml: String,
}

impl StarterPlan {
    /// Verify paths and serialize the exact plan, without creating anything.
    pub fn preview(
        root: &Path,
        source: &str,
        category: StarterCategory,
        title: &str,
    ) -> Result<Self, StarterError> {
        if title.trim().is_empty()
            || title.len() > 320
            || title
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}'))
        {
            return Err(StarterError::InvalidTitle);
        }
        validate_relative_source(source)?;
        verify_ordinary_project_file(root, source)?;
        let bookfile = Bookfile {
            book: BookSection {
                title: title.into(),
                author: None,
                language: None,
                description: None,
                subtitle: None,
                publisher: None,
                isbn: None,
                publish_date: None,
                rights: None,
                subject: None,
                series_name: None,
                series_index: None,
            },
            style: StyleSection {
                preset: category.style(),
                ..StyleSection::default()
            },
            assets: Default::default(),
            layout: Default::default(),
            visual: Default::default(),
            export: Default::default(),
            proofread: Default::default(),
            chapters: vec![ChapterEntry {
                source: source.into(),
                title: None,
            }],
        };
        let toml = toml::to_string_pretty(&bookfile).map_err(|_| StarterError::Schema)?;
        if Bookfile::parse_validated(&toml).map_err(|_| StarterError::Schema)? != bookfile {
            return Err(StarterError::Schema);
        }
        Ok(Self {
            root: root.into(),
            source: source.into(),
            toml,
        })
    }

    pub fn toml(&self) -> &str {
        &self.toml
    }

    /// Recheck the local input and create exactly one new file. Existing
    /// destination files/links are never overwritten. Make no source changes.
    pub fn write_new(&self) -> Result<PathBuf, StarterError> {
        verify_ordinary_project_file(&self.root, &self.source)?;
        let target = self.root.join(DEFAULT_BOOKFILE);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists
                    || fs::symlink_metadata(&target).is_ok()
                {
                    StarterError::Occupied
                } else {
                    StarterError::Create(error)
                }
            })?;
        file.write_all(self.toml.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(StarterError::Write)?;
        Ok(target)
    }
}

pub(crate) fn portable_segment(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !segment.is_empty()
        && segment.trim() == segment
        && !segment.ends_with('.')
        && !segment
            .chars()
            .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
        && !matches!(
            stem.trim_end(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|&prefix| {
            stem.trim_end().strip_prefix(prefix).is_some_and(|suffix| {
                suffix.chars().count() == 1 && "0123456789¹²³".contains(suffix)
            })
        })
}

fn is_text_source(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["txt", "text", "md", "markdown"]
                .iter()
                .any(|item| ext.eq_ignore_ascii_case(item))
        })
}

fn validate_relative_source(source: &str) -> Result<(), StarterError> {
    if source.len() > 1024 || !source.split('/').all(portable_segment) || !is_text_source(source) {
        return Err(StarterError::InvalidSource);
    }
    Ok(())
}

pub(crate) fn redirected(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

fn ordinary_root(root: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        matches!(root.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)))
    }
    #[cfg(not(windows))]
    {
        !root.as_os_str().to_string_lossy().starts_with("//")
    }
}

pub(crate) fn verify_ordinary_project_file(root: &Path, source: &str) -> Result<(), StarterError> {
    if !root.is_absolute()
        || !ordinary_root(root)
        || root.components().any(|component| match component {
            Component::ParentDir | Component::CurDir => true,
            Component::Normal(part) => part.to_str().is_none_or(|part| !portable_segment(part)),
            _ => false,
        })
    {
        return Err(StarterError::InvalidProject);
    }
    let target = root.join(source);
    // This refuses links observed in the existing path at check time. This
    // plain-files workflow is not a sandbox against concurrent directory swaps.
    for path in target.ancestors().take_while(|path| path.is_absolute()) {
        let metadata = fs::symlink_metadata(path).map_err(|_| StarterError::InvalidProject)?;
        if redirected(&metadata)
            || if path == target {
                !metadata.is_file()
            } else {
                !metadata.is_dir()
            }
        {
            return Err(StarterError::InvalidProject);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scratch(PathBuf);
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "abf_native_starter_{}_{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join(DEFAULT_BOOKFILE));
            let _ = fs::remove_file(self.0.join("原稿.md"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn real_preview_and_no_clobber_preserve_source_and_reopen_with_canonical_schema() {
        let root = Scratch::new();
        let original = b"# Author Heading\r\nActual author paragraph.";
        fs::write(root.0.join("原稿.md"), original).unwrap();
        let title = "作者的书 \"试读\"";
        for (category, preset) in [
            (StarterCategory::Novel, StylePreset::Literary),
            (StarterCategory::Reference, StylePreset::Business),
            (StarterCategory::Classics, StylePreset::Classic),
        ] {
            let plan = StarterPlan::preview(&root.0, "原稿.md", category, title).unwrap();
            let decoded = Bookfile::parse_validated(plan.toml()).unwrap();
            assert_eq!(decoded.book.title, title);
            assert_eq!(decoded.style.preset, preset);
            assert_eq!(decoded.book.author, None);
            assert_eq!(decoded.assets.cover, None);
            assert_eq!(decoded.chapters[0].title, None);
            assert!(!root.0.join(DEFAULT_BOOKFILE).exists());
        }
        let plan = StarterPlan::preview(&root.0, "原稿.md", StarterCategory::Novel, title).unwrap();
        let output = plan.write_new().unwrap();
        let saved = fs::read(&output).unwrap();
        assert_eq!(saved, plan.toml().as_bytes());
        let loaded = Bookfile::load_validated(&output).unwrap();
        assert_eq!(
            Bookfile::resolve_chapter_path(&root.0, &loaded.chapters[0]),
            root.0.join("原稿.md")
        );
        assert!(matches!(plan.write_new(), Err(StarterError::Occupied)));
        assert_eq!(fs::read(output).unwrap(), saved);
        assert_eq!(fs::read(root.0.join("原稿.md")).unwrap(), original);
    }

    #[test]
    fn reject_escaping_and_reserved_inputs_and_recheck_before_write() {
        let root = Scratch::new();
        for source in [
            "../foo.md",
            "/foo.md",
            "C:/a.md",
            "sub//p.md",
            "NUL.txt",
            "com¹.md",
            "bad .md:bin.txt",
            "something.epub",
        ] {
            assert!(matches!(
                StarterPlan::preview(&root.0, source, StarterCategory::Novel, "标题"),
                Err(StarterError::InvalidSource)
            ));
        }
        let file = root.0.join("原稿.md");
        fs::write(&file, b"x").unwrap();
        assert!(matches!(
            StarterPlan::preview(&root.0, "原稿.md", StarterCategory::Novel, "a\nb"),
            Err(StarterError::InvalidTitle)
        ));
        let prepared =
            StarterPlan::preview(&root.0, "原稿.md", StarterCategory::Novel, "标题").unwrap();
        fs::remove_file(file).unwrap();
        assert!(matches!(
            prepared.write_new(),
            Err(StarterError::InvalidProject)
        ));
        assert!(!root.0.join(DEFAULT_BOOKFILE).exists());
    }

    #[cfg(unix)]
    #[test]
    fn reject_destination_symlink_without_following_its_target() {
        let root = Scratch::new();
        let file = root.0.join("原稿.md");
        fs::write(&file, b"untouched").unwrap();
        let plan =
            StarterPlan::preview(&root.0, "原稿.md", StarterCategory::Novel, "标题").unwrap();
        std::os::unix::fs::symlink(&file, root.0.join(DEFAULT_BOOKFILE)).unwrap();
        assert!(matches!(plan.write_new(), Err(StarterError::Occupied)));
        assert_eq!(fs::read(file).unwrap(), b"untouched");
    }
}
