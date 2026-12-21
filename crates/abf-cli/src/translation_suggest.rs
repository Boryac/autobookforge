//! Author-selected reference snapshots only. No submission, writeback or API calls.
use abf_project::translation::{
    suggest_exact_translation_reuse, TranslationMemory, TranslationReuseQueryFile,
    MAX_REUSE_SNAPSHOT_BYTES, TRANSLATION_MEMORY_FILE,
};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

pub(super) fn local_scope(path: &Path) -> super::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(absolute.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("translation reuse reads local drive files only".into());
    }
    Ok(absolute)
}

fn local_input(path: &Path) -> super::Result<PathBuf> {
    let selected = super::exchange_input(&local_scope(path)?)?;
    #[cfg(windows)]
    if !matches!(selected.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("translation reuse refuses a network-resolved file".into());
    }
    Ok(selected)
}

pub(super) fn run(project: &Path, query: &Path, references: &[PathBuf], out: &str) -> super::Result<()> {
    if references.is_empty() || references.len() > 8 {
        return Err("select one to eight trusted local translation memory snapshots".into());
    }
    let output = super::output_name(project, out)?;
    match std::fs::symlink_metadata(&output) {
        Ok(_) => return Err("suggestion output already exists; refusing overwrite".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let query: TranslationReuseQueryFile =
        serde_json::from_slice(&super::read_bounded(&local_input(query)?, 128 * 1024)?)?;
    if query.schema_version != 1 || query.queries.is_empty() || query.queries.len() > 256 {
        return Err("invalid translation reuse query version or size".into());
    }
    let current = local_input(&project.join(TRANSLATION_MEMORY_FILE))?;
    let bytes = super::read_bounded(&current, MAX_REUSE_SNAPSHOT_BYTES as u64)?;
    let current_memory = TranslationMemory::from_reuse_snapshot(&bytes)?;
    let mut selected_paths = BTreeSet::from([current]);
    let mut selected_digests = BTreeSet::from([abf_ir::content_fingerprint(&bytes)]);
    let mut memories = Vec::with_capacity(references.len());
    for path in references {
        let path = local_input(path)?;
        if !selected_paths.insert(path.clone()) {
            return Err("duplicate reference path or current memory selected as reference".into());
        }
        let bytes = super::read_bounded(&path, MAX_REUSE_SNAPSHOT_BYTES as u64)?;
        if !selected_digests.insert(abf_ir::content_fingerprint(&bytes)) {
            return Err("duplicate reference snapshot or copy of current memory".into());
        }
        memories.push(TranslationMemory::from_reuse_snapshot(&bytes)?);
    }
    let explicit_refs = memories.iter().collect::<Vec<_>>();
    let rows = suggest_exact_translation_reuse(&current_memory, &explicit_refs, &query.queries)?;
    let report = serde_json::to_vec_pretty(&serde_json::json!({
        "schema_version":1, "kind":"translation_reuse_suggestions", "source_memories":memories.len(),
        "status":"review_only", "applied":false, "publication_approved":false, "rows":&rows,
    }))?;
    super::write_exchange_file(&output, &report)?;
    println!("{}", serde_json::json!({"output":output, "rows":rows.len(), "applied":false}));
    Ok(())
}
