//! Local Workspace.toml catalogs and book-series defaults.
//!
//! Effective configuration: Workspace defaults < series defaults < Bookfile.
//! Tables merge recursively; explicitly specified scalars and arrays replace
//! inherited values, even when the new value is false or an empty array.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use toml::{Table, Value};

use crate::{Bookfile, ProjectError};

pub const DEFAULT_WORKSPACE: &str = "Workspace.toml";

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid workspace TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("invalid workspace: {0}")]
    Invalid(String),
    #[error("invalid book `{id}`: {source}")]
    Book {
        id: String,
        #[source]
        source: ProjectError,
    },
}

/// A member project. Bookfile paths are relative to Workspace.toml.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceBook {
    pub id: String,
    pub bookfile: PathBuf,
    pub series: Option<String>,
}

/// Common metadata and styling for a set of books.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub name: String,
    #[serde(default)]
    defaults: Table,
}

/// The effective configuration and origin of relative chapter or asset paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBook {
    pub bookfile_path: PathBuf,
    pub bookfile: Bookfile,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeOrigin {
    Builtin,
    Workspace,
    Series,
    Book,
}

/// For a named recipe field, the resolved typed value and its closest lower
/// contributor. Explicit equal values, false and empty arrays still override.
#[derive(Debug, Serialize)]
pub struct RecipeFieldOrigin {
    pub value: serde_json::Value,
    pub origin: RecipeOrigin,
    pub replaces: Option<RecipeOrigin>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    #[serde(default)]
    defaults: Table,
    #[serde(default)]
    series: BTreeMap<String, Series>,
    #[serde(default)]
    books: Vec<WorkspaceBook>,
}

/// Local catalog. Loading never opens member manuscripts or mutates files.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    catalog: Catalog,
}

impl Workspace {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let path = path.as_ref();
        let canonical = canonicalize(path)?;
        let root = canonical
            .parent()
            .ok_or_else(|| WorkspaceError::Invalid("workspace must be a file".into()))?
            .to_path_buf();
        let input = read(&canonical)?;
        Self::from_catalog_snapshot(root, &input)
    }

    /// Parse already selected catalog text without reopening the source.
    /// Callers using the filesystem resolver must supply the trusted canonical root.
    pub fn from_catalog_snapshot(root: PathBuf, input: &str) -> Result<Self, WorkspaceError> {
        let catalog: Catalog = toml::from_str(input)?;
        validate_defaults(&catalog.defaults, "defaults")?;
        for (id, series) in &catalog.series {
            if !valid_id(id) || series.name.trim().is_empty() {
                return Err(WorkspaceError::Invalid(format!("invalid series: {id}")));
            }
            validate_defaults(&series.defaults, &format!("series.{id}.defaults"))?;
        }
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for book in &catalog.books {
            if !valid_id(&book.id) || !ids.insert(book.id.as_str()) {
                return Err(WorkspaceError::Invalid(format!(
                    "invalid or duplicate book ID: {}",
                    book.id
                )));
            }
            let path = &book.bookfile;
            if path.as_os_str().is_empty()
                || !path
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
                || !paths.insert(path)
            {
                return Err(WorkspaceError::Invalid(format!(
                    "invalid or duplicate bookfile for `{}`: {}",
                    book.id,
                    path.display()
                )));
            }
            if let Some(series) = &book.series {
                if !catalog.series.contains_key(series) {
                    return Err(WorkspaceError::Invalid(format!(
                        "book `{}` refers to unknown series `{series}`",
                        book.id
                    )));
                }
            }
        }
        Ok(Self { root, catalog })
    }

    pub fn books(&self) -> &[WorkspaceBook] {
        &self.catalog.books
    }

    pub fn series(&self) -> &BTreeMap<String, Series> {
        &self.catalog.series
    }

    pub fn resolve_book(&self, id: &str) -> Result<ResolvedBook, WorkspaceError> {
        let book = self
            .catalog
            .books
            .iter()
            .find(|book| book.id == id)
            .ok_or_else(|| WorkspaceError::Invalid(format!("unknown book: {id}")))?;
        let path = canonicalize(&self.root.join(&book.bookfile))?;
        if !path.starts_with(&self.root) {
            return Err(WorkspaceError::Invalid(format!(
                "bookfile for `{id}` resolves outside the workspace"
            )));
        }
        let input = read(&path)?;
        let bookfile = self.resolve_member_snapshot(id, &input)?;
        Ok(ResolvedBook {
            bookfile_path: path,
            bookfile,
        })
    }

    /// Resolve inherited values against already selected member text. No paths
    /// are opened: the host is responsible for selecting the registered member.
    pub fn resolve_member_snapshot(
        &self,
        id: &str,
        input: &str,
    ) -> Result<Bookfile, WorkspaceError> {
        self.resolve_member_parts(id, input)
            .map(|(bookfile, _, _)| bookfile)
    }

    /// Explain only known inheritable recipe fields and title/series metadata
    /// from the already selected configuration. No referenced files are read.
    pub fn member_recipe_origins(
        &self,
        id: &str,
        input: &str,
    ) -> Result<BTreeMap<String, RecipeFieldOrigin>, WorkspaceError> {
        let (bookfile, explicit, member) = self.resolve_member_parts(id, input)?;
        let resolved = serde_json::to_value(bookfile)
            .map_err(|_| WorkspaceError::Invalid("cannot encode effective recipe".into()))?;
        let series = member
            .series
            .as_deref()
            .and_then(|id| self.catalog.series.get(id));
        let sections = ["book", "style", "layout", "visual", "proofread", "export"];
        let mut rows = BTreeMap::new();
        for section in sections {
            let extras: &[&str] = if section == "book" {
                &["title", "series_name", "series_index"]
            } else {
                &[]
            };
            for field in supported_defaults(section)
                .unwrap_or(&[])
                .iter()
                .chain(extras)
                .copied()
            {
                let has = |table: &Table| {
                    table
                        .get(section)
                        .and_then(Value::as_table)
                        .is_some_and(|values| values.contains_key(field))
                };
                let mut origin = RecipeOrigin::Builtin;
                let mut replaces = None;
                if has(&self.catalog.defaults) {
                    replaces = Some(origin);
                    origin = RecipeOrigin::Workspace;
                }
                if series.is_some_and(|series| {
                    has(&series.defaults) || (section == "book" && field == "series_name")
                }) {
                    replaces = Some(origin);
                    origin = RecipeOrigin::Series;
                }
                if has(&explicit) {
                    replaces = Some(origin);
                    origin = RecipeOrigin::Book;
                }
                rows.insert(
                    format!("{section}.{field}"),
                    RecipeFieldOrigin {
                        value: resolved[section][field].clone(),
                        origin,
                        replaces,
                    },
                );
            }
        }
        Ok(rows)
    }

    fn resolve_member_parts(
        &self,
        id: &str,
        input: &str,
    ) -> Result<(Bookfile, Table, &WorkspaceBook), WorkspaceError> {
        let book = self
            .catalog
            .books
            .iter()
            .find(|book| book.id == id)
            .ok_or_else(|| WorkspaceError::Invalid(format!("unknown book: {id}")))?;
        let book_error = |source| WorkspaceError::Book {
            id: id.to_string(),
            source,
        };
        let explicit = toml::from_str::<Table>(input).map_err(|err| book_error(err.into()))?;
        let mut effective = self.catalog.defaults.clone();
        if let Some(series_id) = &book.series {
            // Membership resolves to an existing series during catalog validation.
            let series = &self.catalog.series[series_id];
            merge(&mut effective, series.defaults.clone());
            let book = effective
                .entry("book")
                .or_insert_with(|| Value::Table(Table::new()));
            if let Some(book) = book.as_table_mut() {
                book.entry("series_name")
                    .or_insert_with(|| Value::String(series.name.clone()));
            }
        }
        merge(&mut effective, explicit.clone());
        let bookfile: Bookfile = Value::Table(effective)
            .try_into()
            .map_err(|err: toml::de::Error| book_error(err.into()))?;
        bookfile.validate().map_err(|errors| {
            book_error(ProjectError::Validation(
                errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; "),
            ))
        })?;
        Ok((bookfile, explicit, book))
    }
}

fn supported_defaults(section: &str) -> Option<&'static [&'static str]> {
    Some(match section {
        "book" => &["author", "language", "publisher", "rights", "subject"],
        "style" => &[
            "preset",
            "base_font_size",
            "category",
            "template",
            "title_page",
        ],
        "layout" => &["vertical", "enable_ruby", "enable_bilingual"],
        "visual" => &[
            "width",
            "height",
            "palette",
            "pattern",
            "art_direction",
            "cost_tier",
            "commercial",
            "allow_noncommercial",
            "emit_artwork",
        ],
        "proofread" => &["levels", "terms", "protect_regions", "l4"],
        "export" => &[
            "formats",
            "inject_typography",
            "colophon",
            "channel",
            "sample_chapters",
        ],
        _ => return None,
    })
}

fn validate_defaults(value: &Table, context: &str) -> Result<(), WorkspaceError> {
    for (section, fields) in value {
        let allowed = supported_defaults(section).ok_or_else(|| {
            WorkspaceError::Invalid(format!("unknown defaults section: {context}.{section}"))
        })?;
        let table = fields.as_table().ok_or_else(|| {
            WorkspaceError::Invalid(format!("expected table: {context}.{section}"))
        })?;
        for field in table.keys() {
            if !allowed.contains(&field.as_str()) {
                return Err(WorkspaceError::Invalid(format!(
                    "unsupported default: {context}.{section}.{field}"
                )));
            }
        }
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn canonicalize(path: &Path) -> Result<PathBuf, WorkspaceError> {
    fs::canonicalize(path).map_err(|source| WorkspaceError::Io {
        path: path.into(),
        source,
    })
}

fn read(path: &Path) -> Result<String, WorkspaceError> {
    fs::read_to_string(path).map_err(|source| WorkspaceError::Io {
        path: path.into(),
        source,
    })
}

fn merge(base: &mut Table, override_values: Table) {
    for (key, over) in override_values {
        match (base.get_mut(&key), over) {
            (Some(Value::Table(inner)), Value::Table(over)) => merge(inner, over),
            (_, over) => {
                base.insert(key, over);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let name = format!(
                "abf-workspace-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            );
            let root = std::env::temp_dir().join(name);
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_three_layers_without_overwriting_books() {
        let f = Fixture::new();
        let catalog = f.write(
            DEFAULT_WORKSPACE,
            r#"
[defaults.book]
publisher = "Press"
language = "zh-CN"
[defaults.style]
base_font_size = 19
[series.literature]
name = "Literature"
[series.literature.defaults.style]
template = "penguin-minimal"
[series.literature.defaults.visual]
palette = 2
[series.literature.defaults.proofread]
terms = ["common term"]
l4 = true

[[books]]
id = "one"
bookfile = "a/Bookfile.toml"
series = "literature"
[[books]]
id = "two"
bookfile = "b/Bookfile.toml"
series = "literature"
"#,
        );
        let local = r#"
[book]
title = "First book"
language = "en"
[style]
base_font_size = 14
[proofread]
terms = []
l4 = false
"#;
        let one_path = f.write("a/Bookfile.toml", local);
        f.write("b/Bookfile.toml", "[book]\ntitle = 'Second book'\n");
        let workspace = Workspace::load(catalog).unwrap();
        let one = workspace.resolve_book("one").unwrap();
        let two = workspace.resolve_book("two").unwrap();
        assert_eq!(workspace.series()["literature"].name, "Literature");
        assert_eq!(workspace.books().len(), 2);
        assert_eq!(one.bookfile_path, one_path.canonicalize().unwrap());
        assert_eq!(one.bookfile.book.publisher.as_deref(), Some("Press"));
        assert_eq!(one.bookfile.book.language.as_deref(), Some("en"));
        assert_eq!(one.bookfile.book.series_name.as_deref(), Some("Literature"));
        assert_eq!(
            one.bookfile.style.template.as_deref(),
            Some("penguin-minimal")
        );
        assert_eq!(one.bookfile.style.base_font_size, 14);
        assert_eq!(one.bookfile.visual.palette, 2);
        assert!(one.bookfile.proofread.terms.is_empty());
        assert!(!one.bookfile.proofread.l4);
        assert_eq!(two.bookfile.style.base_font_size, 19);
        assert_eq!(two.bookfile.proofread.terms, vec!["common term"]);
        assert!(two.bookfile.proofread.l4);
        assert_eq!(read(&one_path).unwrap(), local);
    }

    #[test]
    fn rejects_invalid_catalogs_before_opening_members() {
        for body in [
            "[defaults.book]\ntitle = 'not inherited'",
            "[[books]]\nid = 'a'\nbookfile = '../Bookfile.toml'",
            "[[books]]\nid = 'a'\nbookfile = 'Bookfile.toml'\nseries = 'unknown'",
            "[[books]]\nid = 'a'\nbookfile = 'a.toml'\n[[books]]\nid = 'a'\nbookfile = 'b.toml'",
        ] {
            assert!(
                matches!(
                    Workspace::from_catalog_snapshot(PathBuf::new(), body),
                    Err(WorkspaceError::Invalid(_))
                ),
                "{body}"
            );
        }
    }

    #[test]
    fn reports_invalid_effective_book_diagnostics_with_member_id() {
        let f = Fixture::new();
        let catalog = f.write(
            DEFAULT_WORKSPACE,
            r#"
[defaults.style]
base_font_size = 0
[[books]]
id = "loose"
bookfile = "Bookfile.toml"
"#,
        );
        f.write("Bookfile.toml", "[book]\ntitle = 'Invalid'\n");
        let w = Workspace::load(catalog).unwrap();
        let error = w.resolve_book("loose").unwrap_err();
        assert!(error.to_string().contains("loose"));
        assert!(error.to_string().contains("style.base_font_size"));
    }
}
