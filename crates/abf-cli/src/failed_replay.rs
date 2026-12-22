//! Offline failed-only replay of an explicitly chosen local content-gate report.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use abf_ir::content_fingerprint;
use abf_project::batch_report::{parse_retry_controls, MAX_RETRY_REPORT_BYTES};
use abf_pipeline::batch_release::{self, ExpectedInputDigest, PreparedBatchContent};
use serde_json::{Value, json};

use super::{Args, approved_retry_root, select_project, valid_project_id};
use crate::authoring_io::{self as io, Result};

const MAX_PREVIOUS_JOBS: usize = 64;
const MAX_REPLAY_JOBS: usize = 16;
const MAX_REPLAY_SOURCE_BYTES: usize = 32 * 1024 * 1024;

pub(super) fn root_identity(root: &Path) -> String {
    let mut bound = b"abf-offline-retry-root-v1\0".to_vec();
    bound.extend_from_slice(root.as_os_str().as_encoded_bytes());
    content_fingerprint(&bound)
}

fn safe_id(id: &str) -> bool {
    valid_project_id(id) && (id == "." || io::safe_part(id))
}

fn failed_ids(bytes: &[u8], root: &str) -> Result<BTreeSet<String>> {
    let prior = parse_retry_controls(bytes)?;
    let jobs = &prior.jobs;
    let listed = &prior.retry_projects;
    let dry_run = prior.dry_run;
    let replay_report = match prior.operation.as_deref() {
        None => false,
        Some("failed_batch_replay") => {
            let parent = prior.prior_report_blake3.as_ref().and_then(Value::as_str)
                .ok_or("chained replay report is missing its prior exact digest")?;
            let _: ExpectedInputDigest = parent.parse().map_err(|_| "invalid prior exact digest in chained replay report")?;
            if prior.build_review_required.as_ref().and_then(Value::as_bool) != Some(dry_run) {
                return Err("invalid build review state in chained replay report".into());
            }
            true
        }
        _ => return Err("unknown offline retry report operation".into()),
    };
    let max_jobs = if replay_report { MAX_REPLAY_JOBS } else { MAX_PREVIOUS_JOBS };
    if prior.schema_version != 1 || !prior.content_gate || prior.publication_approved
        || jobs.is_empty() || jobs.len() > max_jobs || listed.len() > max_jobs
    {
        return Err("expected a bounded version-1 offline content-gate batch report".into());
    }
    if prior.retry_root_blake3 != root {
        return Err("retry report is not bound to this exact local root; regenerate its single-root content-gate JSON".into());
    }
    let mut folded_names = BTreeSet::new();
    let mut observed = BTreeSet::new();
    for job in jobs {
        let outcome = job.outcome.as_str();
        if !matches!(outcome, "ready" | "built" | "failed")
            || (dry_run && outcome == "built")
            || (replay_report && !dry_run && outcome == "ready")
        {
            return Err("invalid outcome in prior batch report".into());
        }
        let id = match &job.project_id {
            Value::Null if !replay_report => continue,
            Value::String(id) => id.as_str(),
            _ => return Err("prior project identity must be a string or null".into()),
        };
        if !safe_id(id) || !folded_names.insert(id.to_lowercase()) {
            return Err("unsafe, ambiguous, or duplicate prior project identity".into());
        }
        if outcome == "failed" {
            observed.insert(id.to_owned());
        }
    }
    let mut declared = BTreeSet::new();
    for id in listed {
        if !safe_id(id) || !declared.insert(id.clone()) {
            return Err("unsafe or duplicate failed retry identity".into());
        }
    }
    if declared != observed {
        return Err("retry_projects must exactly match the prior report's failed project rows".into());
    }
    Ok(observed)
}

fn selected_ids(failed: BTreeSet<String>, requested: Vec<String>) -> Result<BTreeSet<String>> {
    let selected = if requested.is_empty() { failed } else {
        let mut selected = BTreeSet::new();
        for id in requested {
            if !failed.contains(&id) || !selected.insert(id) {
                return Err("each --retry-project must name one distinct exact previously failed project ID".into());
            }
        }
        selected
    };
    if selected.is_empty() || selected.len() > MAX_REPLAY_JOBS {
        return Err("select one to sixteen actual failed projects; use --retry-project to bound a larger report".into());
    }
    Ok(selected)
}

fn approved_inputs(
    selected: &BTreeSet<String>, values: Vec<String>, dry_run: bool,
) -> Result<BTreeMap<String, ExpectedInputDigest>> {
    if dry_run { return Ok(BTreeMap::new()); }
    let mut inputs = BTreeMap::new();
    for value in values {
        let (id, digest) = value.rsplit_once('=').ok_or("use --retry-input PROJECT_ID=BLAKE3")?;
        if !selected.contains(id) || inputs.insert(id.to_owned(), digest.parse()?).is_some() {
            return Err("each --retry-input must bind one exact selected failed ID, once".into());
        }
    }
    if inputs.len() != selected.len() {
        return Err("building requires a fresh --retry-input ID=BLAKE3 for every selected failed ID; run the failed-only dry-run first".into());
    }
    Ok(inputs)
}

pub(super) fn run(args: Args) -> Result<bool> {
    let [root] = args.inputs.as_slice() else {
        return Err("failed-only replay requires exactly one explicit local project root".into());
    };
    let root = approved_retry_root(root)?;
    let root_hash = root_identity(&root);
    let prior_path = args.retry_report.as_deref().ok_or("missing explicit prior retry report")?;
    let retained = args.retry_report_blake3.as_deref().ok_or("missing retained report BLAKE3")?;
    let _: ExpectedInputDigest = retained.parse().map_err(|_| "report BLAKE3 must be exactly 64 lowercase hex digits")?;
    let local = batch_release::check_local_selection(prior_path)?;
    let source = io::input(&local)?;
    let bytes = io::bounded(&source, MAX_RETRY_REPORT_BYTES)?;
    if content_fingerprint(&bytes) != retained {
        return Err("prior retry report BLAKE3 mismatch; choose the exact reviewed report".into());
    }
    let selected = selected_ids(failed_ids(&bytes, &root_hash)?, args.retry_project)?;
    let expected = approved_inputs(&selected, args.retry_input, args.dry_run)?;
    let resolved = selected.into_iter().map(|id| {
        let path = select_project(&root, &id);
        if !args.dry_run {
            if let Err(error) = &path {
                return Err(format!("selected failed project {id:?} is no longer an eligible exact local project: {error}"));
            }
        }
        Ok((id, path))
    }).collect::<std::result::Result<Vec<_>, _>>()?;

    let mut rows: Vec<Value> = Vec::new();
    let mut prepared: Vec<(String, PreparedBatchContent)> = Vec::new();
    let mut source_bytes: usize = 0;
    let mut all_ready = true;
    for (id, path) in resolved {
        let path = match path {
            Ok(path) => path,
            Err(_) => {
                // In preview, keep this exact selected ID eligible for a later retry.
                // Actual builds returned above before any capture if any selection failed.
                all_ready = false;
                rows.push(json!({"project_id":id,"outcome":"failed","reason":"project_resolution_failed",
                    "inputs_blake3":null,"attempt_receipt":null,"artifacts":[]}));
                continue;
            }
        };
        match batch_release::prepare_bookfile_with_remaining_input(&path, MAX_REPLAY_SOURCE_BYTES - source_bytes) {
            Err(batch_release::BatchContentError::CohortInputLimit) => {
                return Err("failed replay exceeds 32 MiB of raw source input; use --retry-project to split the failed set".into());
            }
            Ok(candidate) => {
                let (observed, bytes) = candidate.retry_observation();
                source_bytes = source_bytes.checked_add(bytes).ok_or("retry input byte count overflow")?;
                if source_bytes > MAX_REPLAY_SOURCE_BYTES {
                    return Err("failed replay exceeds 32 MiB of input; use --retry-project to split the failed set".into());
                }
                if args.dry_run {
                    let retained: ExpectedInputDigest = observed.parse()?;
                    let ready = candidate.verify_expected_inputs(&retained).is_ok();
                    all_ready &= ready;
                    rows.push(json!({"project_id": id, "outcome": if ready { "ready" } else { "failed" },
                        "inputs_blake3": observed, "content_gate": candidate.review(),
                        "attempt_receipt": null, "artifacts": []}));
                } else {
                    let approved = expected.get(&id).ok_or("missing selected failed input binding")?;
                    candidate.verify_expected_inputs(approved).map_err(|error|
                        format!("failed project {id:?}: {error}; rerun the failed-only dry-run and review fresh inputs before building"))?;
                    prepared.push((id, candidate));
                }
            }
            Err(error) if args.dry_run => {
                all_ready = false;
                rows.push(json!({"project_id": id, "outcome":"failed", "message":error.to_string(),
                    "inputs_blake3":null,"attempt_receipt":null,"artifacts":[]}));
            }
            Err(error) => return Err(format!("failed project {id:?} could not be prepared: {error}; no replay started").into()),
        }
    }

    // All chosen identities, aggregate limits, and owned snapshots verify before any build.
    // Later rendering errors are reported per project; existing attempts are never overwritten.
    for (id, candidate) in prepared {
        let approved = expected.get(&id).ok_or("missing selected failed input binding")?;
        let input_digest = candidate.retry_observation().0.to_owned();
        match candidate.build_with_expected_inputs(approved) {
            Ok(build) => rows.push(json!({"project_id":id,"outcome":"built","inputs_blake3":input_digest,
                "attempt_receipt":build.seal,"artifacts":build.report.epub.into_iter().collect::<Vec<_>>()})),
            Err(error) => {
                all_ready = false;
                rows.push(json!({"project_id":id,"outcome":"failed","inputs_blake3":input_digest,
                    "message":error.to_string(),"attempt_receipt":null,"artifacts":[]}));
            }
        }
    }
    // A replay report is an exact receipt for just this invocation, not a
    // queue of omitted or already successful jobs and not a build approval.
    let retry_projects: Vec<&str> = rows.iter()
        .filter(|row| row.get("outcome").and_then(Value::as_str) == Some("failed"))
        .filter_map(|row| row.get("project_id").and_then(Value::as_str))
        .collect();
    let mut report = json!({
        "schema_version": 1, "operation": "failed_batch_replay", "dry_run": args.dry_run,
        "content_gate": true, "publication_approved": false, "prior_report_blake3": retained,
        "retry_root_blake3": root_hash, "retry_projects": retry_projects,
        "jobs": rows, "build_review_required": args.dry_run,
    });
    if args.dry_run && rows.iter().any(|row| row.get("outcome").and_then(Value::as_str) == Some("ready")) {
        report["build_review_guidance"] = json!(concat!(
            "To build ready rows, reuse the exact prior report supplied to this preview ",
            "with its prior_report_blake3, select each ready ID with --retry-project, ",
            "and pass its freshly reviewed inputs_blake3 as --retry-input ID=BLAKE3. ",
            "This preview report can be used only for its rows that are still failed."
        ));
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(all_ready)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prior_failed_membership_is_exact_and_never_reads_report_paths() {
        let root = "root";
        let mut report = json!({"schema_version":1,"dry_run":false,"content_gate":true,"publication_approved":false,
          "retry_root_blake3":root,"retry_projects":["B"],
          "jobs":[{"project_id":"A","outcome":"built","input":"//outside/never-read","artifacts":["ignored"]},
                  {"project_id":"B","outcome":"failed","bookfile":"../../ignored"},
                  {"project_id":null,"outcome":"failed"}]});
        let read = |value:&Value| failed_ids(&serde_json::to_vec(value).unwrap(), root);
        assert_eq!(read(&report).unwrap(), BTreeSet::from(["B".into()]));
        report["retry_projects"] = json!(["B","A"]);
        assert!(read(&report).is_err());
        report["retry_projects"] = json!(["B"]);
        report["jobs"][1]["project_id"] = json!("b");
        assert!(read(&report).is_err());
        report["jobs"][1]["project_id"] = json!("..\\outside");
        assert!(read(&report).is_err());
        report["jobs"][1]["project_id"] = json!("B");
        report["retry_root_blake3"] = json!("other");
        assert!(read(&report).is_err());
    }

    #[test]
    fn chained_report_header_cannot_invent_source_approval_or_failed_membership() {
        let mut report = json!({
            "schema_version": 1, "operation": "failed_batch_replay", "dry_run": true,
            "content_gate": true, "publication_approved": false, "build_review_required": true,
            "retry_root_blake3": "root", "prior_report_blake3": "a".repeat(64),
            "jobs": [
                {"project_id": "B", "outcome": "ready"},
                {"project_id": "C", "outcome": "failed"}
            ],
            "retry_projects": ["C"],
        });
        let read = |value: &Value| failed_ids(&serde_json::to_vec(value).unwrap(), "root");
        assert_eq!(read(&report).unwrap(), BTreeSet::from(["C".into()]));
        for (name, bad) in [
            ("operation", json!("other")),
            ("prior_report_blake3", json!("not a digest")),
            ("build_review_required", json!(false)),
            ("publication_approved", json!(true)),
            ("retry_projects", json!(["B", "C"])),
        ] {
            let original = std::mem::replace(&mut report[name], bad);
            assert!(read(&report).is_err(), "invalid {name}");
            report[name] = original;
        }
        report["jobs"][1]["project_id"] = Value::Null;
        assert!(read(&report).is_err());
    }

}
