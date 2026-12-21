//! Local editorial version lineage, separate from automatic export history.
//! A published edition is an explicitly named node pointing at an existing
//! archive; several editions may share a parent (e.g. corrected and expanded).
//! This model records metadata only: it never copies, restores, or deletes
//! artifacts. Save assumes one writer; callers must serialize edits.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::bookfile_diff::{
    BookfileDiff, BookfileDiffError, MANIFEST_COMPARE_MAX_BYTES, compare_bookfile_manifests,
    validate_manifest_snapshot,
};
use crate::history::SNAPSHOT_DIR;

pub const EDITIONS_FILE: &str = ".abf-editions.json";

#[derive(Debug, Error)]
pub enum EditionError {
    #[error("edition metadata I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid edition JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid edition graph: {0}")]
    Invalid(String),
    #[error("no local archive found for snapshot `{0}`")]
    MissingArchive(String),
    #[error("comparison needs a child and parent both explicitly bound to retained Bookfile bytes")]
    UnboundManifest,
    #[error("selected {0} Bookfile bytes do not match the registered edition")]
    ManifestMismatch(&'static str),
    #[error("selected Bookfile must be UTF-8")]
    ManifestEncoding,
    #[error(transparent)]
    Manifest(#[from] BookfileDiffError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditionKind {
    First,
    NewEdition,
    Revised,
    Expanded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edition {
    /// Immutable short ID or release tag; unique across this lineage.
    pub id: String,
    pub title: String,
    pub kind: EditionKind,
    pub parent: Option<String>,
    /// Safe single-directory archive reference (as used by export history).
    pub snapshot: String,
    #[serde(default)]
    pub changes: Vec<String>,
    /// Operator-selected exact Bookfile bytes; not proof of build provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_blake3: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionLineage {
    editions: BTreeMap<String, Edition>,
}

const MAX_TRACE_DEPTH: usize = 256;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EditionRelationship {
    SingleSelection,
    SameEdition,
    SelectedIsAncestor,
    RelativeIsAncestor,
    Diverged,
}

#[derive(Debug, Serialize)]
pub struct EditionTraceStep<'a> {
    pub id: &'a str,
    pub kind: EditionKind,
    pub registered_snapshot: &'a str,
    pub manifest_bound: bool,
}

#[derive(Debug, Serialize)]
pub struct EditionTrace<'a> {
    pub schema_version: u8,
    pub read_only: bool,
    pub archive_files_checked: bool,
    pub root_edition: &'a str,
    pub selected: &'a str,
    pub relative_to: Option<&'a str>,
    pub common_predecessor: Option<&'a str>,
    pub relationship: EditionRelationship,
    pub selected_path: Vec<EditionTraceStep<'a>>,
    pub relative_path: Option<Vec<EditionTraceStep<'a>>>,
}

impl EditionLineage {
    /// Trace declared edition metadata, never the archive path or its contents.
    /// When two IDs are supplied, both paths start at their nearest common
    /// predecessor; in equality/ancestry cases this is the shared edition itself.
    pub fn trace(
        &self,
        selected: &str,
        relative_to: Option<&str>,
    ) -> Result<EditionTrace<'_>, EditionError> {
        let selected_path = self.trace_to_root(selected)?;
        let other_path = relative_to.map(|id| self.trace_to_root(id)).transpose()?;
        let selected = selected_path
            .last()
            .expect("a trace always includes its requested node")
            .id
            .as_str();
        let relative_to = other_path
            .as_ref()
            .and_then(|path| path.last())
            .map(|edition| edition.id.as_str());
        let root_edition = selected_path[0].id.as_str();
        let (start, common_predecessor, relationship) = match other_path.as_deref() {
            None => (0, None, EditionRelationship::SingleSelection),
            Some(other) => {
                let common_len = selected_path
                    .iter()
                    .zip(other)
                    .take_while(|(a, b)| a.id == b.id)
                    .count();
                let start = common_len
                    .checked_sub(1)
                    .ok_or_else(|| invalid("editions do not have a common root"))?;
                let relationship =
                    match (common_len == selected_path.len(), common_len == other.len()) {
                        (true, true) => EditionRelationship::SameEdition,
                        (true, false) => EditionRelationship::SelectedIsAncestor,
                        (false, true) => EditionRelationship::RelativeIsAncestor,
                        (false, false) => EditionRelationship::Diverged,
                    };
                (start, Some(selected_path[start].id.as_str()), relationship)
            }
        };
        fn summarize<'a>(path: &[&'a Edition]) -> Vec<EditionTraceStep<'a>> {
            path.iter()
                .map(|edition| EditionTraceStep {
                    id: &edition.id,
                    kind: edition.kind,
                    registered_snapshot: &edition.snapshot,
                    manifest_bound: edition.manifest_blake3.is_some(),
                })
                .collect()
        }
        Ok(EditionTrace {
            schema_version: 1,
            read_only: true,
            archive_files_checked: false,
            root_edition,
            selected,
            relative_to,
            common_predecessor,
            relationship,
            selected_path: summarize(&selected_path[start..]),
            relative_path: other_path.as_ref().map(|path| summarize(&path[start..])),
        })
    }

    fn trace_to_root(&self, id: &str) -> Result<Vec<&Edition>, EditionError> {
        let mut node = self.get(id).ok_or_else(|| invalid("unknown edition ID"))?;
        let mut path = Vec::new();
        let mut seen = BTreeSet::new();
        loop {
            validate_edition(node)?;
            if path.len() == MAX_TRACE_DEPTH || !seen.insert(node.id.as_str()) {
                return Err(invalid(
                    "edition trace is cyclic or exceeds 256 generations",
                ));
            }
            path.push(node);
            let Some(parent) = node.parent.as_deref() else {
                break;
            };
            node = self
                .get(parent)
                .filter(|entry| entry.id == parent)
                .ok_or_else(|| invalid("edition trace has an unregistered predecessor"))?;
        }
        path.reverse();
        Ok(path)
    }

    /// Validate already selected manifest bytes without following references.
    pub fn manifest_fingerprint(bytes: &[u8]) -> Result<String, EditionError> {
        let text = manifest_text(bytes)?;
        validate_manifest_snapshot(text)?;
        Ok(blake3::hash(bytes).to_hex().to_string())
    }

    /// Return the ordered registered pair only when both explicitly carry a
    /// manifest binding. Legacy records cannot silently acquire a binding.
    pub fn manifest_pair(&self, child_id: &str) -> Result<(&Edition, &Edition), EditionError> {
        let child = self
            .get(child_id)
            .ok_or_else(|| invalid("unknown edition"))?;
        let parent = self
            .get(
                child
                    .parent
                    .as_deref()
                    .ok_or(EditionError::UnboundManifest)?,
            )
            .ok_or(EditionError::UnboundManifest)?;
        if parent.manifest_blake3.is_none() || child.manifest_blake3.is_none() {
            return Err(EditionError::UnboundManifest);
        }
        Ok((parent, child))
    }

    /// Read-only manifest declaration diff. This checks exact operator-linked
    /// bytes, not referenced chapters, generated artifacts or publication state.
    pub fn compare_manifests(
        &self,
        child: &str,
        before: &[u8],
        after: &[u8],
    ) -> Result<BookfileDiff, EditionError> {
        let (parent, child) = self.manifest_pair(child)?;
        let before_text = manifest_text(before)?;
        let after_text = manifest_text(after)?;
        for (label, entry, bytes) in [("parent", parent, before), ("child", child, after)] {
            if Some(blake3::hash(bytes).to_hex().as_str()) != entry.manifest_blake3.as_deref() {
                return Err(EditionError::ManifestMismatch(label));
            }
        }
        Ok(compare_bookfile_manifests(before_text, after_text)?)
    }

    /// Decode an explicitly chosen local metadata snapshot without touching
    /// the recorded archive paths or any project files.
    pub fn from_identifier_snapshot(bytes: &[u8]) -> Result<Self, EditionError> {
        if bytes.len() > crate::distribution::IDENTIFIER_SNAPSHOT_LIMIT {
            return Err(invalid("identifier lineage snapshot exceeds 1 MiB"));
        }
        let lineage: Self = serde_json::from_slice(bytes)?;
        lineage.validate()?;
        Ok(lineage)
    }

    pub fn load(out_dir: &Path) -> Result<Self, EditionError> {
        let path = out_dir.join(EDITIONS_FILE);
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let lineage: Self = serde_json::from_slice(&bytes)?;
        lineage.validate()?;
        Ok(lineage)
    }

    /// Save metadata via a same-directory temporary file, leaving the previous
    /// record in place when writing fails.
    pub fn save(&self, out_dir: &Path) -> Result<(), EditionError> {
        self.validate()?;
        let json = serde_json::to_vec_pretty(self)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let tmp = out_dir.join(format!(
            "{EDITIONS_FILE}.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        let written = file.write_all(&json).and_then(|_| file.sync_all());
        drop(file);
        let result = written.and_then(|_| fs::rename(&tmp, out_dir.join(EDITIONS_FILE)));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(Into::into)
    }

    /// Register an already archived edition. No artifacts are read or modified.
    pub fn record(&mut self, out_dir: &Path, edition: Edition) -> Result<(), EditionError> {
        validate_edition(&edition)?;
        if self.editions.contains_key(&edition.id) {
            return Err(invalid(format!("duplicate edition: {}", edition.id)));
        }
        match &edition.parent {
            Some(parent) if !self.editions.contains_key(parent) => {
                return Err(invalid(format!("unknown parent: {parent}")));
            }
            None if !self.editions.is_empty() => {
                return Err(invalid("only one first edition is allowed"));
            }
            _ => {}
        }
        let archive_root = out_dir.join(SNAPSHOT_DIR);
        let archive = archive_root.join(&edition.snapshot);
        match (
            out_dir.canonicalize(),
            archive_root.canonicalize(),
            archive.canonicalize(),
        ) {
            (Ok(out), Ok(root), Ok(path))
                if root.starts_with(&out) && path.starts_with(&root) && path.is_dir() => {}
            _ => return Err(EditionError::MissingArchive(edition.snapshot)),
        }
        self.editions.insert(edition.id.clone(), edition);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Edition> {
        self.editions.get(id)
    }

    pub fn editions(&self) -> impl Iterator<Item = &Edition> {
        self.editions.values()
    }

    pub fn children<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Edition> + 'a {
        self.editions
            .values()
            .filter(move |edition| edition.parent.as_deref() == Some(id))
    }

    /// The parent/current archive references for a Semantic Diff or review UI.
    pub fn comparison(&self, id: &str) -> Option<(&str, &str)> {
        let edition = self.get(id)?;
        let parent = self.get(edition.parent.as_deref()?)?;
        Some((&parent.snapshot, &edition.snapshot))
    }

    fn validate(&self) -> Result<(), EditionError> {
        let mut roots = 0;
        for (id, edition) in &self.editions {
            validate_edition(edition)?;
            if id != &edition.id {
                return Err(invalid(format!("edition key mismatch: {id}")));
            }
            if edition.parent.is_none() {
                roots += 1;
            }
        }
        if !self.editions.is_empty() && roots != 1 {
            return Err(invalid("expected exactly one first edition"));
        }
        let mut classified = BTreeSet::new();
        for id in self.editions.keys() {
            let mut path = BTreeSet::new();
            let mut current = id.as_str();
            loop {
                if classified.contains(current) {
                    break;
                }
                if !path.insert(current) {
                    return Err(invalid(format!("edition cycle: {id}")));
                }
                let node = self
                    .get(current)
                    .ok_or_else(|| invalid(format!("unknown parent: {current}")))?;
                match node.parent.as_deref() {
                    Some(parent) => current = parent,
                    None => break,
                }
            }
            classified.extend(path);
        }
        Ok(())
    }
}

fn manifest_text(bytes: &[u8]) -> Result<&str, EditionError> {
    if bytes.len() > MANIFEST_COMPARE_MAX_BYTES {
        return Err(BookfileDiffError::TooLarge("selected").into());
    }
    std::str::from_utf8(bytes).map_err(|_| EditionError::ManifestEncoding)
}

fn validate_edition(edition: &Edition) -> Result<(), EditionError> {
    fn safe_id(s: &str) -> bool {
        // No separators, dot-components, leading/trailing whitespace, or drive syntax.
        !s.is_empty()
            && s.len() <= 128
            && s.as_bytes()[0].is_ascii_alphanumeric()
            && s.as_bytes()[s.len() - 1].is_ascii_alphanumeric()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    }
    if !safe_id(&edition.id) || !safe_id(&edition.snapshot) || edition.title.trim().is_empty() {
        return Err(invalid("invalid edition ID, title or archive reference"));
    }
    if edition.manifest_blake3.as_deref().is_some_and(|value| {
        value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    }) {
        return Err(invalid("invalid exact manifest fingerprint"));
    }
    if edition.parent.is_none() != (edition.kind == EditionKind::First) {
        return Err(invalid("only the first edition may have no parent"));
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> EditionError {
    EditionError::Invalid(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(id: &str, kind: EditionKind, parent: Option<&str>) -> Edition {
        Edition {
            id: id.into(),
            title: format!("Book {id}"),
            snapshot: format!("snap-{id}"),
            parent: parent.map(str::to_owned),
            kind,
            changes: vec![format!("Changes for {id}")],
            manifest_blake3: None,
        }
    }

    #[test]
    fn records_a_branch_and_persists_parent_snapshot_comparisons() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let out =
            std::env::temp_dir().join(format!("abf-editions-{}-{unique}", std::process::id()));
        for snapshot in ["snap-v1", "snap-v1.1", "snap-v2"] {
            fs::create_dir_all(out.join(SNAPSHOT_DIR).join(snapshot)).unwrap();
        }
        let mut lineage = EditionLineage::load(&out).unwrap();
        assert!(matches!(
            lineage.record(&out, make("v0", EditionKind::First, None)),
            Err(EditionError::MissingArchive(_))
        ));
        lineage
            .record(&out, make("v1", EditionKind::First, None))
            .unwrap();
        lineage.save(&out).unwrap();
        lineage
            .record(&out, make("v1.1", EditionKind::Revised, Some("v1")))
            .unwrap();
        lineage
            .record(&out, make("v2", EditionKind::Expanded, Some("v1")))
            .unwrap();
        lineage.save(&out).unwrap();
        let loaded = EditionLineage::load(&out).unwrap();
        assert_eq!(loaded, lineage);
        assert_eq!(loaded.children("v1").count(), 2);
        assert_eq!(loaded.comparison("v2"), Some(("snap-v1", "snap-v2")));
        assert_eq!(
            loaded.get("v1.1").unwrap().changes,
            vec!["Changes for v1.1"]
        );
        assert!(matches!(
            lineage.record(&out, make("v1", EditionKind::First, None)),
            Err(EditionError::Invalid(_))
        ));
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn rejects_a_disconnected_cycle_and_invalid_snapshot_reference() {
        let lineage = EditionLineage {
            editions: [
                ("root".into(), make("root", EditionKind::First, None)),
                (
                    "left".into(),
                    make("left", EditionKind::Revised, Some("right")),
                ),
                (
                    "right".into(),
                    make("right", EditionKind::Revised, Some("left")),
                ),
            ]
            .into(),
        };
        assert!(
            lineage
                .validate()
                .unwrap_err()
                .to_string()
                .contains("cycle")
        );
        let mut edition = make("x", EditionKind::First, None);
        edition.snapshot = "../invalid".into();
        assert!(validate_edition(&edition).is_err());
    }
}
