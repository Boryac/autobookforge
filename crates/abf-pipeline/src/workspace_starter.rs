//! Create-only six-category starter under a checked, already selected workspace.
use abf_project::scaffold::{CreatedProject, StarterCategory, StarterRequest};
use std::path::{Path, PathBuf};

pub struct WorkspaceStarterPlan {
    root: PathBuf,
    catalog_digest: String,
    destination_slug: String,
    starter: StarterRequest,
}

impl WorkspaceStarterPlan {
    pub fn slug(&self) -> &str {
        &self.destination_slug
    }
    pub fn title(&self) -> &str {
        &self.starter.title
    }
    pub fn category(&self) -> StarterCategory {
        self.starter.category
    }
    pub fn template(&self) -> &'static str {
        self.starter.category.template()
    }

    /// Commit only under the exact reviewed workspace. The catalog and old
    /// files are never written; an I/O failure may leave an incomplete new folder.
    pub fn create(self, catalog: &Path) -> Result<CreatedProject, String> {
        let current =
            prepare_workspace_starter(catalog, &self.destination_slug, self.starter.clone())?;
        if current.root != self.root || current.catalog_digest != self.catalog_digest {
            return Err("the selected workspace changed; review the new project again".into());
        }
        #[cfg(windows)]
        let _pins = super::receipt::recovery_windows::pin_dirs(&self.root)
            .map_err(|_| "the local workspace parent could not be protected".to_owned())?;
        // Recheck under the held parent before opening the create-only recipe.
        let (root, _, bytes) = super::workspace_series::capture_workspace_catalog(catalog)
            .map_err(|_| "the reviewed workspace could not be validated".to_owned())?;
        if root != self.root || abf_ir::content_fingerprint(&bytes) != self.catalog_digest {
            return Err("the selected workspace changed; review the new project again".into());
        }
        let destination = self.root.join(&self.destination_slug);
        ensure_fresh(&destination)?;
        abf_project::scaffold::create_starter(&destination, &self.starter).map_err(|error| {
            match &error {
                abf_project::scaffold::StarterError::Io { path, source } if path == &destination && source.kind() == std::io::ErrorKind::AlreadyExists =>
                    "the requested project folder already exists; nothing was overwritten".into(),
                abf_project::scaffold::StarterError::Io { .. } =>
                    format!("starter creation did not finish; the new folder may be incomplete. Nothing was registered. {error}"),
                _ => error.to_string(),
            }
        })
    }
}

fn ensure_fresh(destination: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(destination) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("the requested project folder already exists or is unavailable; nothing will be overwritten".into()),
    }
}

fn clean(value: &str, maximum: usize) -> bool {
    !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
}

pub fn prepare_workspace_starter(
    catalog: &Path,
    slug: &str,
    mut starter: StarterRequest,
) -> Result<WorkspaceStarterPlan, String> {
    if !catalog.is_absolute()
        || catalog
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|leaf| !leaf.eq_ignore_ascii_case("Workspace.toml"))
    {
        return Err("choose a loaded local Workspace.toml before creating a project".into());
    }
    if !(1..=48).contains(&slug.len())
        || !slug
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !slug
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !super::ordinary_name(std::ffi::OsStr::new(slug))
    {
        return Err("folder must be 1–48 lowercase letters, digits or interior hyphens, and not a reserved name".into());
    }
    starter.title = starter.title.trim().to_owned();
    if !clean(&starter.title, 256) {
        return Err("give the new project a nonempty title (at most 256 UTF-8 bytes)".into());
    }
    if let Some(author) = &mut starter.author {
        *author = author.trim().to_owned();
        if !clean(author, 128) {
            return Err("author contains invalid or excessive text".into());
        }
    }
    if let Some(language) = &mut starter.language {
        *language = language.trim().to_owned();
        let mut parts = language.split('-');
        if language.len() > 35
            || parts.next().is_none_or(|head| {
                !(2..=8).contains(&head.len()) || !head.bytes().all(|b| b.is_ascii_alphabetic())
            })
            || parts.any(|part| {
                !(1..=8).contains(&part.len()) || !part.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            return Err("language must be a short language tag such as zh-CN or en".into());
        }
    }
    let (root, _, bytes) = super::workspace_series::capture_workspace_catalog(catalog)
        .map_err(|_| "could not validate the selected fixed local workspace".to_owned())?;
    #[cfg(windows)]
    let _pins = super::receipt::recovery_windows::pin_dirs(&root)
        .map_err(|_| "the local workspace parent could not be protected".to_owned())?;
    ensure_fresh(&root.join(slug))?;
    Ok(WorkspaceStarterPlan {
        root,
        catalog_digest: abf_ir::content_fingerprint(&bytes),
        destination_slug: slug.into(),
        starter,
    })
}

/// Open only the exact three files emitted by our own native starter creation.
/// No other manifest source, workspace entry, asset or outbound path is read.
pub fn open_exact_workspace_starter(project: &CreatedProject) -> Result<abf_ir::Book, String> {
    #[cfg(not(windows))]
    {
        let _ = project;
        Err("opening an exact created starter requires a fixed local Windows workspace".into())
    }
    #[cfg(windows)]
    {
        use abf_ingest::structure::{reconstruct_with_heading_policy, HeadingPolicy};
        use abf_ir::{Book, BookMeta};
        let invalid =
            "the created starter changed or is unavailable; open edited Markdown separately";
        let root = super::check_local_selection(&project.root).map_err(|_| invalid)?;
        let manuscript = root.join("manuscript");
        let _pins = super::receipt::recovery_windows::pin_dirs(&manuscript).map_err(|_| invalid)?;
        let manifest = root.join("Bookfile.toml");
        if project.bookfile_path != manifest
            || project.chapter_paths.len() != 2
            || project.chapter_blake3.len() != 2
        {
            return Err(invalid.into());
        }
        let capture = |path: &Path, expected: &str| -> Result<String, String> {
            let bytes = super::bounded_read(path, 64 * 1024).map_err(|_| invalid)?;
            if abf_ir::content_fingerprint(&bytes) != expected {
                return Err(invalid.into());
            }
            String::from_utf8(bytes).map_err(|_| invalid.to_owned())
        };
        let metadata = capture(&manifest, &project.bookfile_blake3)?;
        let config = abf_project::Bookfile::parse_validated(&metadata).map_err(|_| invalid)?;
        if config.chapters.len() != 2 {
            return Err(invalid.into());
        }
        let mut chapters = Vec::with_capacity(2);
        let mut seen = std::collections::BTreeSet::new();
        for ((expected, file), entry) in project
            .chapter_blake3
            .iter()
            .zip(&project.chapter_paths)
            .zip(&config.chapters)
        {
            let name = file
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(invalid)?;
            if file.parent() != Some(manuscript.as_path())
                || !super::ordinary_name(std::ffi::OsStr::new(name))
                || !name.ends_with(".md")
                || !seen.insert(name)
                || entry.source != format!("manuscript/{name}")
            {
                return Err(invalid.into());
            }
            chapters.push(capture(file, expected)?);
        }
        let attributes = config.book;
        let mut book = Book::new(BookMeta {
            title: attributes.title,
            author: attributes.author,
            language: attributes.language,
            description: attributes.description,
            subtitle: attributes.subtitle,
            publisher: attributes.publisher,
            isbn: attributes.isbn,
            publish_date: attributes.publish_date,
            rights: attributes.rights,
            subject: attributes.subject,
            series_name: attributes.series_name,
            series_index: attributes.series_index,
        });
        for (index, text) in chapters.into_iter().enumerate() {
            let (parsed, _) = reconstruct_with_heading_policy(
                &text,
                BookMeta::default(),
                HeadingPolicy::MarkdownAtxHierarchy,
            )
            .map_err(|_| invalid)?;
            let [mut chapter] = <[_; 1]>::try_from(parsed.chapters).map_err(|_| invalid)?;
            chapter.id = format!("starter-{}", index + 1);
            book.push(chapter);
        }
        Ok(book)
    }
}
