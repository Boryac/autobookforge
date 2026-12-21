//! Cross-project personal/team asset library (PRD v2.0 #19).
//!
//! Persists reusable fonts, images, vector patterns, and palettes across books
//! in a single JSON ledger with tags, SHA-256 digests, and license metadata.
//! Reuses [`LicensePolicy`] so `CC BY-NC` and unattributed `CC BY` assets are
//! explicitly flagged during commercial audits.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sources::{License, LicenseError, LicensePolicy, OpenSourceAsset};
use crate::AssetKind;

/// Serializable license tag matching [`License`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LibraryLicense {
    Cc0,
    CcBy,
    CcByNc,
    Ofl,
    Mit,
    Apache,
    Proprietary,
}

impl From<LibraryLicense> for License {
    fn from(l: LibraryLicense) -> Self {
        match l {
            LibraryLicense::Cc0 => License::Cc0,
            LibraryLicense::CcBy => License::CcBy,
            LibraryLicense::CcByNc => License::CcByNc,
            LibraryLicense::Ofl => License::Ofl,
            LibraryLicense::Mit => License::Mit,
            LibraryLicense::Apache => License::Apache,
            LibraryLicense::Proprietary => License::Proprietary,
        }
    }
}

impl LibraryLicense {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace([' ', '_'], "-").as_str() {
            "cc0" | "cc0-1.0" => Some(Self::Cc0),
            "cc-by" | "cc-by-3.0" | "cc-by-4.0" | "ccby" => Some(Self::CcBy),
            "cc-by-nc" | "cc-by-nc-4.0" | "ccbync" => Some(Self::CcByNc),
            "ofl" | "ofl-1.1" | "sil-ofl" => Some(Self::Ofl),
            "mit" => Some(Self::Mit),
            "apache" | "apache-2.0" => Some(Self::Apache),
            "proprietary" | "custom" => Some(Self::Proprietary),
            _ => None,
        }
    }
}

/// One record stored in the cross-project asset library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryAsset {
    pub id: String,
    pub label: String,
    pub kind: AssetKind,
    pub path: String,
    pub license: LibraryLicense,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

impl LibraryAsset {
    pub fn to_open_source_asset(&self) -> OpenSourceAsset {
        OpenSourceAsset {
            id: self.id.clone(),
            genre: self.tags.first().cloned().unwrap_or_default(),
            kind: self.kind,
            license: self.license.into(),
            attribution: self.attribution.clone(),
            handle: self.path.clone(),
        }
    }
}

/// Error returned by personal asset library operations.
#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Asset id already exists: {0}")]
    DuplicateId(String),
    #[error("Asset id not found: {0}")]
    NotFound(String),
    #[error("Invalid asset entry: {0}")]
    Invalid(String),
}

/// Commercial audit summary for a [`PersonalAssetLibrary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryAuditReport {
    pub total: usize,
    pub commercial_ok: usize,
    pub blocked: Vec<BlockedLibraryAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedLibraryAsset {
    pub id: String,
    pub reason: String,
}

/// Persistent cross-project asset library.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersonalAssetLibrary {
    pub schema: u32,
    pub assets: Vec<LibraryAsset>,
}

impl PersonalAssetLibrary {
    pub fn empty() -> Self {
        Self {
            schema: 1,
            assets: Vec::new(),
        }
    }

    /// Default per-user library path (`~/.autobookforge/asset-library.json`).
    pub fn default_path() -> PathBuf {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".autobookforge").join("asset-library.json")
    }

    /// Load library from JSON file, returning an empty library if file does not exist yet.
    pub fn load(path: &Path) -> Result<Self, LibraryError> {
        if !path.exists() {
            return Ok(Self::empty());
        }
        let text = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Persist library to JSON file (creating parent directory if needed).
    pub fn save(&self, path: &Path) -> Result<(), LibraryError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json + "\n")?;
        Ok(())
    }

    /// Insert a new asset (rejects empty id/path or duplicate id).
    pub fn add(&mut self, asset: LibraryAsset) -> Result<(), LibraryError> {
        if asset.id.trim().is_empty() || asset.path.trim().is_empty() {
            return Err(LibraryError::Invalid("id and path must be non-empty".into()));
        }
        if self.assets.iter().any(|a| a.id == asset.id) {
            return Err(LibraryError::DuplicateId(asset.id));
        }
        self.assets.push(asset);
        Ok(())
    }

    /// Remove an asset by id.
    pub fn remove(&mut self, id: &str) -> Result<LibraryAsset, LibraryError> {
        let pos = self
            .assets
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(|| LibraryError::NotFound(id.into()))?;
        Ok(self.assets.remove(pos))
    }

    /// List all stored assets.
    pub fn list(&self) -> &[LibraryAsset] {
        &self.assets
    }

    /// Search by query matching label, id, or any tag (case-insensitive).
    pub fn search(&self, query: &str) -> Vec<&LibraryAsset> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.assets.iter().collect();
        }
        self.assets
            .iter()
            .filter(|a| {
                a.id.to_ascii_lowercase().contains(&q)
                    || a.label.to_ascii_lowercase().contains(&q)
                    || a.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    /// Search assets that contain **all** requested tags (case-insensitive).
    pub fn search_by_tags(&self, tags: &[&str]) -> Vec<&LibraryAsset> {
        self.assets
            .iter()
            .filter(|a| {
                tags.iter().all(|req| {
                    let r = req.trim().to_ascii_lowercase();
                    a.tags.iter().any(|t| t.to_ascii_lowercase() == r)
                })
            })
            .collect()
    }

    /// Run commercial license policy audit across the whole library.
    pub fn audit_commercial(&self) -> LibraryAuditReport {
        let policy = LicensePolicy::commercial();
        let mut commercial_ok = 0usize;
        let mut blocked = Vec::new();
        for a in &self.assets {
            let os = a.to_open_source_asset();
            match policy.permit(&os) {
                Ok(()) => commercial_ok += 1,
                Err(LicenseError::NonCommercialBlocked { id }) => {
                    blocked.push(BlockedLibraryAsset {
                        id,
                        reason: "CC BY-NC is blocked in commercial mode".into(),
                    });
                }
                Err(LicenseError::AttributionRequired { id }) => {
                    blocked.push(BlockedLibraryAsset {
                        id,
                        reason: "Attribution text is required by license".into(),
                    });
                }
            }
        }
        LibraryAuditReport {
            total: self.assets.len(),
            commercial_ok,
            blocked,
        }
    }

    /// Collect formatted attribution lines for a subset of asset ids (for colophon generation).
    pub fn attributions_for(&self, ids: &[&str]) -> Vec<String> {
        let mut lines = Vec::new();
        for id in ids {
            if let Some(a) = self.assets.iter().find(|x| x.id == *id) {
                let lic: License = a.license.into();
                if lic.requires_attribution() || !a.attribution.trim().is_empty() {
                    let credit = if a.attribution.trim().is_empty() {
                        "Unknown author"
                    } else {
                        a.attribution.trim()
                    };
                    lines.push(format!("{} — {} ({})", a.label, credit, lic.label()));
                }
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_search_audit_and_persist() {
        let mut lib = PersonalAssetLibrary::empty();
        lib.add(LibraryAsset {
            id: "tex.paper1".into(),
            label: "Paper Fiber".into(),
            kind: AssetKind::Image,
            path: "assets/premium-textures/paper-fiber-neutral.png".into(),
            license: LibraryLicense::Cc0,
            attribution: "ambientCG".into(),
            source_url: None,
            tags: vec!["paper".into(), "texture".into()],
            sha256: None,
        })
        .unwrap();
        lib.add(LibraryAsset {
            id: "pat.nc".into(),
            label: "Traditional Pattern NC".into(),
            kind: AssetKind::Vector,
            path: "patterns/nc.svg".into(),
            license: LibraryLicense::CcByNc,
            attribution: "Wenyang".into(),
            source_url: None,
            tags: vec!["pattern".into(), "ancient".into()],
            sha256: None,
        })
        .unwrap();
        lib.add(LibraryAsset {
            id: "icon.noattr".into(),
            label: "Unattributed Icon".into(),
            kind: AssetKind::Vector,
            path: "icons/a.svg".into(),
            license: LibraryLicense::CcBy,
            attribution: "".into(),
            source_url: None,
            tags: vec!["icon".into()],
            sha256: None,
        })
        .unwrap();

        assert_eq!(lib.search_by_tags(&["paper"]).len(), 1);
        let audit = lib.audit_commercial();
        assert_eq!(audit.total, 3);
        assert_eq!(audit.commercial_ok, 1);
        assert_eq!(audit.blocked.len(), 2);

        let lines = lib.attributions_for(&["tex.paper1", "pat.nc"]);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("ambientCG"));

        let path = std::env::temp_dir().join(format!("abf_lib_test_{}.json", std::process::id()));
        lib.save(&path).unwrap();
        let loaded = PersonalAssetLibrary::load(&path).unwrap();
        assert_eq!(loaded.list().len(), 3);
        let _ = std::fs::remove_file(&path);
    }
}
