//! Read-only cross-project evidence for explicitly selected local raster assets.
use std::{collections::{BTreeMap,BTreeSet}, path::PathBuf};
use abf_assets::packages::{PackageFileKind, RightsContext};
use abf_pipeline::batch_release::read_review_round_file;
use serde_json::{Value,json};

use crate::authoring_io::{self as local, Result};

const MAX_EACH_RASTER: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_RASTER: u64 = 64 * 1024 * 1024;
const MAX_RECEIPT: u64 = 256 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Existing package-credits local selection JSON; relative package folders only.
    #[arg(long)] selection: PathBuf,
    /// Explicitly apply the existing non-commercial attribution policy.
    #[arg(long)] noncommercial: bool,
    /// Show exact identical selected rasters, keeping differing attribution visible; never merges assets.
    #[arg(long)] review_duplicates: bool,
    /// Retained exact local evidence from another project.
    #[arg(long, requires = "expect_blake3")] expect_receipt: Option<PathBuf>,
    /// Exact separately retained digest of the handoff receipt bytes, not an authorization.
    #[arg(long, requires = "expect_receipt")] expect_blake3: Option<String>,
}

fn duplicate_review(rows: &[Value]) -> Value {
    let mut by_payload = BTreeMap::<(&str, u64), Vec<&Value>>::new();
    for row in rows {
        // Only actual in-process verified rows may be supplied, never receipt input.
        if let (Some(hash), Some(bytes)) = (row["payload_blake3"].as_str(), row["bytes"].as_u64()) {
            by_payload.entry((hash,bytes)).or_default().push(row);
        }
    }
    let mut groups = Vec::new();
    for ((digest,bytes), items) in by_payload.into_iter().filter(|(_,items)| items.len()>1) {
        let credit_keys = items.iter().filter_map(|item| item["attribution_blake3"].as_str()).collect::<BTreeSet<_>>();
        let members = items.iter().map(|item| json!({
            "package":item["package"], "version":item["version"], "file":item["file"],
            "license":item["license"], "attribution_blake3":item["attribution_blake3"],
        })).collect::<Vec<_>>();
        groups.push(json!({"payload_blake3":digest,"bytes":bytes,"members":members,
            "declared_attribution_matches":credit_keys.len()==1}));
    }
    let groups_with_distinct_attribution = groups.iter().filter(|group| group["declared_attribution_matches"]==false).count();
    json!({"groups":groups,"groups_with_distinct_attribution":groups_with_distinct_attribution,
        "scope":"Exact bytes of the selected local raster files only. Different declared attribution remains distinct; no visual similarity or rights judgment."})
}

pub(crate) fn run(args: Args) -> Result<()> {
    let previous = if let (Some(path),Some(expected)) = (&args.expect_receipt,&args.expect_blake3) {
        let bytes = read_review_round_file(path,MAX_RECEIPT)?;
        if abf_ir::content_fingerprint(&bytes)!=*expected {
            return Err("retained asset evidence digest does not match; select the original receipt".into());
        }
        let document: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid retained asset evidence JSON")?;
        if document["schema_version"]!=1 || document["operation"]!="local_raster_reuse_evidence" {
            return Err("unsupported retained asset evidence schema".into());
        }
        let evidence = document["evidence"].clone();
        local::object(&evidence,&["commercial_policy","assets"])?;
        let rows=evidence["assets"].as_array().filter(|rows| !rows.is_empty() && rows.len()<=64)
            .ok_or("retained asset evidence has an invalid selection count")?;
        if !evidence["commercial_policy"].is_boolean() { return Err("missing retained license context".into()); }
        for row in rows {
            local::object(row,&["package","version","file","media_type","bytes","payload_blake3","license","attribution_blake3"])?;
        }
        Some(evidence)
    } else { None };

    let (library,selected) = crate::package_credits::load_selection(&args.selection,true)
        .map_err(|_| "could not read the bounded local package selection or its declared manifests")?;
    let context=if args.noncommercial { RightsContext::NonCommercial } else { RightsContext::Commercial };
    let credits=library.credits(selected, context)
        .map_err(|_| "selected assets do not meet local package/attribution rules for this use")?;
    let mut remaining=MAX_TOTAL_RASTER;
    let mut rows=Vec::with_capacity(credits.len());
    for credit in credits {
        let declared=library.manifest(&credit.key.package).and_then(|m| m.files.iter().find(|item| item.id==credit.key.file))
            .ok_or("selected package asset is not declared")?;
        if declared.kind!=PackageFileKind::Image { return Err("reuse evidence currently supports selected PNG and JPEG images only".into()); }
        let raster=library.resolve_file(&credit.key).map_err(|_| "selected raster no longer resolves inside its local package")?;
        let ext=raster.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let media_type=match ext.as_str() {"png"=>"image/png","jpg"|"jpeg"=>"image/jpeg",
            _=>return Err("reuse evidence currently supports selected PNG and JPEG images only".into())};
        let bytes=read_review_round_file(&raster,remaining.min(MAX_EACH_RASTER))
            .map_err(|_| "selected local raster is unreadable, outside scope, or exceeds the per-file or total byte limit")?;
        remaining=remaining.checked_sub(bytes.len() as u64).ok_or("selected rasters exceed the aggregate byte limit")?;
        if !abf_ingest::epub::recognize_raster_envelope(media_type,&bytes) {
            return Err("selected raster does not match its declared PNG/JPEG envelope".into());
        }
        let attribution=serde_json::to_vec(&json!({
            "title":credit.title,"creator":credit.creator,"source":credit.source,
            "license":credit.license.identifier(),"notice":credit.notice_text,
        }))?;
        rows.push(json!({"package":credit.key.package.id,"version":credit.key.package.version,"file":credit.key.file,
            "media_type":media_type,"bytes":bytes.len(),"payload_blake3":abf_ir::content_fingerprint(&bytes),
            "license":credit.license.identifier(),"attribution_blake3":abf_ir::content_fingerprint(&attribution)}));
    }
    let duplicates=args.review_duplicates.then(|| duplicate_review(&rows));
    let evidence=json!({"commercial_policy":!args.noncommercial,"assets":rows});
    let comparison=previous.as_ref().map(|old| {
        let identity=|scope: &Value| -> Vec<Value> { scope["assets"].as_array().into_iter().flatten()
            .map(|r| json!([r["package"],r["version"],r["file"]])).collect() };
        let parts=|scope: &Value, key: &str| -> Vec<Value> { scope["assets"].as_array().into_iter().flatten()
            .map(|r| r[key].clone()).collect() };
        let same_selection=identity(old)==identity(&evidence);
        json!({"matches":old==&evidence,
            "selection_matches":same_selection,
            "payloads_match":same_selection && parts(old,"payload_blake3")==parts(&evidence,"payload_blake3"),
            "attribution_matches":same_selection && parts(old,"attribution_blake3")==parts(&evidence,"attribution_blake3"),
            "commercial_policy_matches":old["commercial_policy"]==evidence["commercial_policy"]})
    });
    let matched=comparison.as_ref().is_none_or(|row| row["matches"]==true);
    let mut report=json!({
        "schema_version":1,"operation":"local_raster_reuse_evidence","read_only":true,
        "raster_check":"bounded_png_jpeg_container_envelope_only",
        "ownership_or_license_verified":false,"publication_approved":false,
        "evidence":evidence,"comparison":comparison,
    });
    if let Some(duplicates) = duplicates { report["duplicate_review"] = duplicates; }
    println!("{}",serde_json::to_string_pretty(&report)?);
    if !matched { return Err("selected local raster evidence differs from the retained cross-project receipt".into()); }
    Ok(())
}
