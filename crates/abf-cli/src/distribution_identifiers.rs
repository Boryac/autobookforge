use abf_project::distribution::{check_edition_identifiers, DistributionCatalog, PublicationFormat, IDENTIFIER_SNAPSHOT_LIMIT};
use serde_json::{Value, json};
use abf_project::{EditionLineage, DISTRIBUTION_CATALOG_FILE};
use std::path::{Path, PathBuf};

pub(super) fn local_path(path: &Path) -> super::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("identifier check requires ordinary local drive paths".into());
    }
    Ok(path)
}

fn snapshot(path: &Path) -> super::Result<Vec<u8>> {
    let selected = crate::authoring_io::input(&local_path(path)?)?;
    local_path(&selected)?;
    crate::authoring_io::bounded(&selected, IDENTIFIER_SNAPSHOT_LIMIT as u64)
}

pub(super) fn report(
    project: &Path, sku: &str, candidate: Option<&str>, lineage: Option<&Path>, epub: Option<&Path>,
) -> super::Result<Value> {
    let catalog = DistributionCatalog::from_identifier_snapshot(&snapshot(&project.join(DISTRIBUTION_CATALOG_FILE))?)?;
    let lineage = lineage.map(|p| -> super::Result<EditionLineage> {
        Ok(EditionLineage::from_identifier_snapshot(&snapshot(p)?)?)
    }).transpose()?;
    let recorded = check_edition_identifiers(&catalog, sku, lineage.as_ref(), candidate)?;
    let mut result = serde_json::to_value(&recorded)?;
    if let Some(epub) = epub {
        result["artifact_isbn"] = compare_epub(&catalog, sku, recorded.format, epub)?;
    }
    Ok(result)
}

fn compare_epub(catalog: &DistributionCatalog, sku: &str, format: PublicationFormat, path: &Path) -> super::Result<Value> {
    use abf_ingest::epub::{observe_epub_explicit_isbn, ObservedEpubField};
    use abf_project::distribution::CandidateIsbnCheck;
    if format != PublicationFormat::Epub {
        return Ok(json!({"status":"sku_format_mismatch","selected_artifact":"epub","artifact_read":false}));
    }
    if !path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("epub")) {
        return Err("identifier verification expects one explicit local .epub path".into());
    }
    let bytes = abf_pipeline::batch_release::read_review_round_file(path, 128 * 1024 * 1024)?;
    let observed = observe_epub_explicit_isbn(&bytes);
    let mut choice = match observed {
        Ok(ObservedEpubField::Unique(entered)) => match check_edition_identifiers(catalog, sku, None, Some(&entered))?.candidate {
            comparison @ CandidateIsbnCheck::Checked { .. } => serde_json::to_value(comparison)?,
            _ => json!({"status":"invalid_format_or_checksum"}),
        },
        Ok(ObservedEpubField::Missing) => json!({"status":"missing_explicit_isbn"}),
        Ok(ObservedEpubField::Ambiguous) => json!({"status":"ambiguous_explicit_isbn"}),
        Err(_) => json!({"status":"opf_observation_unavailable"}),
    };
    choice["artifact_read"] = json!(true);
    choice["basis"] = json!("direct_dc_identifier_urn_isbn");
    choice["epub_blake3"] = json!(abf_ir::content_fingerprint(&bytes));
    choice["epub_bytes"] = json!(bytes.len());
    Ok(choice)
}
