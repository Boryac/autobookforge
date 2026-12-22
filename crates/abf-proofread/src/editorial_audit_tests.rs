use super::*;
use crate::EditorialError;
use abf_ir::AuthorSource;
use serde_json::json;

const SAMPLE: &str = "模拟稿秘密段：迫不急待地出发了。。";

fn anchor() -> AuditAnchor {
    AuditAnchor::new("chapter-01", Some("block-07".into())).unwrap()
}

struct Scratch {
    base: PathBuf,
    path: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let base = std::env::current_dir().unwrap().canonicalize().unwrap();
        let path = base.join(format!(
            ".abf-editorial-test-{}-{}",
            std::process::id(),
            STAGE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { base, path }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Ok(resolved) = self.path.canonicalize() {
            if resolved.parent() == Some(self.base.as_path())
                && resolved
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(".abf-editorial-test-"))
            {
                let _ = fs::remove_dir_all(&resolved);
            }
        }
    }
}

fn fill_history() -> AuditCheckpoint {
    let source = AuthorSource::new(SAMPLE);
    let scope = source.full_span();
    let mut session = EditorialSession::new(source, scope).unwrap();
    let preview = session.preview(scope).unwrap();
    let selected = preview.patches.iter().map(|p| p.id).collect::<Vec<_>>();
    assert!(!selected.is_empty());
    session
        .apply_human_approved(preview.preview_id, preview.revision, SAMPLE, &selected)
        .unwrap();
    assert_ne!(session.effective_text().unwrap(), SAMPLE);
    session.rollback_human_approved().unwrap();
    assert_eq!(session.effective_text().unwrap(), SAMPLE);
    // Even a checkpoint ending in a pending proposal cannot restore that proposal.
    session.preview(scope).unwrap();
    session.audit_checkpoint(anchor()).unwrap()
}

#[test]
fn metadata_round_trip_does_not_rehydrate_source_overlay_or_approval() {
    let cp = fill_history();
    let bytes = cp.encode().unwrap();
    let wire = String::from_utf8(bytes.clone()).unwrap();
    for forbidden in [
        "模拟稿秘密段",
        "迫不急待",
        "preview_id",
        "patch_ids",
        "replacement",
        "original",
        "span",
        "tokens",
    ] {
        assert!(!wire.contains(forbidden), "{forbidden}");
    }
    let decoded = AuditCheckpoint::decode(&bytes, &anchor()).unwrap();
    assert_eq!(decoded, cp);
    assert_eq!(decoded.encode().unwrap(), bytes);
    let source = AuthorSource::new(SAMPLE);
    let scope = source.full_span();
    let mut fresh = EditorialSession::new(source, scope).unwrap();
    assert_eq!(fresh.revision(), 0);
    assert_eq!(fresh.effective_text().unwrap(), SAMPLE);
    assert_eq!(
        fresh.apply_human_approved(1, 0, SAMPLE, &[1]),
        Err(EditorialError::NoPendingPreview)
    );
    let live = fresh.preview(scope).unwrap();
    assert_eq!(
        fresh.apply_human_approved(
            live.preview_id,
            live.revision,
            "本地原稿已变更",
            &[live.patches[0].id]
        ),
        Err(EditorialError::StaleSource)
    );
}

#[test]
fn malformed_histories_and_wrong_anchors_are_rejected() {
    let cp = fill_history();
    let bytes = cp.encode().unwrap();
    let mut json_value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let other = AuditAnchor::new("chapter-02", None).unwrap();
    assert!(matches!(
        AuditCheckpoint::decode(&bytes, &other),
        Err(AuditCheckpointError::AnchorMismatch)
    ));
    assert!(AuditAnchor::new("../original.txt", None).is_err());
    json_value["schema_version"] = json!(99);
    assert!(matches!(
        AuditCheckpoint::decode(&serde_json::to_vec(&json_value).unwrap(), &anchor()),
        Err(AuditCheckpointError::UnsupportedVersion(99))
    ));
    json_value["schema_version"] = json!(1);
    for records in [
        json!([{"action":"overlay_applied","revision":1,"selected_count":1}]),
        json!([{"action":"overlay_rolled_back","revision":1}]),
        json!([{"action":"previewed","revision":0,"candidate_count":1},
            {"action":"overlay_applied","revision":1,"selected_count":2}]),
        json!([{"action":"previewed","revision":0,"candidate_count":1},
            {"action":"overlay_applied","revision":2,"selected_count":1}]),
        json!([{"action":"previewed","revision":0,"candidate_count":1},
            {"action":"overlay_applied","revision":1,"selected_count":1},
            {"action":"overlay_applied","revision":2,"selected_count":1}]),
    ] {
        json_value["records"] = records;
        assert!(matches!(
            AuditCheckpoint::decode(&serde_json::to_vec(&json_value).unwrap(), &anchor()),
            Err(AuditCheckpointError::InvalidHistory(_))
        ));
    }
    json_value["records"] =
        json!([{"action":"previewed","revision":0,"candidate_count":0,"secret":"not metadata"}]);
    assert!(matches!(
        AuditCheckpoint::decode(&serde_json::to_vec(&json_value).unwrap(), &anchor()),
        Err(AuditCheckpointError::Json(_))
    ));
}

#[test]
fn save_is_create_only_and_repeated_restore_never_touches_author_files() {
    let scratch = Scratch::new();
    let original = scratch.path.join("author-source.txt");
    fs::write(&original, SAMPLE).unwrap();
    let cp = fill_history();
    let written = save_audit_checkpoint(&scratch.path, 1, &cp).unwrap();
    assert_eq!(
        written.file_name().unwrap().to_str(),
        Some("editorial-audit-1.json")
    );
    let first = fs::read(&written).unwrap();
    assert_eq!(
        restore_audit_checkpoint(&scratch.path, 1, &anchor()).unwrap(),
        cp
    );
    assert_eq!(
        restore_audit_checkpoint(&scratch.path, 1, &anchor()).unwrap(),
        cp
    );
    assert!(matches!(
        save_audit_checkpoint(&scratch.path, 1, &cp),
        Err(AuditCheckpointError::SlotExists)
    ));
    assert_eq!(fs::read(&written).unwrap(), first);
    // Never overwrite even a pre-existing unrelated sentinel at a chosen slot.
    let occupied = scratch.path.join("editorial-audit-2.json");
    fs::write(&occupied, "occupied").unwrap();
    assert!(matches!(
        save_audit_checkpoint(&scratch.path, 2, &cp),
        Err(AuditCheckpointError::SlotExists)
    ));
    assert_eq!(fs::read_to_string(&occupied).unwrap(), "occupied");
    assert!(matches!(
        restore_audit_checkpoint(&scratch.path, 2, &anchor()),
        Err(AuditCheckpointError::Json(_))
    ));
    assert_eq!(fs::read_to_string(&original).unwrap(), SAMPLE);
    assert!(fs::read_dir(&scratch.path).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".editorial-audit-stage-")));
}

#[test]
fn concurrent_slot_publication_has_one_winner_and_no_partial_data() {
    let scratch = Scratch::new();
    let cp = fill_history();
    let (a, b) = std::thread::scope(|scope| {
        let left = scope.spawn(|| save_audit_checkpoint(&scratch.path, 3, &cp));
        let right = scope.spawn(|| save_audit_checkpoint(&scratch.path, 3, &cp));
        (left.join().unwrap(), right.join().unwrap())
    });
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(AuditCheckpointError::SlotExists))
            | (Err(AuditCheckpointError::SlotExists), Ok(_))
    ));
    assert_eq!(
        restore_audit_checkpoint(&scratch.path, 3, &anchor()).unwrap(),
        cp
    );
}
