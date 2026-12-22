//! Verify only a locally declared, exact manuscript ancestry.
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};

use abf_ir::content_fingerprint;
use serde::{Deserialize, Serialize};

use crate::starter::{portable_segment, redirected, verify_ordinary_project_file};

pub const LINEAGE_FILE: &str = "Lineage.toml";
pub const LINEAGE_SCHEMA: &str = "autobookforge.edition-lineage.v1";
const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_SOURCE: u64 = 8 * 1024 * 1024;
const MAX_EDITIONS: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum LineageError {
    #[error("lineage schema, ID, selected edition, or raw digest is invalid")]
    InvalidIdentity,
    #[error("lineage file is not valid UTF-8 TOML or has unknown fields")]
    InvalidManifest,
    #[error("lineage or manuscript is not an ordinary bounded local file")]
    InvalidFile,
    #[error("lineage bytes do not match the independently supplied BLAKE3")]
    StaleManifest,
    #[error("edition IDs and relative manuscript paths must be bounded and distinct")]
    InvalidEditions,
    #[error("each declared edge must bind its parent ID and exact digest, and all editions must reach one root")]
    InvalidGraph,
    #[error("the selected edition is absent from the pinned lineage")]
    UnknownEdition,
    #[error("a manuscript in the selected ancestry does not match its raw BLAKE3")]
    StaleAncestor,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    work_id: String,
    editions: Vec<Edition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edition {
    id: String,
    source: String,
    source_blake3: String,
    parent_id: Option<String>,
    parent_source_blake3: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VerifiedEdition {
    pub id: String,
    pub source_blake3: String,
    pub source_bytes: u64,
    pub parent_id: Option<String>,
    pub parent_source_blake3: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VerifiedLineage {
    pub review_scope: &'static str,
    pub work_id: String,
    pub manifest_blake3: String,
    pub selected_edition: String,
    pub declared_edition_count: usize,
    pub unverified_branch_edition_count: usize,
    pub root_to_selected: Vec<VerifiedEdition>,
    pub publication_approved: bool,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_digest(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
}

fn valid_source(source: &str) -> bool {
    source.len() <= 1024
        && source.split('/').all(portable_segment)
        && Path::new(source)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["txt", "text", "md", "markdown"]
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
}

fn open_bounded(root: &Path, name: &str, limit: u64) -> Result<(File, u64), LineageError> {
    verify_ordinary_project_file(root, name).map_err(|_| LineageError::InvalidFile)?;
    let file = File::open(root.join(name)).map_err(|_| LineageError::InvalidFile)?;
    let meta = file.metadata().map_err(|_| LineageError::InvalidFile)?;
    if !meta.is_file() || redirected(&meta) || meta.len() == 0 || meta.len() > limit {
        return Err(LineageError::InvalidFile);
    }
    Ok((file, meta.len()))
}

fn source_pin(root: &Path, edition: &Edition) -> Result<u64, LineageError> {
    let (file, expected_len) = open_bounded(root, &edition.source, MAX_SOURCE)?;
    let mut file = file.take(MAX_SOURCE + 1);
    let mut buffer = [0u8; 16384];
    let mut digest = blake3::Hasher::new();
    let mut read = 0u64;
    loop {
        let size = file
            .read(&mut buffer)
            .map_err(|_| LineageError::InvalidFile)?;
        if size == 0 {
            break;
        }
        read += size as u64;
        digest.update(&buffer[..size]);
    }
    if read != expected_len || digest.finalize().to_hex().as_str() != edition.source_blake3 {
        return Err(LineageError::StaleAncestor);
    }
    Ok(read)
}

fn graph(manifest: &Manifest) -> Result<HashMap<&str, &Edition>, LineageError> {
    if !(1..=MAX_EDITIONS).contains(&manifest.editions.len()) {
        return Err(LineageError::InvalidEditions);
    }
    let mut by_id = HashMap::new();
    let mut paths = HashSet::new();
    for edition in &manifest.editions {
        if !valid_id(&edition.id)
            || !valid_digest(&edition.source_blake3)
            || !valid_source(&edition.source)
            || by_id.insert(edition.id.as_str(), edition).is_some()
            || !paths.insert(edition.source.to_lowercase())
        {
            return Err(LineageError::InvalidEditions);
        }
    }
    let mut roots = 0;
    for edition in &manifest.editions {
        match (&edition.parent_id, &edition.parent_source_blake3) {
            (None, None) => roots += 1,
            (Some(parent), Some(hash))
                if parent != &edition.id
                    && by_id
                        .get(parent.as_str())
                        .is_some_and(|entry| entry.source_blake3 == *hash) => {}
            _ => return Err(LineageError::InvalidGraph),
        }
    }
    if roots != 1 {
        return Err(LineageError::InvalidGraph);
    }
    // A finite single-parent forest with exactly one root is a tree only if
    // every edition reaches that root. Walk with a hard bound to reject cycles.
    for edition in &manifest.editions {
        let mut current = edition;
        let mut count = 0;
        while let Some(parent) = current.parent_id.as_deref() {
            count += 1;
            if count >= manifest.editions.len() {
                return Err(LineageError::InvalidGraph);
            }
            current = by_id[parent];
        }
    }
    Ok(by_id)
}

/// No file is changed, no authorship or lineage beyond the pinned declaration
/// is inferred. Only selected ancestors' actual bytes are opened and verified.
pub fn verify_lineage(
    root: &Path,
    manifest_pin: &str,
    selected_id: &str,
) -> Result<VerifiedLineage, LineageError> {
    if !valid_digest(manifest_pin) || !valid_id(selected_id) {
        return Err(LineageError::InvalidIdentity);
    }
    let (file, len) = open_bounded(root, LINEAGE_FILE, MAX_MANIFEST)?;
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| LineageError::InvalidFile)?;
    if bytes.len() != len as usize || content_fingerprint(&bytes) != manifest_pin {
        return Err(LineageError::StaleManifest);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| LineageError::InvalidManifest)?;
    let manifest: Manifest = toml::from_str(text).map_err(|_| LineageError::InvalidManifest)?;
    if manifest.schema != LINEAGE_SCHEMA || !valid_id(&manifest.work_id) {
        return Err(LineageError::InvalidIdentity);
    }
    let by_id = graph(&manifest)?;
    let mut current = *by_id.get(selected_id).ok_or(LineageError::UnknownEdition)?;
    let mut ancestry = Vec::new();
    loop {
        ancestry.push(current);
        let Some(parent) = current.parent_id.as_deref() else {
            break;
        };
        current = by_id[parent];
    }
    let count = manifest.editions.len();
    let mut verified = Vec::with_capacity(ancestry.len());
    for edition in ancestry.into_iter().rev() {
        let source_bytes = source_pin(root, edition)?;
        verified.push(VerifiedEdition {
            id: edition.id.clone(),
            source_blake3: edition.source_blake3.clone(),
            source_bytes,
            parent_id: edition.parent_id.clone(),
            parent_source_blake3: edition.parent_source_blake3.clone(),
        });
    }
    Ok(VerifiedLineage {
        review_scope: "declared_selected_ancestry_only",
        work_id: manifest.work_id,
        manifest_blake3: manifest_pin.into(),
        selected_edition: selected_id.into(),
        declared_edition_count: count,
        unverified_branch_edition_count: count - verified.len(),
        root_to_selected: verified,
        publication_approved: false,
    })
}
