use std::path::{Component, Path};
use abf_project::translation::{
    export_reviewed_tmx, TmxSelection, TranslationMemory, MAX_REUSE_SNAPSHOT_BYTES, TRANSLATION_MEMORY_FILE,
};

pub(super) fn run(project: &Path, selection: &Path, name: &str) -> super::Result<()> {
    if !matches!(Path::new(name).components().collect::<Vec<_>>().as_slice(), [Component::Normal(_)])
        || name.starts_with(['.', ' '])
    {
        return Err("choose one fresh project-local .tmx filename".into());
    }
    let out = crate::authoring_io::out(&project.join(name), "tmx")?;
    let selection = super::exchange_input(&super::suggest::local_scope(selection)?)?;
    super::suggest::local_scope(&selection)?;
    let raw = super::read_bounded(&selection, 256 * 1024)?;
    let selection: TmxSelection = serde_json::from_slice(&raw)?;
    let memory = project.join(TRANSLATION_MEMORY_FILE);
    super::suggest::local_scope(&memory)?;
    let memory = super::exchange_input(&memory)?;
    super::suggest::local_scope(&memory)?;
    let memory = TranslationMemory::from_reuse_snapshot(&super::read_bounded(&memory, MAX_REUSE_SNAPSHOT_BYTES as u64)?)?;
    let tmx = export_reviewed_tmx(&memory, &selection)?;
    super::write_exchange_file(&out, tmx.xml.as_bytes())?;
    println!("{}", serde_json::json!({"output":out,"units":tmx.units,"format":"tmx-1.4-plaintext","publication_approved":false}));
    Ok(())
}

pub(super) fn inspect(project: &Path, input: &Path) -> super::Result<()> {
    use abf_ingest::tmx::{read_plain_tmx, MAX_TMX_BYTES};
    use abf_project::translation::TranslationStatus;
    let input = super::exchange_input(&super::suggest::local_scope(input)?)?;
    super::suggest::local_scope(&input)?;
    let raw = super::read_bounded(&input, MAX_TMX_BYTES as u64)?;
    let tmx = read_plain_tmx(&raw)?;
    let path = project.join(TRANSLATION_MEMORY_FILE);
    super::suggest::local_scope(&path)?;
    let path = super::exchange_input(&path)?;
    super::suggest::local_scope(&path)?;
    let memory = TranslationMemory::from_reuse_snapshot(&super::read_bounded(&path, MAX_REUSE_SNAPSHOT_BYTES as u64)?)?;
    let mut rows = Vec::new();
    for (index, unit) in tmx.units.iter().enumerate() {
        let calculated = abf_ir::content_fingerprint(unit.source.as_bytes());
        let status = if calculated != unit.digest {
            "source_digest_mismatch"
        } else {
            match memory.exact_source_matches(&unit.id, &tmx.source_language, unit.revision, &calculated)? {
                None => "unknown_unit",
                Some(false) => "stale_or_different_source",
                Some(true) => match memory.get(&unit.id, &tmx.target_language) {
                    Some(entry) if entry.status == TranslationStatus::Reviewed && entry.text == unit.target => "exact_local_reviewed_match",
                    Some(entry) if entry.status == TranslationStatus::Reviewed => "differs_from_local_reviewed",
                    _ => "requires_local_review",
                },
            }
        };
        // Only an ordinal, no untrusted ID, text, or filesystem paths in the receipt.
        rows.push(serde_json::json!({"unit":index + 1,"status":status}));
    }
    println!("{}", serde_json::json!({
        "schema_version":1,
        "format":"autobookforge-tmx-1.4-plaintext",
        "applied":false,
        "publication_approved":false,
        "units":rows,
    }));
    Ok(())
}

pub(super) fn prepare_return(project: &Path, input: &Path, handoff: &str, output: &str) -> super::Result<()> {
    use abf_ingest::tmx::{read_plain_tmx, MAX_TMX_BYTES};
    use abf_project::translation::{ExchangeEdit, ExchangeHandoff, ExchangeKey};
    let out = super::output_name(project, output)?;
    super::suggest::local_scope(&out)?;
    let original = super::output_name(project, handoff)?;
    super::suggest::local_scope(&original)?;
    let original = super::exchange_input(&original)?;
    super::suggest::local_scope(&original)?;
    let input = super::exchange_input(&super::suggest::local_scope(input)?)?;
    super::suggest::local_scope(&input)?;
    if input == original { return Err("TMX input and trusted original must be separate files".into()); }
    let original: ExchangeHandoff = serde_json::from_slice(&super::read_exchange_file(&original)?)?;
    let raw = super::read_bounded(&input, MAX_TMX_BYTES as u64)?;
    let tmx = read_plain_tmx(&raw)?;
    let path = project.join(TRANSLATION_MEMORY_FILE);
    super::suggest::local_scope(&path)?;
    let path = super::exchange_input(&path)?;
    super::suggest::local_scope(&path)?;
    let memory = TranslationMemory::from_reuse_snapshot(&super::read_bounded(&path, MAX_REUSE_SNAPSHOT_BYTES as u64)?)?;
    let mut edits = Vec::new();
    for (index, unit) in tmx.units.into_iter().enumerate() {
        let key = ExchangeKey { id: unit.id, target: tmx.target_language.clone() };
        let digest = abf_ir::content_fingerprint(unit.source.as_bytes());
        if digest != unit.digest || !original.matches_returned_source(&key, &tmx.source_language, unit.revision, &digest)? {
            return Err(format!("TMX unit {} does not match the trusted selected source", index + 1).into());
        }
        edits.push(ExchangeEdit { key, text: unit.target });
    }
    let count = edits.len();
    let returned = original.return_batch(edits);
    // Reuse authoritative selection, live source and target baselines. Do not expose record keys in errors.
    memory.preview_exchange_return(&original, &returned).map_err(|_| "trusted handoff no longer matches current translation state; regenerate the handoff or reconcile manually")?;
    super::write_exchange_file(&out, &serde_json::to_vec_pretty(&returned)?)?;
    println!("{}", serde_json::json!({"schema_version":1,"prepared_units":count,"applied":false,"publication_approved":false}));
    Ok(())
}
