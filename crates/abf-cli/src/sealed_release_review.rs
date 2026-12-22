//! Review an explicit local list of sealed EPUB handoffs, or recheck and hand off one named member.
use std::collections::BTreeSet;
use std::path::Path;

use abf_export::Channel;
use abf_ir::{Book, BookMeta, content_fingerprint};
use abf_pipeline::batch_release::{ExpectedInputDigest, VerifiedSealedEpub, read_sealed_epub_for_review};
use serde_json::{Value, json};

use crate::{authoring_io as io, batch::{approved_retry_root, select_project_directory, valid_project_id}};
use super::{check_sealed_metadata, sealed_channel_issues};

const SET_CAP: u64 = 256 * 1024 * 1024;
const META_KEYS: &[&str] = &["title", "author", "language", "description", "subtitle", "publisher", "isbn",
    "publish_date", "rights", "subject", "series_name", "series_index"];

struct Entry {
    project: String,
    run: String,
    seal: String,
    metadata: BookMeta,
}

fn read_plan(bytes: &[u8]) -> io::Result<Vec<Entry>> {
    let plan: Value = serde_json::from_slice(bytes)?;
    io::object(&plan, &["schema_version", "members"])?;
    if plan["schema_version"].as_u64() != Some(1) {
        return Err("expected release-review schema version 1".into());
    }
    let row = plan["members"].as_array().filter(|m| (2..=8).contains(&m.len()))
        .ok_or("release review requires two to eight explicitly selected project editions")?;
    let mut seen = BTreeSet::new();
    row.iter().map(|m| {
        io::object(m, &["project_id", "run_id", "receipt_blake3", "metadata"])?;
        let project = m["project_id"].as_str().filter(|id| *id != "." && valid_project_id(id) && io::safe_part(id))
            .ok_or("each release project must be an exact direct project ID")?;
        if !seen.insert(project.to_lowercase()) { return Err("duplicate or ambiguous release project ID".into()); }
        let run = m["run_id"].as_str().ok_or("each release item needs an exact sealed run ID")?;
        let seal = m["receipt_blake3"].as_str().ok_or("each release item needs a retained attempt receipt digest")?;
        let _: ExpectedInputDigest = seal.parse().map_err(|_| "retained receipt digest must be 64 lowercase hex digits")?;
        let metadata = m["metadata"].as_object().ok_or("each release item needs an explicit BookMeta object")?;
        if metadata.keys().any(|key| !META_KEYS.contains(&key.as_str())) {
            return Err("release BookMeta contains an unsupported field".into());
        }
        Ok(Entry { project: project.to_owned(), run: run.to_owned(), seal: seal.to_owned(),
            metadata: serde_json::from_value(m["metadata"].clone())? })
    }).collect()
}

fn inspect(root: &Path, entry: Entry, channel: Channel, remaining: &mut u64) -> Value {
    let checked = (|| -> io::Result<Value> {
        let project = select_project_directory(root, &entry.project)
            .map_err(|_| "selected direct project no longer resolves as the exact ordinary local directory")?;
        let metadata_bytes = serde_json::to_vec(&entry.metadata)?;
        let book = Book::new(entry.metadata);
        let warnings = sealed_channel_issues(&book, channel)?.len();
        // The receipt's verified length is reserved before reading, even if
        // this artifact later fails. The owned allocation drops on return.
        let verified = read_sealed_epub_for_review(&project, &entry.run, &entry.seal, remaining)?;
        let (title, language) = check_sealed_metadata(verified.bytes(), &book)?;
        let artifact = &verified.seal().receipt.artifact;
        Ok(json!({"outcome":"ready","project_id":entry.project,"run_id":entry.run,
            "receipt_blake3":entry.seal,"epub_blake3":artifact.blake3,"epub_bytes":artifact.bytes,
            "publisher_metadata_blake3":content_fingerprint(&metadata_bytes),
            "metadata_comparison":{"title":title,"language":language,"basis":"explicit_opf_dc_elements"},
            "nonblocking_channel_issues":warnings}))
    })();
    match checked {
        Ok(ready) => ready,
        Err(error) => json!({"outcome":"blocked","project_id":entry.project,"run_id":entry.run,
            "receipt_blake3":entry.seal,"message":error.to_string()}),
    }
}

/// Selection integrity only: this does not sign a release or attest that every member is ready.
fn integrity_binding(bytes: &[u8], root: &Path, channel: Channel) -> (String, String, String) {
    let mut root_identity = b"abf-sealed-release-review-root-v1\0".to_vec();
    root_identity.extend_from_slice(root.as_os_str().as_encoded_bytes());
    let plan = content_fingerprint(bytes);
    let root = content_fingerprint(&root_identity);
    let binding = content_fingerprint(format!("abf-sealed-release-handoff-v1\0{plan}\0{root}\0{}", channel.id()).as_bytes());
    (plan, root, binding)
}

pub(super) fn handoff(
    plan: &Path, root: &Path, channel: Channel, member: &str, expected_binding: &str, out: &Path,
) -> io::Result<()> {
    use abf_pipeline::batch_release::{check_local_selection, read_sealed_epub};
    if !channel.formats().contains(&"epub") { return Err("selected offline profile does not accept EPUB".into()); }
    let _: ExpectedInputDigest = expected_binding.parse().map_err(|_| "retained handoff binding must be 64 lowercase hex digits")?;
    let root = approved_retry_root(root)?;
    let bytes = VerifiedSealedEpub::read_handoff_metadata(plan)?;
    let (plan_digest, root_digest, binding) = integrity_binding(&bytes, &root, channel);
    if binding != expected_binding {
        return Err("release plan, root, or channel changed; run the read-only review again".into());
    }
    let entry = read_plan(&bytes)?.into_iter().find(|item| item.project == member)
        .ok_or("handoff member must be an exact case-sensitive ID present in the reviewed plan")?;
    let project = select_project_directory(&root, &entry.project)?;
    let book = Book::new(entry.metadata);
    let issues = sealed_channel_issues(&book, channel)?;
    let verified = read_sealed_epub(&project, &entry.run, &entry.seal)?;

    let output = check_local_selection(out)?;
    let name = output.file_name().ok_or("an explicit new destination leaf is required")?;
    let parent = approved_retry_root(output.parent().ok_or("an existing local destination parent is required")?)?;
    if parent.starts_with(&root) {
        return Err("choose a new destination outside the reviewed release root".into());
    }
    // The shared writer re-pins this ordinary parent and selected source guard.
    // Artifact, channel and metadata checks finish before it can create a directory.
    super::write_sealed_package(verified, &book, channel, &issues, &parent.join(name), true, Some(json!({
        "project_id":entry.project, "plan_blake3":plan_digest, "review_root_blake3":root_digest,
        "handoff_binding_blake3":binding,
    })))
}

pub(super) fn run(plan: &Path, root: &Path, channel: Channel) -> io::Result<()> {
    if !channel.formats().contains(&"epub") { return Err("selected offline profile does not accept EPUB".into()); }
    let root = approved_retry_root(root)?;
    let bytes = VerifiedSealedEpub::read_handoff_metadata(plan)?;
    let entries = read_plan(&bytes)?;
    let (plan_digest, root_digest, binding) = integrity_binding(&bytes, &root, channel);
    let mut remaining = SET_CAP;
    let rows = entries.into_iter().map(|item| inspect(&root, item, channel, &mut remaining)).collect::<Vec<_>>();
    let ready = rows.iter().all(|row| row["outcome"] == "ready");
    let receipt = json!({
        "schema_version":1, "operation":"sealed_epub_handoff_preflight", "read_only":true,
        "channel":channel.id(), "ready":ready, "publication_approved":false,
        "plan_blake3":plan_digest, "review_root_blake3":root_digest, "handoff_binding_blake3":binding,
        "budget_reserved_bytes":SET_CAP - remaining, "members":rows,
    });
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    if ready { Ok(()) } else { Err("release-set EPUB review has blocked entries; no handoff was written".into()) }
}
