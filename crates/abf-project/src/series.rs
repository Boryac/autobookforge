//! Deterministic local series defaults for one explicitly selected, pinned Bookfile.
use std::{
    collections::HashSet,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use abf_ir::content_fingerprint;
use serde::Deserialize;

use crate::{
    bookfile::{Bookfile, DEFAULT_BOOKFILE},
    starter::{portable_segment, redirected, verify_ordinary_project_file},
    StylePreset,
};

pub const SERIES_FILENAME: &str = "Series.toml";
pub const SERIES_SCHEMA: &str = "autobookforge.series.v1";
const MAX_SERIES_BYTES: usize = 64 * 1024;
const MAX_BOOKFILE_BYTES: usize = 512 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SeriesError {
    #[error("series ID, selected book ID, series schema or raw digest is invalid")]
    InvalidIdentity,
    #[error("series manifest is not valid UTF-8 TOML or has unknown fields")]
    InvalidManifest,
    #[error("series must provide bounded distinct book IDs and Bookfile.toml paths")]
    InvalidMembers,
    #[error("series style or terminology defaults are invalid")]
    InvalidDefaults,
    #[error("the requested book is not a member of the pinned series")]
    UnknownMember,
    #[error("series or Bookfile is not an ordinary bounded local file")]
    InvalidFile,
    #[error("series bytes do not match the independently supplied BLAKE3")]
    StaleSeries,
    #[error("selected Bookfile bytes do not match the BLAKE3 in the series")]
    StaleBookfile,
    #[error("Bookfile does not validate before or after applying series defaults")]
    InvalidBookfile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    series_id: String,
    style: Option<SeriesStyle>,
    proofread: Option<SeriesProofread>,
    books: Vec<Member>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SeriesStyle {
    preset: Option<StylePreset>,
    base_font_size: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SeriesProofread {
    terms: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    id: String,
    bookfile: String,
    bookfile_blake3: String,
}

#[derive(Debug)]
pub struct ResolvedBook {
    pub manifest_blake3: String,
    pub original_bookfile_blake3: String,
    pub series_id: String,
    pub book_id: String,
    pub child_directory: PathBuf,
    pub inherited_fields: Vec<&'static str>,
    pub effective_bookfile: Bookfile,
    pub effective_toml: String,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b,b'a'..=b'f'|b'0'..=b'9'))
}

fn read_snapshot(root: &Path, relative: &str, limit: usize) -> Result<Vec<u8>, SeriesError> {
    verify_ordinary_project_file(root, relative).map_err(|_| SeriesError::InvalidFile)?;
    let file = File::open(root.join(relative)).map_err(|_| SeriesError::InvalidFile)?;
    let meta = file.metadata().map_err(|_| SeriesError::InvalidFile)?;
    if !meta.is_file() || redirected(&meta) || meta.len() == 0 || meta.len() > limit as u64 {
        return Err(SeriesError::InvalidFile);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| SeriesError::InvalidFile)?;
    if bytes.len() != meta.len() as usize {
        return Err(SeriesError::InvalidFile);
    }
    Ok(bytes)
}

fn members_ok(manifest: &Manifest) -> bool {
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    (1..=32).contains(&manifest.books.len())
        && manifest.books.iter().all(|book| {
            valid_id(&book.id) && ids.insert(&book.id) && valid_digest(&book.bookfile_blake3)
            && book.bookfile.len()<=1024 && book.bookfile.split('/').all(portable_segment)
            && book.bookfile.rsplit('/').next()==Some(DEFAULT_BOOKFILE)
            // Avoid the same child path differing only in case across platforms.
            && paths.insert(book.bookfile.to_lowercase())
        })
}

fn defaults_ok(manifest: &Manifest) -> bool {
    if manifest
        .style
        .as_ref()
        .is_some_and(|style| style.base_font_size == Some(0))
    {
        return false;
    }
    let Some(proofread) = &manifest.proofread else {
        return true;
    };
    let mut terms = HashSet::new();
    proofread.terms.len() <= 64
        && proofread.terms.iter().all(|term| {
            !term.is_empty()
                && term.len() <= 80
                && term.trim() == term
                && !term
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{FEFF}'))
                && terms.insert(term)
        })
}

fn inherit(
    table: &mut toml::Table,
    section: &str,
    key: &str,
    value: toml::Value,
) -> Result<bool, SeriesError> {
    let section = table
        .entry(section.to_owned())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let section = section.as_table_mut().ok_or(SeriesError::InvalidBookfile)?;
    if section.contains_key(key) {
        return Ok(false);
    }
    section.insert(key.into(), value);
    Ok(true)
}

/// Resolve one chosen child entirely in memory. Relative manuscript/asset
/// paths retain their original Bookfile directory meaning, not the series root.
/// No project files are written. Output TOML is reserialized (not a comment-
/// preserving rewrite) and validated with the canonical native Bookfile schema.
pub fn resolve_book(
    root: &Path,
    manifest_blake3: &str,
    book_id: &str,
) -> Result<ResolvedBook, SeriesError> {
    if !valid_digest(manifest_blake3) || !valid_id(book_id) {
        return Err(SeriesError::InvalidIdentity);
    }
    let series_bytes = read_snapshot(root, SERIES_FILENAME, MAX_SERIES_BYTES)?;
    if content_fingerprint(&series_bytes) != manifest_blake3 {
        return Err(SeriesError::StaleSeries);
    }
    let input = std::str::from_utf8(&series_bytes).map_err(|_| SeriesError::InvalidManifest)?;
    let manifest: Manifest = toml::from_str(input).map_err(|_| SeriesError::InvalidManifest)?;
    if manifest.schema != SERIES_SCHEMA || !valid_id(&manifest.series_id) {
        return Err(SeriesError::InvalidIdentity);
    }
    if !members_ok(&manifest) {
        return Err(SeriesError::InvalidMembers);
    }
    if !defaults_ok(&manifest) {
        return Err(SeriesError::InvalidDefaults);
    }
    let member = manifest
        .books
        .iter()
        .find(|member| member.id == book_id)
        .ok_or(SeriesError::UnknownMember)?;
    let child_bytes = read_snapshot(root, &member.bookfile, MAX_BOOKFILE_BYTES)?;
    if content_fingerprint(&child_bytes) != member.bookfile_blake3 {
        return Err(SeriesError::StaleBookfile);
    }
    let input = std::str::from_utf8(&child_bytes).map_err(|_| SeriesError::InvalidBookfile)?;
    Bookfile::parse_validated(input).map_err(|_| SeriesError::InvalidBookfile)?;
    let mut table: toml::Table = toml::from_str(input).map_err(|_| SeriesError::InvalidBookfile)?;
    let mut fields = Vec::new();
    if let Some(style) = manifest.style {
        if let Some(preset) = style.preset {
            let value = toml::Value::try_from(preset).map_err(|_| SeriesError::InvalidDefaults)?;
            if inherit(&mut table, "style", "preset", value)? {
                fields.push("style.preset");
            }
        }
        if let Some(size) = style.base_font_size {
            if inherit(
                &mut table,
                "style",
                "base_font_size",
                toml::Value::Integer(size.into()),
            )? {
                fields.push("style.base_font_size");
            }
        }
    }
    if let Some(proofread) = manifest.proofread {
        let value = toml::Value::Array(
            proofread
                .terms
                .into_iter()
                .map(toml::Value::String)
                .collect(),
        );
        if inherit(&mut table, "proofread", "terms", value)? {
            fields.push("proofread.terms");
        }
    }
    let effective_toml =
        toml::to_string_pretty(&table).map_err(|_| SeriesError::InvalidBookfile)?;
    let effective_bookfile =
        Bookfile::parse_validated(&effective_toml).map_err(|_| SeriesError::InvalidBookfile)?;
    let path = root.join(&member.bookfile);
    Ok(ResolvedBook {
        manifest_blake3: manifest_blake3.into(),
        original_bookfile_blake3: member.bookfile_blake3.clone(),
        series_id: manifest.series_id,
        book_id: member.id.clone(),
        child_directory: path.parent().ok_or(SeriesError::InvalidFile)?.into(),
        inherited_fields: fields,
        effective_bookfile,
        effective_toml,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FIRST: &str = concat!(
        "[book]\ntitle='First author title'\nauthor='First author'\n",
        "[style]\npreset='simple'\n[proofread]\nterms=[]\n",
        "[[chapters]]\nsource='first.md'\n[future]\nextra='keep this too'\n"
    );
    const SECOND: &str = concat!(
        "[book]\ntitle='Second author title'\n[style]\nbase_font_size=22\n",
        "[[chapters]]\nsource='second.md'\n"
    );

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(tag: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("abf_series_{}_{}", std::process::id(), tag));
            fs::create_dir(&path).unwrap();
            for (name, body) in [("First", FIRST), ("Second", SECOND)] {
                fs::create_dir(path.join(name)).unwrap();
                fs::write(path.join(name).join(DEFAULT_BOOKFILE), body).unwrap();
            }
            Self(path)
        }
        fn manifest(&self, second: &str) -> String {
            format!(concat!(
                "schema='{schema}'\nseries_id='dispatch'\n",
                "[style]\npreset='classic'\nbase_font_size=18\n[proofread]\nterms=['辑佚','天工']\n",
                "[[books]]\nid='one'\nbookfile='First/Bookfile.toml'\nbookfile_blake3='{one}'\n",
                "[[books]]\nid='two'\nbookfile='{second}'\nbookfile_blake3='{two}'\n"
            ),schema=SERIES_SCHEMA,one=content_fingerprint(FIRST.as_bytes()),two=content_fingerprint(SECOND.as_bytes()),second=second)
        }
        fn write_manifest(&self, body: &str) -> String {
            fs::write(self.0.join(SERIES_FILENAME), body).unwrap();
            content_fingerprint(body.as_bytes())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join(SERIES_FILENAME));
            for name in ["First", "Second"] {
                let _ = fs::remove_file(self.0.join(name).join(DEFAULT_BOOKFILE));
                let _ = fs::remove_dir(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn exact_children_inherit_only_omitted_keys_and_keep_child_relative_semantics() {
        let root = Fixture::new("good");
        let manifest = root.manifest("Second/Bookfile.toml");
        let pin = root.write_manifest(&manifest);
        let first = resolve_book(&root.0, &pin, "one").unwrap();
        let second = resolve_book(&root.0, &pin, "two").unwrap();
        assert_eq!(first.inherited_fields, ["style.base_font_size"]);
        assert_eq!(first.effective_bookfile.style.preset, StylePreset::Simple);
        assert_eq!(first.effective_bookfile.style.base_font_size, 18);
        assert!(first.effective_bookfile.proofread.terms.is_empty());
        assert!(first.effective_toml.contains("keep this too"));
        assert_eq!(
            first.effective_bookfile.book.author.as_deref(),
            Some("First author")
        );
        assert_eq!(second.inherited_fields, ["style.preset", "proofread.terms"]);
        assert_eq!(second.effective_bookfile.style.preset, StylePreset::Classic);
        assert_eq!(second.effective_bookfile.style.base_font_size, 22);
        assert_eq!(second.effective_bookfile.proofread.terms, ["辑佚", "天工"]);
        assert_eq!(second.effective_bookfile.book.author, None);
        assert_eq!(
            Bookfile::resolve_chapter_path(
                &second.child_directory,
                &second.effective_bookfile.chapters[0]
            ),
            root.0.join("Second").join("second.md")
        );
        assert_eq!(
            first.effective_toml,
            resolve_book(&root.0, &pin, "one").unwrap().effective_toml
        );
        assert_eq!(
            fs::read_to_string(root.0.join(SERIES_FILENAME)).unwrap(),
            manifest
        );
        assert_eq!(
            fs::read_to_string(root.0.join("First/Bookfile.toml")).unwrap(),
            FIRST
        );
        assert_eq!(
            fs::read_to_string(root.0.join("Second/Bookfile.toml")).unwrap(),
            SECOND
        );
    }

    #[test]
    fn reject_conflicts_escaping_schema_and_each_independent_stale_snapshot() {
        let root = Fixture::new("invalid");
        let valid = root.manifest("Second/Bookfile.toml");
        let pin = root.write_manifest(&valid);
        assert!(matches!(
            resolve_book(&root.0, &"0".repeat(64), "one"),
            Err(SeriesError::StaleSeries)
        ));
        assert!(matches!(
            resolve_book(&root.0, &pin, "unknown"),
            Err(SeriesError::UnknownMember)
        ));
        fs::write(
            root.0.join("Second/Bookfile.toml"),
            SECOND.to_owned() + "\n# edited\n",
        )
        .unwrap();
        assert!(matches!(
            resolve_book(&root.0, &pin, "two"),
            Err(SeriesError::StaleBookfile)
        ));
        assert!(resolve_book(&root.0, &pin, "one").is_ok());
        for unsafe_path in [
            "../Bookfile.toml",
            "first/Bookfile.toml",
            "Second/Other.toml",
            "D:/new/Bookfile.toml",
        ] {
            let invalid = root.write_manifest(&root.manifest(unsafe_path));
            assert!(matches!(
                resolve_book(&root.0, &invalid, "one"),
                Err(SeriesError::InvalidMembers)
            ));
        }
        let unknown = root.write_manifest(&format!("publisher='invented'\n{valid}"));
        assert!(matches!(
            resolve_book(&root.0, &unknown, "one"),
            Err(SeriesError::InvalidManifest)
        ));
        let bad = root.write_manifest(&valid.replace("base_font_size=18", "base_font_size=0"));
        assert!(matches!(
            resolve_book(&root.0, &bad, "one"),
            Err(SeriesError::InvalidDefaults)
        ));
    }
}
