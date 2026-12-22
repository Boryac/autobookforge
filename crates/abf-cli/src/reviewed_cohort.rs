//! Explicit reviewed batch, independent of broad discovery or failed-only replay.
use std::collections::{BTreeMap, BTreeSet};

use abf_pipeline::batch_release::{self, ExpectedInputDigest, PreparedBatchContent};
use serde_json::{json, Value};

use super::{approved_retry_root, select_project, valid_project_id, Args};
use crate::authoring_io::{self as io, Result};

const MAX_PROJECTS: usize = 8;
const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;

fn safe_id(id: &str) -> bool {
    id != "." && !id.contains('=') && valid_project_id(id) && io::safe_part(id)
}

pub(super) fn run(args: Args) -> Result<bool> {
    let [root] = args.inputs.as_slice() else { return Err("reviewed cohort requires one explicit local root".into()); };
    if !(1..=MAX_PROJECTS).contains(&args.review_project.len()) {
        return Err("reviewed cohort requires one to eight explicit project IDs".into());
    }
    let mut selected: BTreeSet<&str> = BTreeSet::new();
    for id in &args.review_project {
        if !safe_id(id) || !selected.insert(id) {
            return Err("invalid or duplicate reviewed project ID".into());
        }
    }
    let mut expected: BTreeMap<&str, ExpectedInputDigest> = BTreeMap::new();
    if !args.dry_run {
        for item in &args.review_input {
            let (id, hash) = item.split_once('=').ok_or("expected --review-input PROJECT_ID=BLAKE3")?;
            if !selected.contains(id) || expected.insert(id, hash.parse()?).is_some() {
                return Err("unselected or duplicate reviewed input digest".into());
            }
        }
        if expected.len() != selected.len() {
            return Err("building requires one exact --review-input for each selected project; start with --dry-run".into());
        }
    }
    let root = approved_retry_root(root).map_err(|_| "choose an ordinary local Windows review root")?;
    let mut rows = Vec::<Value>::new();
    let mut captured = Vec::<(&str, PreparedBatchContent)>::new();
    let mut total = 0usize;
    let mut all_ready = true;
    for id in selected {
        let path = select_project(&root, id).map_err(|_| format!("selected project {id:?} is not an eligible direct local project"))?;
        let prepared = match batch_release::prepare_bookfile_with_remaining_input(&path, MAX_INPUT_BYTES - total) {
            Ok(prepared) => prepared,
            Err(batch_release::BatchContentError::CohortInputLimit) => {
                return Err("reviewed cohort exceeds 32 MiB of raw source input; split it into smaller explicit cohorts".into());
            }
            Err(_) if args.dry_run => {
                all_ready = false;
                rows.push(json!({"project_id":id,"outcome":"failed","reason":"input_capture_failed"}));
                continue;
            }
            Err(_) => return Err(format!("selected project {id:?} could not be captured; no builds started").into()),
        };
        let (hash, bytes) = prepared.retry_observation();
        total = total.checked_add(bytes).filter(|sum| *sum <= MAX_INPUT_BYTES)
            .ok_or("reviewed cohort exceeds 32 MiB of total captured input; split it into smaller explicit cohorts")?;
        if args.dry_run {
            let current: ExpectedInputDigest = hash.parse()?;
            let ready = prepared.verify_expected_inputs(&current).is_ok();
            all_ready &= ready;
            rows.push(json!({"project_id":id,"outcome":if ready {"ready"} else {"failed"},
                "inputs_blake3":hash,"input_bytes":bytes,"content_gate":prepared.review()}));
        } else {
            let retained = expected.get(id).ok_or("missing reviewed input digest")?;
            prepared.verify_expected_inputs(retained).map_err(|error|
                format!("selected project {id:?}: {error}; no builds started, review a fresh dry-run"))?;
            captured.push((id, prepared));
        }
    }

    // Every selected project was captured and verified before the first output.
    // Rendering/commit failures afterward are per-project, not a transaction.
    for (id, candidate) in captured {
        let observed = candidate.retry_observation().0.to_owned();
        match candidate.build_with_expected_inputs(expected.get(id).ok_or("missing reviewed input digest")?) {
            Ok(built) => rows.push(json!({"project_id":id,"outcome":"built","inputs_blake3":observed,
                "run_id":built.seal.receipt.run_id,"receipt_blake3":built.seal.receipt_blake3})),
            Err(_) => {
                all_ready = false;
                rows.push(json!({"project_id":id,"outcome":"failed","inputs_blake3":observed,"reason":"build_or_commit_failed"}));
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&json!({
        "schema_version":1,"kind":"reviewed_batch_cohort","dry_run":args.dry_run,
        "input_bytes":total,"input_bindings_verified_before_build":!args.dry_run,
        "transactional":false,"publication_approved":false,"jobs":rows
    }))?);
    Ok(all_ready)
}
