//! Read-only local edition metadata for one explicitly selected export directory.
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct RegisteredEditionLineage {
    pub nodes: Vec<RegisteredEditionNode>,
    pub archive_files_read: bool,
    pub publication_approved: bool,
}

#[derive(Debug, Serialize)]
pub struct RegisteredEditionNode {
    pub id: String,
    pub parent: Option<String>,
    pub depth: usize,
    pub kind: EditionKind,
    pub manifest_bound: bool,
    pub history_record: HistoryAssociation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_snapshot: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryAssociation {
    Listed,
    NotListed,
    Ambiguous,
}

use abf_project::editions::EditionKind;
use serde::Serialize;

/// Read the two fixed metadata files only. A reported history association
/// is not verification of an archive file, authorship, or release status.
pub fn inspect_registered_edition_lineage(
    output: &Path,
) -> Result<RegisteredEditionLineage, String> {
    #[cfg(not(windows))]
    {
        let _ = output;
        Err("registered edition lineage requires a checked local Windows export directory".into())
    }
    #[cfg(windows)]
    {
        use abf_project::{
            editions::{Edition, EditionLineage, EDITIONS_FILE},
            history::{ExportHistory, HISTORY_FILE, MAX_ENTRIES},
        };
        use std::{collections::BTreeMap, fs, io::ErrorKind};
        const MAX_NODES: usize = 64;
        let root = super::check_local_selection(output)
            .map_err(|_| "choose a fixed local export directory")?;
        let _pins = super::receipt::recovery_windows::pin_dirs(&root)
            .map_err(|_| "could not verify the export directory")?;
        let read = |name, cap| {
            let path = root.join(name);
            match fs::symlink_metadata(&path) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
                Err(_) => Err("could not open fixed edition/history metadata"),
                Ok(_) => super::bounded_read(&path, cap)
                    .map(Some)
                    .map_err(|_| "edition/history metadata is not an ordinary bounded local file"),
            }
        };
        let mut seen = RegisteredEditionLineage {
            nodes: Vec::new(),
            archive_files_read: false,
            publication_approved: false,
        };
        let Some(raw) = read(EDITIONS_FILE, 1024 * 1024)? else {
            return Ok(seen);
        };
        let lineage = EditionLineage::from_identifier_snapshot(&raw)
            .map_err(|_| "registered edition graph is not valid")?;
        let count = lineage.editions().take(MAX_NODES + 1).count();
        if count > MAX_NODES {
            return Err("registered lineage exceeds the 64-edition view limit".into());
        }
        if count == 0 {
            return Ok(seen);
        }
        let history: ExportHistory = read(HISTORY_FILE, 2 * 1024 * 1024)?.map_or_else(
            || Ok(ExportHistory::default()),
            |bytes| {
                serde_json::from_slice(&bytes)
                    .map_err(|_| "local export history metadata is invalid")
            },
        )?;
        if history.entries.len() > MAX_ENTRIES {
            return Err("local export history exceeds its record limit".into());
        }
        let mut records = BTreeMap::<_, usize>::new();
        for item in &history.entries {
            *records.entry(item.snapshot.as_str()).or_default() += 1;
        }
        let mut branches = BTreeMap::<Option<&str>, Vec<&Edition>>::new();
        for node in lineage.editions() {
            branches
                .entry(node.parent.as_deref())
                .or_default()
                .push(node);
        }
        let roots = branches
            .get(&None)
            .filter(|roots| roots.len() == 1)
            .ok_or("registered edition graph has no single root")?;
        let mut pending = vec![(roots[0], 0usize)];
        while let Some((node, depth)) = pending.pop() {
            let association = match records.get(node.snapshot.as_str()).copied().unwrap_or(0) {
                0 => HistoryAssociation::NotListed,
                1 => HistoryAssociation::Listed,
                _ => HistoryAssociation::Ambiguous,
            };
            seen.nodes.push(RegisteredEditionNode {
                id: node.id.clone(),
                parent: node.parent.clone(),
                depth,
                kind: node.kind,
                manifest_bound: node.manifest_blake3.is_some(),
                history_snapshot: matches!(association, HistoryAssociation::Listed)
                    .then(|| node.snapshot.clone()),
                history_record: association,
            });
            if let Some(children) = branches.get(&Some(node.id.as_str())) {
                pending.extend(children.iter().rev().map(|child| (*child, depth + 1)));
            }
        }
        if seen.nodes.len() != count {
            return Err("registered edition graph is not connected".into());
        }
        Ok(seen)
    }
}
