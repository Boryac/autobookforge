//! Local read-only series catalog and single-member draft preparation.
use std::{fs, path::{Component, Path, PathBuf}};
use serde::Serialize;
use abf_project::{ResolvedBook, Workspace};
pub use abf_pipeline::batch_release::WorkspaceSavedBookCheck;
use super::{BookAst, book_to_ast, Book, BookMeta};

#[derive(Debug, Serialize)]
pub struct ShelfMember { pub id: String, pub bookfile: String, pub series: Option<String> }
#[derive(Debug, Serialize)]
pub struct ShelfSeries { pub id: String, pub name: String }
#[derive(Debug, Serialize)]
pub struct ShelfCatalog { pub books: Vec<ShelfMember>, pub series: Vec<ShelfSeries> }
#[derive(Debug, Serialize)]
pub struct ShelfDetails {
    pub title: String, pub author: Option<String>, pub language: Option<String>,
    pub publisher: Option<String>, pub rights: Option<String>, pub series_name: Option<String>,
    pub template: Option<String>, pub base_font_size: u16, pub vertical: bool,
    pub chapter_files: usize,
}

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

fn catalog(path: &str) -> Result<(PathBuf, Workspace), String> {
    let p = Path::new(path);
    if !p.is_absolute() || p.file_name().and_then(|s| s.to_str()).is_none_or(|s| !s.eq_ignore_ascii_case("Workspace.toml")) {
        return Err("Choose an absolute path to a local Workspace.toml.".into());
    }
    #[cfg(windows)]
    if !matches!(p.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))) {
        return Err("Choose a local drive path to Workspace.toml.".into());
    }
    // Reject traversal-capable links along the chosen absolute path. In particular,
    // do not canonicalize a local-looking link that redirects to a network share.
    for ancestor in p.ancestors().filter(|p| p.has_root()) { reject_link(ancestor)?; }
    let p = fs::canonicalize(p).map_err(err)?;
    let metadata = fs::metadata(&p).map_err(err)?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err("Workspace.toml must be a regular file no larger than 1 MiB.".into());
    }
    let root = p.parent().ok_or("Catalog needs a parent folder.")?.to_path_buf();
    Ok((root, Workspace::load(&p).map_err(err)?))
}

fn reject_link(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(err)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Workspace paths cannot contain reparse points.".into());
        }
    }
    if metadata.file_type().is_symlink() { return Err("Workspace paths cannot contain symlinks.".into()); }
    Ok(())
}

fn checked_input(root: &Path, base: &Path, relative: &Path, cap: u64) -> Result<PathBuf, String> {
    let mut path = base.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(value) if !value.to_string_lossy().contains(':') => path.push(value),
            Component::CurDir => continue,
            Component::ParentDir if path != root => { path.pop(); continue; }
            _ => return Err("Workspace input must remain inside the workspace.".into()),
        }
        reject_link(&path)?;
    }
    let actual = fs::canonicalize(&path).map_err(err)?;
    let metadata = fs::metadata(&actual).map_err(err)?;
    if !actual.starts_with(root) || !metadata.is_file() || metadata.len() > cap {
        return Err("Workspace input must be a bounded regular file inside the workspace.".into());
    }
    Ok(actual)
}

fn selected(path: &str, id: &str) -> Result<(PathBuf, ResolvedBook), String> {
    let (root, ws) = catalog(path)?;
    let entry = ws.books().iter().find(|e| e.id == id).ok_or("Unknown workspace book.")?;
    checked_input(&root, &root, &entry.bookfile, 1024 * 1024)?;
    let book = ws.resolve_book(id).map_err(err)?;
    Ok((root, book))
}

pub fn workspace_shelf(path: &str) -> Result<ShelfCatalog, String> {
    let (_, ws) = catalog(path)?;
    Ok(ShelfCatalog {
        books: ws.books().iter().map(|m| ShelfMember { id: m.id.clone(), bookfile: m.bookfile.to_string_lossy().into_owned(), series: m.series.clone() }).collect(),
        series: ws.series().iter().map(|(id, series)| ShelfSeries { id: id.clone(), name: series.name.clone() }).collect(),
    })
}

fn details(member: &ResolvedBook) -> ShelfDetails {
    let bf = &member.bookfile;
    let book = &bf.book;
    ShelfDetails {
        title: book.title.clone(), author: book.author.clone(), language: book.language.clone(),
        publisher: book.publisher.clone(), rights: book.rights.clone(), series_name: book.series_name.clone(),
        template: bf.style.template.clone(), base_font_size: bf.style.base_font_size, vertical: bf.layout.vertical,
        chapter_files: bf.chapters.len(),
    }
}

pub fn workspace_shelf_details(path: &str, id: &str) -> Result<ShelfDetails, String> {
    let (_, member) = selected(path, id)?;
    Ok(details(&member))
}

pub fn workspace_shelf_preflight(
    path: &str, id: &str,
) -> Result<WorkspaceSavedBookCheck, String> {
    let path = Path::new(path);
    if !path.is_absolute() || path.file_name().and_then(|name| name.to_str())
        .is_none_or(|name| !name.eq_ignore_ascii_case("Workspace.toml")) {
        return Err("Choose an absolute path to a local Workspace.toml.".into());
    }
    abf_pipeline::batch_release::preflight_workspace_saved_book(path, id).map_err(err)
}

pub fn workspace_shelf_open(path: &str, id: &str) -> Result<BookAst, String> {
    let (root, member) = selected(path, id)?;
    let bf = member.bookfile;
    let base = member.bookfile_path.parent().ok_or("Bookfile needs a parent folder.")?;
    let b = bf.book;
    let mut book = Book::new(BookMeta {
        title: b.title, author: b.author, language: b.language, description: b.description, subtitle: b.subtitle,
        publisher: b.publisher, isbn: b.isbn, publish_date: b.publish_date, rights: b.rights, subject: b.subject,
        series_name: b.series_name, series_index: b.series_index,
    });
    if bf.chapters.len() > 500 { return Err("Studio shelf drafts support at most 500 chapter files.".into()); }
    // Validate every source before opening any of them, with an aggregate size cap.
    let mut paths = Vec::new();
    let mut total = 0u64;
    for entry in &bf.chapters {
        let p = checked_input(&root, base, Path::new(entry.source.trim()), 8 * 1024 * 1024)?;
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        if !matches!(ext.as_str(), "txt" | "md" | "markdown") {
            return Err("Shelf draft viewing accepts local TXT and Markdown chapters only.".into());
        }
        total = total.saturating_add(fs::metadata(&p).map_err(err)?.len());
        if total > 32 * 1024 * 1024 { return Err("Shelf draft chapter sources exceed 32 MiB.".into()); }
        paths.push(p);
    }
    for (source_index, (entry, p)) in bf.chapters.iter().zip(paths).enumerate() {
        for (chapter_index, mut chapter) in abf_ingest::ingest(p).map_err(err)?.book.chapters.into_iter().enumerate() {
            chapter.id = format!("workspace-{}-{}", source_index + 1, chapter_index + 1);
            if let Some(title) = &entry.title {
                if chapter.title.is_empty() || chapter.title == "\u{6b63}\u{6587}" { chapter.title = title.clone(); }
            }
            book.push(chapter);
        }
    }
    if book.chapters.is_empty() { return Err("No chapters found in this workspace draft.".into()); }
    if bf.layout.enable_bilingual { abf_ingest::pair_bilingual(&mut book); }
    Ok(book_to_ast(&book, "workspace", None, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn saved_preflight_reads_only_selected_book_and_explains_effective_template() {
        let root = std::env::temp_dir().join(format!(
            "abf-shelf-preflight-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(root.join("one")).unwrap();
        fs::create_dir_all(root.join("two")).unwrap();
        let catalog = root.join("Workspace.toml");
        let workspace = r#"
[series.paper]
name='Paper Series'
[series.paper.defaults.style]
template='penguin-minimal'
[[books]]
id='one'
bookfile='one/Bookfile.toml'
series='paper'
[[books]]
id='two'
bookfile='two/Bookfile.toml'
series='paper'
[[books]]
id='unselected'
bookfile='never-read/Bookfile.toml'
"#;
        let inherit = "[book]\ntitle='Book One'\n[[chapters]]\nsource='chapter.md'\n";
        let override_book = "[book]\ntitle='Book Two'\n[style]\ntemplate='modern-essay'\n[[chapters]]\nsource='chapter.md'\n";
        let (good, bad) = ("# Chapter\n\nA registered paragraph.\n", "# Chapter\n\nInternal synthetic text: \u{fffd}.\n");
        fs::write(&catalog, workspace).unwrap();
        fs::write(root.join("one/Bookfile.toml"), inherit).unwrap();
        fs::write(root.join("one/chapter.md"), good).unwrap();
        fs::write(root.join("two/Bookfile.toml"), override_book).unwrap();
        fs::write(root.join("two/chapter.md"), bad).unwrap();
        let check = |id| serde_json::to_value(workspace_shelf_preflight(catalog.to_str().unwrap(), id).unwrap()).unwrap();
        let first = check("one");
        assert_eq!(first["member_id"], "one");
        assert_eq!(first["template"], "penguin-minimal");
        assert_eq!(first["template_origin"], "series");
        assert_eq!(first["ready_for_export_review"], true);
        assert_eq!(first["renderers_run"], false);
        let second = check("two");
        assert_eq!(second["template"], "modern-essay");
        assert_eq!(second["template_origin"], "book");
        assert_eq!(second["ready_for_export_review"], false);
        let action = second["actions"]["items"].as_array().unwrap().iter()
            .find(|item| item["code"] == "EncodingReplacement").unwrap();
        assert_eq!(action["location"]["chapter_ordinal"], 1);
        assert!(!second.to_string().contains("Internal synthetic text"));
        assert!(workspace_shelf_preflight(catalog.to_str().unwrap(), "missing").is_err());
        assert!(!root.join("one/output").exists());
        assert!(!root.join("two/output").exists());
        assert!(!root.join("never-read").exists());
        for (path, equal) in [
            ("Workspace.toml", workspace), ("one/Bookfile.toml", inherit), ("two/Bookfile.toml", override_book),
            ("one/chapter.md", good), ("two/chapter.md", bad),
        ] {
            let file = root.join(path);
            assert_eq!(fs::read_to_string(&file).unwrap(), equal);
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(root.join("one")).unwrap();
        fs::remove_dir(root.join("two")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn catalog_reads_only_selected_member_and_opens_inherited_read_only_draft() {
        let root = std::env::temp_dir().join(format!("abf-shelf-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(root.join("a")).unwrap();
        let catalog = root.join("Workspace.toml");
        let w = "[defaults.book]\npublisher='Workspace Press'\nlanguage='en'\n[series.paper]\nname='Paper Series'\n[series.paper.defaults.style]\nbase_font_size=19\n[[books]]\nid='a'\nbookfile='a/Bookfile.toml'\nseries='paper'\n[[books]]\nid='b'\nbookfile='missing/Bookfile.toml'\n";
        let bf = "[book]\ntitle='Selected draft'\nlanguage='zh'\n[[chapters]]\nsource='chapter.md'\n";
        fs::write(&catalog, w).unwrap();
        fs::write(root.join("a/Bookfile.toml"), bf).unwrap();
        fs::write(root.join("a/chapter.md"), "# First\n\nA registered chapter.").unwrap();
        let p = catalog.to_str().unwrap();
        let result = workspace_shelf(p).unwrap();
        assert_eq!(result.books.len(), 2);
        let detail = workspace_shelf_details(p, "a").unwrap();
        assert_eq!(detail.publisher.as_deref(), Some("Workspace Press"));
        assert_eq!(detail.language.as_deref(), Some("zh"));
        assert_eq!(detail.series_name.as_deref(), Some("Paper Series"));
        assert_eq!(detail.base_font_size, 19);
        assert!(workspace_shelf_details(p, "b").is_err());
        let ast = workspace_shelf_open(p, "a").unwrap();
        assert_eq!(ast.title, "Selected draft");
        assert_eq!(ast.chapters[0].blocks.last().unwrap().text, "A registered chapter.");
        assert_eq!(fs::read_to_string(&catalog).unwrap(), w);
        assert_eq!(fs::read_to_string(root.join("a/Bookfile.toml")).unwrap(), bf);
        assert!(checked_input(&root, &root, Path::new("../outside.txt"), 100).is_err());
        fs::remove_file(root.join("a/chapter.md")).unwrap();
        fs::remove_file(root.join("a/Bookfile.toml")).unwrap();
        fs::remove_file(catalog).unwrap();
        fs::remove_dir(root.join("a")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}

