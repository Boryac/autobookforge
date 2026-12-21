//! Offline, read-only import of explicitly selected extracted package folders.
//!
//! No downloads, account actions, file copying, or template/skill execution.
//! This checks the manifest and resolves paths; it is not a sandbox for later
//! rendering CSS/SVG or running templates/skills. Credit fields are untrusted
//! text and must be escaped by the receiving publication renderer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::AssetKind;

pub const PACKAGE_MANIFEST: &str = "abf-package.json";
const MAX_MANIFEST: usize = 1024 * 1024;
const MAX_NOTICE: usize = 64 * 1024;
const MAX_FILES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    Asset,
    Template,
    Skill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageFileKind {
    Font,
    Style,
    Vector,
    Image,
    Template,
    Skill,
}

impl PackageFileKind {
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Font => AssetKind::Font.allowed_extensions(),
            Self::Style => AssetKind::Style.allowed_extensions(),
            Self::Vector => AssetKind::Vector.allowed_extensions(),
            Self::Image => AssetKind::Image.allowed_extensions(),
            Self::Template => &["toml", "typ", "css"],
            Self::Skill => &["json", "toml", "md"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageLicense {
    #[serde(rename = "CC0-1.0")]
    Cc0,
    #[serde(rename = "CC-BY-4.0")]
    CcBy,
    #[serde(rename = "CC-BY-NC-4.0")]
    CcByNc,
    #[serde(rename = "OFL-1.1")]
    Ofl,
    #[serde(rename = "MIT")]
    Mit,
    #[serde(rename = "Apache-2.0")]
    Apache,
    Proprietary,
}

impl PackageLicense {
    pub fn identifier(self) -> &'static str {
        match self {
            Self::Cc0 => "CC0-1.0",
            Self::CcBy => "CC-BY-4.0",
            Self::CcByNc => "CC-BY-NC-4.0",
            Self::Ofl => "OFL-1.1",
            Self::Mit => "MIT",
            Self::Apache => "Apache-2.0",
            Self::Proprietary => "Proprietary",
        }
    }

    pub fn reference_url(self) -> Option<&'static str> {
        match self {
            Self::Cc0 => Some("https://creativecommons.org/publicdomain/zero/1.0/"),
            Self::CcBy => Some("https://creativecommons.org/licenses/by/4.0/"),
            Self::CcByNc => Some("https://creativecommons.org/licenses/by-nc/4.0/"),
            Self::Ofl => Some("https://openfontlicense.org/open-font-license-official-text/"),
            Self::Mit => Some("https://opensource.org/license/mit"),
            Self::Apache => Some("https://www.apache.org/licenses/LICENSE-2.0"),
            Self::Proprietary => None,
        }
    }

    fn needs_notice(self) -> bool {
        matches!(self, Self::Ofl | Self::Mit | Self::Apache)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageFile {
    pub id: String,
    pub path: String,
    pub kind: PackageFileKind,
    pub title: String,
    pub creator: String,
    pub source: String,
    pub license: PackageLicense,
    pub notice: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageManifest {
    pub schema_version: u32,
    pub id: String,
    /// The supported initial profile is major.minor.patch (no aliases).
    pub version: String,
    pub kind: PackageKind,
    pub files: Vec<PackageFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackageKey {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackageFileKey {
    pub package: PackageKey,
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightsContext {
    Commercial,
    NonCommercial,
}

/// Transfer object for a source list or copyright page. Only request credits
/// for assets actually included, preserving the license and supplied notices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageCredit {
    pub key: PackageFileKey,
    pub title: String,
    pub creator: String,
    pub source: String,
    pub license: PackageLicense,
    pub notice_text: Option<String>,
}

#[derive(Debug, Error)]
pub enum PackageError {
    #[error("cannot read package path {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid package JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid package: {0}")]
    Invalid(String),
    #[error("package identity/version already registered: {0}@{1}")]
    Duplicate(String, String),
    #[error("unknown package file: {0:?}")]
    Unknown(PackageFileKey),
    #[error("rights review required before use: {0:?}")]
    Rights(PackageFileKey),
}

#[derive(Debug)]
struct ImportedPackage {
    root: PathBuf,
    manifest: PackageManifest,
    notices: BTreeMap<String, String>,
}

/// Shared, in-memory view of imported local package folders, reusable across
/// project contexts by exact package ID, version, and file ID.
#[derive(Debug, Default)]
pub struct LocalPackageLibrary {
    packages: BTreeMap<PackageKey, ImportedPackage>,
}

impl LocalPackageLibrary {
    pub fn import_folder(&mut self, folder: impl AsRef<Path>) -> Result<PackageKey, PackageError> {
        let root = resolve(folder.as_ref())?;
        if !root.is_dir() {
            return Err(invalid("the import path must be a folder"));
        }
        let manifest_path = check_file(&root, PACKAGE_MANIFEST)?;
        let manifest: PackageManifest =
            serde_json::from_slice(&read_bounded(&manifest_path, MAX_MANIFEST)?)?;
        let key = PackageKey {
            id: manifest.id.clone(),
            version: manifest.version.clone(),
        };
        if manifest.schema_version != 1
            || !token(&key.id)
            || !version(&key.version)
            || manifest.files.is_empty()
            || manifest.files.len() > MAX_FILES
        {
            return Err(invalid(
                "unsupported manifest schema, ID, version, or entry count",
            ));
        }
        if self.packages.contains_key(&key) {
            return Err(PackageError::Duplicate(key.id, key.version));
        }

        let mut files = BTreeSet::new();
        let mut declared_paths = BTreeSet::new();
        let mut canonical_paths = BTreeSet::new();
        let mut notices = BTreeMap::new();
        let mut package_payload = false;
        for file in &manifest.files {
            if !token(&file.id)
                || !files.insert(file.id.as_str())
                || !declared_paths.insert(file.path.to_lowercase())
            {
                return Err(invalid(format!(
                    "duplicate or invalid file ID/path: {}",
                    file.id
                )));
            }
            if [
                file.title.as_str(),
                file.creator.as_str(),
                file.source.as_str(),
            ]
            .iter()
            .any(|v| v.trim().is_empty())
                || file.tags.iter().any(|tag| tag.trim().is_empty())
            {
                return Err(invalid(format!("missing credit or empty tag: {}", file.id)));
            }
            let compatible = match file.kind {
                PackageFileKind::Template => manifest.kind == PackageKind::Template,
                PackageFileKind::Skill => manifest.kind == PackageKind::Skill,
                _ => true,
            };
            if !compatible {
                return Err(invalid(format!(
                    "file does not match package kind: {}",
                    file.id
                )));
            }
            package_payload |= matches!(
                (manifest.kind, file.kind),
                (PackageKind::Template, PackageFileKind::Template)
                    | (PackageKind::Skill, PackageFileKind::Skill)
            ) || manifest.kind == PackageKind::Asset;
            let path = check_file(&root, &file.path)?;
            let ext = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !file.kind.extensions().contains(&ext.as_str()) || !canonical_paths.insert(path) {
                return Err(invalid(format!(
                    "bad extension or duplicate physical path: {}",
                    file.id
                )));
            }
            if file.license.needs_notice() && file.notice.is_none() {
                return Err(invalid(format!("license notice required: {}", file.id)));
            }
            if let Some(notice) = &file.notice {
                let path = check_file(&root, notice)?;
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !["txt", "md"].contains(&ext.as_str()) {
                    return Err(invalid(format!(
                        "notice must be a .txt or .md file: {}",
                        file.id
                    )));
                }
                let notice = String::from_utf8(read_bounded(&path, MAX_NOTICE)?)
                    .map_err(|_| invalid(format!("notice is not UTF-8: {}", file.id)))?;
                if notice.trim().is_empty() {
                    return Err(invalid(format!("empty license notice: {}", file.id)));
                }
                notices.insert(file.id.clone(), notice);
            }
        }
        if !package_payload {
            return Err(invalid(
                "package does not contain any file of its declared kind",
            ));
        }
        self.packages.insert(
            key.clone(),
            ImportedPackage {
                root,
                manifest,
                notices,
            },
        );
        Ok(key)
    }

    pub fn manifest(&self, key: &PackageKey) -> Option<&PackageManifest> {
        self.packages.get(key).map(|package| &package.manifest)
    }

    pub fn find_tag(&self, tag: &str) -> Vec<PackageFileKey> {
        let tag = tag.trim().to_lowercase();
        self.packages
            .iter()
            .flat_map(|(key, package)| {
                package.manifest.files.iter().filter_map(|file| {
                    file.tags
                        .iter()
                        .any(|value| value.trim().to_lowercase() == tag)
                        .then(|| PackageFileKey {
                            package: key.clone(),
                            file: file.id.clone(),
                        })
                })
            })
            .collect()
    }

    /// Resolve a file without escape/reparse traversal. Use only a trusted
    /// package folder that cannot be changed concurrently by an adversary.
    pub fn resolve_file(&self, key: &PackageFileKey) -> Result<PathBuf, PackageError> {
        let (package, file) = self.lookup(key)?;
        check_file(&package.root, &file.path)
    }

    /// Policy check and exact rights/notice records for assets selected by a
    /// project, in deterministic key order. Proprietary assets need separate
    /// rights handling; import alone never authorizes their use.
    pub fn credits(
        &self,
        selected: impl IntoIterator<Item = PackageFileKey>,
        context: RightsContext,
    ) -> Result<Vec<PackageCredit>, PackageError> {
        selected
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|key| {
                let (package, file) = self.lookup(&key)?;
                if file.license == PackageLicense::Proprietary
                    || (context == RightsContext::Commercial
                        && file.license == PackageLicense::CcByNc)
                {
                    return Err(PackageError::Rights(key));
                }
                check_file(&package.root, &file.path)?;
                Ok(PackageCredit {
                    key,
                    title: file.title.clone(),
                    creator: file.creator.clone(),
                    source: file.source.clone(),
                    license: file.license,
                    notice_text: package.notices.get(&file.id).cloned(),
                })
            })
            .collect()
    }

    fn lookup(
        &self,
        key: &PackageFileKey,
    ) -> Result<(&ImportedPackage, &PackageFile), PackageError> {
        let package = self
            .packages
            .get(&key.package)
            .ok_or_else(|| PackageError::Unknown(key.clone()))?;
        let file = package
            .manifest
            .files
            .iter()
            .find(|file| file.id == key.file)
            .ok_or_else(|| PackageError::Unknown(key.clone()))?;
        Ok((package, file))
    }
}

fn invalid(details: impl Into<String>) -> PackageError {
    PackageError::Invalid(details.into())
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

fn version(s: &str) -> bool {
    let parts: Vec<_> = s.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 9
                && p.bytes().all(|b| b.is_ascii_digit())
                && (!p.starts_with('0') || p.len() == 1)
        })
}

fn check_file(root: &Path, path: &str) -> Result<PathBuf, PackageError> {
    let mut current = root.to_path_buf();
    for part in path.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let device_num = |prefix| {
            stem.strip_prefix(prefix).is_some_and(|rest: &str| {
                rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit()
                    || matches!(rest, "¹" | "²" | "³")
            })
        };
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.trim() != part
            || part.ends_with('.')
            || part
                .chars()
                .any(|c| c.is_control() || "\\:<>?*|\"".contains(c))
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || device_num("COM")
            || device_num("LPT")
        {
            return Err(invalid(format!("unsafe package path: {path}")));
        }
        current.push(part);
        let metadata = fs::symlink_metadata(&current).map_err(|source| PackageError::Io {
            path: current.clone(),
            source,
        })?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(invalid(format!("reparse traversal is not allowed: {path}")));
            }
        }
        if metadata.file_type().is_symlink() {
            return Err(invalid(format!("symlink traversal is not allowed: {path}")));
        }
    }
    let canonical = resolve(&current)?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(invalid(format!(
            "package path is not a file inside its folder: {path}"
        )));
    }
    Ok(canonical)
}

fn resolve(path: &Path) -> Result<PathBuf, PackageError> {
    fs::canonicalize(path).map_err(|source| PackageError::Io {
        path: path.into(),
        source,
    })
}

fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>, PackageError> {
    let error = |source| PackageError::Io {
        path: path.into(),
        source,
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(error)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > max {
        return Err(invalid(format!(
            "metadata file too large: {}",
            path.display()
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (PathBuf, PackageManifest) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("abf-package-{}-{now}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("cover.png"), b"fixture image bytes").unwrap();
        fs::write(root.join("notice.txt"), b"Copyright fixture; MIT notice").unwrap();
        let manifest = PackageManifest {
            schema_version: 1,
            id: "covers".into(),
            version: "1.2.0".into(),
            kind: PackageKind::Asset,
            files: vec![PackageFile {
                id: "cover".into(),
                path: "cover.png".into(),
                kind: PackageFileKind::Image,
                title: "Cover".into(),
                creator: "Test artist".into(),
                source: "Test art collection".into(),
                license: PackageLicense::Mit,
                notice: Some("notice.txt".into()),
                tags: vec!["Cover".into()],
            }],
        };
        (root, manifest)
    }

    fn write(root: &Path, manifest: &PackageManifest) {
        fs::write(
            root.join(PACKAGE_MANIFEST),
            serde_json::to_vec(manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn read_only_import_preserves_notice_and_detects_duplicate_versions() {
        let (root, manifest) = fixture();
        write(&root, &manifest);
        let mut library = LocalPackageLibrary::default();
        let key = library.import_folder(&root).unwrap();
        assert_eq!(library.manifest(&key), Some(&manifest));
        let file = library.find_tag("cover").pop().unwrap();
        assert_eq!(
            library.resolve_file(&file).unwrap(),
            root.join("cover.png").canonicalize().unwrap()
        );
        let credits = library
            .credits([file.clone(), file], RightsContext::Commercial)
            .unwrap();
        assert_eq!(credits.len(), 1);
        assert_eq!(credits[0].creator, "Test artist");
        assert_eq!(credits[0].license.identifier(), "MIT");
        assert_eq!(
            credits[0].notice_text.as_deref(),
            Some("Copyright fixture; MIT notice")
        );
        assert!(matches!(
            library.import_folder(&root),
            Err(PackageError::Duplicate(_, _))
        ));
        assert_eq!(
            fs::read(root.join("cover.png")).unwrap(),
            b"fixture image bytes"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_path_escape_windows_aliases_missing_notices_and_commercial_nc() {
        let (root, mut manifest) = fixture();
        let mut library = LocalPackageLibrary::default();
        for path in [
            "../cover.png",
            "/cover.png",
            "C:/cover.png",
            "dir\\cover.png",
            "cover.png:other",
            "NUL.png",
        ] {
            manifest.files[0].path = path.into();
            write(&root, &manifest);
            assert!(library.import_folder(&root).is_err(), "{path}");
        }
        manifest.files[0].path = "cover.png".into();
        manifest.files[0].notice = None;
        write(&root, &manifest);
        assert!(library.import_folder(&root).is_err());
        manifest.files[0].license = PackageLicense::CcByNc;
        write(&root, &manifest);
        let key = library.import_folder(&root).unwrap();
        let file = PackageFileKey {
            package: key,
            file: "cover".into(),
        };
        assert!(matches!(
            library.credits([file.clone()], RightsContext::Commercial),
            Err(PackageError::Rights(_))
        ));
        assert_eq!(
            library
                .credits([file], RightsContext::NonCommercial)
                .unwrap()
                .len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }
}
