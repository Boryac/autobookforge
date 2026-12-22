//! 35-family Open Source Font Registry & on-demand syncer (PRD v2.0 §5.3).
//!
//! Reads `tools/font-registry/catalog.json` and `assets/fonts/staged-manifest.json`
//! to report staged/verified status, resolve verified local font binaries with MIME
//! types for EPUB/PDF embedding, and sync missing font families on demand via
//! [`crate::sync::HttpFetcher`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sha256::{sha256_file, sha256_hex};
use crate::sync::HttpFetcher;

/// Error returned by font registry operations.
#[derive(Debug, Error)]
pub enum FontRegistryError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unknown font family id: {0}")]
    UnknownFamily(String),
    #[error("Font family has no pinned manifest entry: {0}")]
    NoManifestEntry(String),
    #[error("Font family {id} file {path} has no direct download URL (archive-only)")]
    NoDirectUrl { id: String, path: String },
    #[error("Font magic bytes invalid for {id} ({path})")]
    InvalidFontMagic { id: String, path: String },
    #[error("SHA-256 mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("HTTP fetch error: {0}")]
    Http(String),
    #[error("Invalid relative path: {0}")]
    InvalidPath(String),
}

/// Planned delivery mode in `catalog.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontPlanMode {
    Builtin,
    Sync,
}

/// Catalog metadata for one font family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontCatalogEntry {
    pub number: u32,
    pub id: String,
    pub family: String,
    pub group: String,
    pub plan: FontPlanMode,
    #[serde(rename = "sourceHint")]
    pub source_hint: String,
    #[serde(rename = "chineseName", default)]
    pub chinese_name: Option<String>,
}

/// Root document of `tools/font-registry/catalog.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontCatalog {
    pub schema: u32,
    #[serde(default)]
    pub origin: String,
    pub fonts: Vec<FontCatalogEntry>,
}

impl FontCatalog {
    pub fn load(path: &Path) -> Result<Self, FontRegistryError> {
        let text = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn from_json(json: &str) -> Result<Self, FontRegistryError> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn get(&self, id: &str) -> Option<&FontCatalogEntry> {
        self.fonts.iter().find(|f| f.id == id)
    }

    pub fn builtin(&self) -> impl Iterator<Item = &FontCatalogEntry> {
        self.fonts.iter().filter(|f| f.plan == FontPlanMode::Builtin)
    }
}

/// One staged font binary descriptor inside `staged-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFontFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(rename = "archiveMember", default)]
    pub archive_member: Option<String>,
}

/// License descriptor inside `staged-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFontLicense {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub identifier: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(rename = "archiveMember", default)]
    pub archive_member: Option<String>,
}

/// One staged font family entry inside `staged-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFontRecord {
    pub id: String,
    pub source: String,
    pub revision: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(rename = "archiveUrl", default)]
    pub archive_url: Option<String>,
    #[serde(rename = "archiveSha256", default)]
    pub archive_sha256: Option<String>,
    pub files: Vec<StagedFontFile>,
    pub license: StagedFontLicense,
}

/// Root document of `assets/fonts/staged-manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedFontManifest {
    pub schema: u32,
    #[serde(rename = "digestProvenance", default)]
    pub digest_provenance: String,
    pub fonts: Vec<StagedFontRecord>,
}

impl StagedFontManifest {
    pub fn load(path: &Path) -> Result<Self, FontRegistryError> {
        let text = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn from_json(json: &str) -> Result<Self, FontRegistryError> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn get(&self, id: &str) -> Option<&StagedFontRecord> {
        self.fonts.iter().find(|f| f.id == id)
    }
}

/// Verification state of one font family relative to a local staging root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontStageState {
    Verified,
    MissingFiles,
    ChecksumMismatch,
    NotStaged,
}

/// Combined status view for CLI and Studio UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontFamilyStatus {
    pub number: u32,
    pub id: String,
    pub family: String,
    pub chinese_name: Option<String>,
    pub group: String,
    pub plan: FontPlanMode,
    pub state: FontStageState,
    pub license: Option<String>,
    pub source: String,
    pub files: Vec<String>,
}

/// Resolved, verified local font binary ready for EPUB/PDF embedding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFontFile {
    pub id: String,
    pub family: String,
    pub path: PathBuf,
    pub filename: String,
    pub media_type: &'static str,
    pub sha256: String,
}

/// Determine IANA font MIME type from extension.
pub fn font_media_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "ttf" => Some("font/ttf"),
        "otf" => Some("font/otf"),
        "woff" => Some("font/woff"),
        "woff2" => Some("font/woff2"),
        "ttc" | "otc" => Some("font/collection"),
        _ => None,
    }
}

/// Validate the first 4 magic bytes of a font buffer against its file extension.
pub fn validate_font_magic(path: &Path, bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let head = &bytes[..4];
    match ext.as_str() {
        "ttf" => head == [0x00, 0x01, 0x00, 0x00] || head == b"true",
        "otf" => head == b"OTTO" || head == [0x00, 0x01, 0x00, 0x00],
        "ttc" | "otc" => head == b"ttcf",
        "woff" => head == b"wOFF",
        "woff2" => head == b"wOF2",
        _ => false,
    }
}

fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, FontRegistryError> {
    if rel.is_empty() || rel.contains('\\') || rel.contains(':') || rel.starts_with('/') {
        return Err(FontRegistryError::InvalidPath(rel.into()));
    }
    let mut out = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(FontRegistryError::InvalidPath(rel.into()));
        }
        out.push(part);
    }
    Ok(out)
}

/// Inspect status of all families in `catalog` against `manifest` and `root`.
pub fn inspect_font_registry(
    catalog: &FontCatalog,
    manifest: &StagedFontManifest,
    root: &Path,
) -> Vec<FontFamilyStatus> {
    let by_id: HashMap<&str, &StagedFontRecord> = manifest
        .fonts
        .iter()
        .map(|r| (r.id.as_str(), r))
        .collect();

    catalog
        .fonts
        .iter()
        .map(|entry| {
            let Some(rec) = by_id.get(entry.id.as_str()) else {
                return FontFamilyStatus {
                    number: entry.number,
                    id: entry.id.clone(),
                    family: entry.family.clone(),
                    chinese_name: entry.chinese_name.clone(),
                    group: entry.group.clone(),
                    plan: entry.plan,
                    state: FontStageState::NotStaged,
                    license: None,
                    source: entry.source_hint.clone(),
                    files: Vec::new(),
                };
            };

            let mut state = FontStageState::Verified;
            for f in &rec.files {
                match safe_join(root, &f.path) {
                    Ok(p) if p.is_file() => match sha256_file(&p) {
                        Ok(digest) if digest.eq_ignore_ascii_case(&f.sha256) => {}
                        _ => state = FontStageState::ChecksumMismatch,
                    },
                    _ => {
                        state = FontStageState::MissingFiles;
                        break;
                    }
                }
            }
            if state == FontStageState::Verified {
                match safe_join(root, &rec.license.path) {
                    Ok(p) if p.is_file() => match sha256_file(&p) {
                        Ok(digest) if digest.eq_ignore_ascii_case(&rec.license.sha256) => {}
                        _ => state = FontStageState::ChecksumMismatch,
                    },
                    _ => state = FontStageState::MissingFiles,
                }
            }

            FontFamilyStatus {
                number: entry.number,
                id: entry.id.clone(),
                family: entry.family.clone(),
                chinese_name: entry.chinese_name.clone(),
                group: entry.group.clone(),
                plan: entry.plan,
                state,
                license: Some(rec.license.identifier.clone()),
                source: rec.source.clone(),
                files: rec.files.iter().map(|f| f.path.clone()).collect(),
            }
        })
        .collect()
}

/// Resolve the primary verified local font file for a catalog family id.
pub fn resolve_font_file(
    catalog: &FontCatalog,
    manifest: &StagedFontManifest,
    root: &Path,
    id: &str,
) -> Option<ResolvedFontFile> {
    let entry = catalog.get(id)?;
    let rec = manifest.get(id)?;
    let first = rec.files.first()?;
    let path = safe_join(root, &first.path).ok()?;
    if !path.is_file() {
        return None;
    }
    let media_type = font_media_type(&path)?;
    let filename = path.file_name()?.to_str()?.to_string();
    let digest = sha256_file(&path).ok()?;
    if !digest.eq_ignore_ascii_case(&first.sha256) {
        return None;
    }
    Some(ResolvedFontFile {
        id: entry.id.clone(),
        family: entry.family.clone(),
        path,
        filename,
        media_type,
        sha256: digest,
    })
}

/// Download and verify one font family from its pinned direct URLs into `root`.
///
/// Uses atomic write-then-rename and verifies SHA-256 + font magic bytes before
/// committing each file.
pub fn sync_font_family(
    catalog: &FontCatalog,
    manifest: &StagedFontManifest,
    root: &Path,
    id: &str,
    fetcher: &dyn HttpFetcher,
) -> Result<Vec<PathBuf>, FontRegistryError> {
    if catalog.get(id).is_none() {
        return Err(FontRegistryError::UnknownFamily(id.into()));
    }
    let rec = manifest
        .get(id)
        .ok_or_else(|| FontRegistryError::NoManifestEntry(id.into()))?;

    let mut written = Vec::new();
    for f in &rec.files {
        let dest = safe_join(root, &f.path)?;
        if dest.is_file() {
            if let Ok(d) = sha256_file(&dest) {
                if d.eq_ignore_ascii_case(&f.sha256) {
                    written.push(dest);
                    continue;
                }
            }
        }
        let url = f
            .source
            .as_deref()
            .ok_or_else(|| FontRegistryError::NoDirectUrl {
                id: id.into(),
                path: f.path.clone(),
            })?;
        let bytes = fetcher.get_bytes(url).map_err(FontRegistryError::Http)?;
        if !validate_font_magic(&dest, &bytes) {
            return Err(FontRegistryError::InvalidFontMagic {
                id: id.into(),
                path: f.path.clone(),
            });
        }
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(&f.sha256) {
            return Err(FontRegistryError::ChecksumMismatch {
                path: f.path.clone(),
                expected: f.sha256.clone(),
                actual,
            });
        }
        write_atomic(&dest, &bytes)?;
        written.push(dest);
    }

    // License file
    let lic_dest = safe_join(root, &rec.license.path)?;
    if !(lic_dest.is_file()
        && sha256_file(&lic_dest)
            .map(|d| d.eq_ignore_ascii_case(&rec.license.sha256))
            .unwrap_or(false))
    {
        let lic_url = rec
            .license
            .source
            .as_deref()
            .ok_or_else(|| FontRegistryError::NoDirectUrl {
                id: id.into(),
                path: rec.license.path.clone(),
            })?;
        let bytes = fetcher
            .get_bytes(lic_url)
            .map_err(FontRegistryError::Http)?;
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(&rec.license.sha256) {
            return Err(FontRegistryError::ChecksumMismatch {
                path: rec.license.path.clone(),
                expected: rec.license.sha256.clone(),
                actual,
            });
        }
        write_atomic(&lic_dest, &bytes)?;
    }
    written.push(lic_dest);
    Ok(written)
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension(format!(
        "{}.tmp",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::MockHttpFetcher;

    fn sample_ttf() -> Vec<u8> {
        let mut v = vec![0x00, 0x01, 0x00, 0x00];
        v.extend_from_slice(&[0u8; 32]);
        v
    }

    #[test]
    fn sync_and_resolve_with_mock_fetcher() {
        let dir = std::env::temp_dir().join(format!("abf_font_reg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let font = sample_ttf();
        let font_sha = sha256_hex(&font);
        let lic = b"SIL OPEN FONT LICENSE 1.1\n";
        let lic_sha = sha256_hex(lic);

        let catalog = FontCatalog {
            schema: 1,
            origin: "test".into(),
            fonts: vec![FontCatalogEntry {
                number: 1,
                id: "demo-serif".into(),
                family: "Demo Serif".into(),
                group: "test".into(),
                plan: FontPlanMode::Builtin,
                source_hint: "https://example.test/demo".into(),
                chinese_name: None,
            }],
        };
        let manifest = StagedFontManifest {
            schema: 1,
            digest_provenance: "test".into(),
            fonts: vec![StagedFontRecord {
                id: "demo-serif".into(),
                source: "https://example.test/demo".into(),
                revision: "abc1234".into(),
                tag: None,
                archive_url: None,
                archive_sha256: None,
                files: vec![StagedFontFile {
                    path: "demo-serif/DemoSerif-Regular.ttf".into(),
                    size: font.len() as u64,
                    sha256: font_sha.clone(),
                    source: Some("https://example.test/demo/font.ttf".into()),
                    archive_member: None,
                }],
                license: StagedFontLicense {
                    path: "demo-serif/OFL.txt".into(),
                    size: lic.len() as u64,
                    sha256: lic_sha,
                    identifier: "OFL-1.1".into(),
                    source: Some("https://example.test/demo/OFL.txt".into()),
                    archive_member: None,
                },
            }],
        };

        let mut mock = MockHttpFetcher::new();
        mock.insert("https://example.test/demo/font.ttf", font);
        mock.insert("https://example.test/demo/OFL.txt", lic.to_vec());

        let status_before = inspect_font_registry(&catalog, &manifest, &dir);
        assert_eq!(status_before[0].state, FontStageState::MissingFiles);

        sync_font_family(&catalog, &manifest, &dir, "demo-serif", &mock).unwrap();

        let status_after = inspect_font_registry(&catalog, &manifest, &dir);
        assert_eq!(status_after[0].state, FontStageState::Verified);

        let resolved = resolve_font_file(&catalog, &manifest, &dir, "demo-serif").unwrap();
        assert_eq!(resolved.media_type, "font/ttf");
        assert_eq!(resolved.sha256, font_sha);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_checksum_mismatch() {
        let dir = std::env::temp_dir().join(format!("abf_font_bad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let catalog = FontCatalog {
            schema: 1,
            origin: "test".into(),
            fonts: vec![FontCatalogEntry {
                number: 1,
                id: "bad-font".into(),
                family: "Bad".into(),
                group: "test".into(),
                plan: FontPlanMode::Sync,
                source_hint: "https://example.test/bad".into(),
                chinese_name: None,
            }],
        };
        let manifest = StagedFontManifest {
            schema: 1,
            digest_provenance: "test".into(),
            fonts: vec![StagedFontRecord {
                id: "bad-font".into(),
                source: "https://example.test/bad".into(),
                revision: "abc1234".into(),
                tag: None,
                archive_url: None,
                archive_sha256: None,
                files: vec![StagedFontFile {
                    path: "bad-font/Bad.ttf".into(),
                    size: 36,
                    sha256: "0".repeat(64),
                    source: Some("https://example.test/bad/font.ttf".into()),
                    archive_member: None,
                }],
                license: StagedFontLicense {
                    path: "bad-font/OFL.txt".into(),
                    size: 4,
                    sha256: "0".repeat(64),
                    identifier: "OFL-1.1".into(),
                    source: Some("https://example.test/bad/OFL.txt".into()),
                    archive_member: None,
                },
            }],
        };
        let mut mock = MockHttpFetcher::new();
        mock.insert("https://example.test/bad/font.ttf", sample_ttf());
        let err = sync_font_family(&catalog, &manifest, &dir, "bad-font", &mock).unwrap_err();
        assert!(matches!(err, FontRegistryError::ChecksumMismatch { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
