//! Offline, single-project publishing approval flow.
//!
//! The caller supplies the trusted project roster and authenticated actor ID.
//! This module is not identity verification, a tamper-proof log, or a
//! multi-writer system. Persisted events are replayed against the supplied
//! roster; save operations must be serialized by the caller.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Byte limit for an exact local handoff artifact in this offline workflow.
pub const MAX_HANDOFF_BYTES: usize = 64 * 1024 * 1024;

pub const PUBLISHER_WORKFLOW_FILE: &str = ".abf-publisher-workflow.json";
const MAX_HANDOFF_HISTORY: usize = 256 * 1024;
const MAX_HANDOFF_EVENTS: usize = 512;
const MAX_HANDOFF_ROSTER: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishingRole {
    Author,
    Editor,
    Proofreader,
    Designer,
    Distributor,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishingStage {
    #[default]
    Draft,
    EditorialReview,
    Proofreading,
    Design,
    ArchiveReview,
    ArchiveApproved,
    DistributionApproved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishingAction {
    SubmitDraft,
    ApproveEditorial,
    ApproveProofreading,
    SubmitDesign,
    ApproveArchive,
    ApproveDistribution,
    RequestRevision,
}

impl PublishingAction {
    const ALL: [Self; 7] = [
        Self::SubmitDraft,
        Self::ApproveEditorial,
        Self::ApproveProofreading,
        Self::SubmitDesign,
        Self::ApproveArchive,
        Self::ApproveDistribution,
        Self::RequestRevision,
    ];

    fn requires_reason(self) -> bool {
        self == Self::RequestRevision
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffRequirement {
    OptionalNewHandoff,
    UnboundLegacy,
    MatchActivePackage,
    SubmitRevisedPackage,
    StageClosed,
}

#[derive(Debug, Serialize)]
pub struct PublishingNextAction {
    pub action: PublishingAction,
    pub requires_reason: bool,
}

/// Read-only view of one trusted local roster entry. It is not authorization
/// and does not replace validation against the current workflow on submission.
#[derive(Debug, Serialize)]
pub struct PublishingNext<'a> {
    pub role: PublishingRole,
    pub stage: PublishingStage,
    pub expected_revision: usize,
    pub handoff_requirement: HandoffRequirement,
    pub prior_handoff: Option<&'a EditionHandoff>,
    pub actions: Vec<PublishingNextAction>,
}

/// Exact local package identity, not a signature, permission grant, or actor proof.
///
/// Construct from the same bytes held or inspected by the trusted host. The
/// digest records what was reviewed; it cannot verify what a person actually saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionHandoff {
    edition_id: String,
    bytes: usize,
    blake3: String,
}

impl EditionHandoff {
    pub fn for_bytes(edition_id: &str, bytes: &[u8]) -> Result<Self, PublishingError> {
        if !Self::valid_id(edition_id) || !(1..=MAX_HANDOFF_BYTES).contains(&bytes.len()) {
            return Err(PublishingError::Invalid(
                "invalid handoff edition or byte count",
            ));
        }
        Ok(Self {
            edition_id: edition_id.to_owned(),
            bytes: bytes.len(),
            blake3: blake3::hash(bytes).to_hex().to_string(),
        })
    }

    pub fn edition_id(&self) -> &str {
        &self.edition_id
    }

    pub fn digest(&self) -> &str {
        &self.blake3
    }

    fn valid_id(id: &str) -> bool {
        (1..=64).contains(&id.len())
            && id.as_bytes()[0].is_ascii_alphanumeric()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }

    fn is_valid(&self) -> bool {
        Self::valid_id(&self.edition_id)
            && (1..=MAX_HANDOFF_BYTES).contains(&self.bytes)
            && self.blake3.len() == 64
            && self
                .blake3
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishingEvent {
    pub revision: usize,
    pub actor_id: String,
    pub role: PublishingRole,
    pub action: PublishingAction,
    pub from: PublishingStage,
    pub to: PublishingStage,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<EditionHandoff>,
}

#[derive(Debug, Serialize)]
pub struct PublishingHandoffStep {
    pub revision: usize,
    pub role: PublishingRole,
    pub action: PublishingAction,
}

#[derive(Debug, Serialize)]
pub struct PublisherHandoffReview {
    pub schema: &'static str,
    pub project_id: String,
    pub history_blake3: String,
    pub handoff: EditionHandoff,
    pub recorded_stage: PublishingStage,
    pub recorded_revision: usize,
    pub current_package_events: Vec<PublishingHandoffStep>,
    pub identity_verified: bool,
    pub publication_approved: bool,
    pub files_accessed: bool,
}

#[derive(Debug, Error)]
pub enum PublishingError {
    #[error("publishing workflow I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid workflow storage: {0}")]
    Json(#[from] serde_json::Error),
    #[error("actor is not permitted to perform this action")]
    Unauthorized,
    #[error("action is not available in the current stage")]
    InvalidTransition,
    #[error("workflow revision changed; refresh before resubmitting")]
    StaleRevision,
    #[error("decision must match the exact active handoff; revised submission needs new bytes")]
    HandoffMismatch,
    #[error("invalid publishing workflow: {0}")]
    Invalid(&'static str),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    project_id: String,
    events: Vec<PublishingEvent>,
}

#[derive(Debug)]
pub struct PublisherWorkflow {
    record: Record,
    roster: BTreeMap<String, PublishingRole>,
    stage: PublishingStage,
}

impl PublisherWorkflow {
    pub fn new(
        project_id: String,
        roster: BTreeMap<String, PublishingRole>,
    ) -> Result<Self, PublishingError> {
        if project_id.trim().is_empty()
            || roster.is_empty()
            || roster.keys().any(|id| id.trim().is_empty())
        {
            return Err(PublishingError::Invalid(
                "missing project or roster identities",
            ));
        }
        Ok(Self {
            record: Record {
                project_id,
                events: Vec::new(),
            },
            roster,
            stage: PublishingStage::Draft,
        })
    }

    pub fn load(
        project_dir: &Path,
        project_id: String,
        roster: BTreeMap<String, PublishingRole>,
    ) -> Result<Self, PublishingError> {
        let mut workflow = Self::new(project_id, roster)?;
        let bytes = match fs::read(project_dir.join(PUBLISHER_WORKFLOW_FILE)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(workflow),
            Err(e) => return Err(e.into()),
        };
        let record: Record = serde_json::from_slice(&bytes)?;
        workflow.replay(record)?;
        Ok(workflow)
    }

    fn replay(&mut self, record: Record) -> Result<(), PublishingError> {
        if record.project_id != self.record.project_id {
            return Err(PublishingError::Invalid(
                "history belongs to a different project",
            ));
        }
        for event in record.events {
            let replayed = self.next_event(
                &event.actor_id,
                event.action,
                &event.note,
                event.handoff.as_ref(),
            )?;
            if replayed != event {
                return Err(PublishingError::Invalid("inconsistent event history"));
            }
            self.stage = event.to;
            self.record.events.push(event);
        }
        Ok(())
    }

    /// Replay independently pinned local workflow bytes and show only the exact
    /// current package's latest review cycle. No files are accessed or changed.
    pub fn review_pinned_handoff(
        history_json: &[u8],
        retained_history_blake3: &str,
        project_id: &str,
        roster: BTreeMap<String, PublishingRole>,
        expected: &EditionHandoff,
    ) -> Result<PublisherHandoffReview, PublishingError> {
        if history_json.is_empty()
            || history_json.len() > MAX_HANDOFF_HISTORY
            || !EditionHandoff::valid_id(project_id)
            || roster.len() > MAX_HANDOFF_ROSTER
            || roster.keys().any(|id| !EditionHandoff::valid_id(id))
            || !expected.is_valid()
        {
            return Err(PublishingError::Invalid(
                "invalid bounded handoff review inputs",
            ));
        }
        if blake3::hash(history_json).to_hex().as_str() != retained_history_blake3 {
            return Err(PublishingError::Invalid(
                "workflow history does not match the independently retained digest",
            ));
        }
        let record: Record = serde_json::from_slice(history_json)?;
        if record.events.len() > MAX_HANDOFF_EVENTS {
            return Err(PublishingError::Invalid(
                "workflow history exceeds the handoff review event limit",
            ));
        }
        let mut workflow = Self::new(project_id.into(), roster)?;
        workflow.replay(record)?;
        if workflow.active_handoff() != Some(expected) {
            return Err(PublishingError::HandoffMismatch);
        }
        let start = workflow
            .record
            .events
            .iter()
            .rposition(|event| event.action == PublishingAction::SubmitDraft)
            .ok_or(PublishingError::HandoffMismatch)?;
        let mut current_package_events = Vec::new();
        for event in &workflow.record.events[start..] {
            if event.handoff.as_ref() != Some(expected) {
                return Err(PublishingError::HandoffMismatch);
            }
            current_package_events.push(PublishingHandoffStep {
                revision: event.revision,
                role: event.role,
                action: event.action,
            });
        }
        Ok(PublisherHandoffReview {
            schema: "autobookforge.local-publisher-handoff-review.v1",
            project_id: project_id.into(),
            history_blake3: retained_history_blake3.into(),
            handoff: expected.clone(),
            recorded_stage: workflow.stage,
            recorded_revision: workflow.revision(),
            current_package_events,
            identity_verified: false,
            publication_approved: false,
            files_accessed: false,
        })
    }

    pub fn stage(&self) -> PublishingStage {
        self.stage
    }
    pub fn revision(&self) -> usize {
        self.record.events.len()
    }
    pub fn history(&self) -> &[PublishingEvent] {
        &self.record.events
    }

    pub fn next_for_actor(&self, actor_id: &str) -> Result<PublishingNext<'_>, PublishingError> {
        let role = *self
            .roster
            .get(actor_id)
            .ok_or(PublishingError::Unauthorized)?;
        let prior_handoff = self.active_handoff();
        let handoff_requirement = match (self.stage, prior_handoff.is_some()) {
            (PublishingStage::DistributionApproved, _) => HandoffRequirement::StageClosed,
            (PublishingStage::Draft, false) => HandoffRequirement::OptionalNewHandoff,
            (PublishingStage::Draft, true) => HandoffRequirement::SubmitRevisedPackage,
            (_, true) => HandoffRequirement::MatchActivePackage,
            (_, false) => HandoffRequirement::UnboundLegacy,
        };
        let actions = PublishingAction::ALL
            .into_iter()
            .filter_map(|action| {
                let (required, _) = Self::transition(self.stage, action)?;
                (role == required).then_some(PublishingNextAction {
                    action,
                    requires_reason: action.requires_reason(),
                })
            })
            .collect();
        Ok(PublishingNext {
            role,
            stage: self.stage,
            expected_revision: self.revision(),
            handoff_requirement,
            prior_handoff,
            actions,
        })
    }

    fn active_handoff(&self) -> Option<&EditionHandoff> {
        self.record
            .events
            .last()
            .and_then(|event| event.handoff.as_ref())
    }

    pub fn apply(
        &mut self,
        expected_revision: usize,
        actor_id: &str,
        action: PublishingAction,
        note: &str,
    ) -> Result<&PublishingEvent, PublishingError> {
        self.apply_with_binding(expected_revision, actor_id, action, note, None)
    }

    /// Record a decision for the exact locally reviewed edition. The caller
    /// supplies the trusted actor and computes the handoff from reviewed bytes.
    pub fn apply_to_handoff(
        &mut self,
        expected_revision: usize,
        actor_id: &str,
        action: PublishingAction,
        note: &str,
        handoff: &EditionHandoff,
    ) -> Result<&PublishingEvent, PublishingError> {
        self.apply_with_binding(expected_revision, actor_id, action, note, Some(handoff))
    }

    fn apply_with_binding(
        &mut self,
        expected_revision: usize,
        actor_id: &str,
        action: PublishingAction,
        note: &str,
        handoff: Option<&EditionHandoff>,
    ) -> Result<&PublishingEvent, PublishingError> {
        if expected_revision != self.revision() {
            return Err(PublishingError::StaleRevision);
        }
        let event = self.next_event(actor_id, action, note, handoff)?;
        self.stage = event.to;
        self.record.events.push(event);
        Ok(self.record.events.last().expect("an event was just added"))
    }

    pub fn save(&self, project_dir: &Path) -> Result<(), PublishingError> {
        let target = project_dir.join(PUBLISHER_WORKFLOW_FILE);
        if let Ok(bytes) = fs::read(&target) {
            let old: Record = serde_json::from_slice(&bytes)?;
            if old.project_id != self.record.project_id
                || !self.record.events.starts_with(&old.events)
            {
                return Err(PublishingError::Invalid(
                    "would overwrite unrelated history",
                ));
            }
        } else if target.exists() {
            return Err(PublishingError::Invalid("existing history is unreadable"));
        }
        let json = serde_json::to_vec_pretty(&self.record)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temporary = project_dir.join(format!(
            "{PUBLISHER_WORKFLOW_FILE}.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        let written = file.write_all(&json).and_then(|_| file.sync_all());
        drop(file);
        let result = written.and_then(|_| fs::rename(&temporary, &target));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map_err(Into::into)
    }

    fn transition(
        stage: PublishingStage,
        action: PublishingAction,
    ) -> Option<(PublishingRole, PublishingStage)> {
        use PublishingAction::*;
        use PublishingRole::*;
        use PublishingStage::*;
        Some(match (stage, action) {
            (Draft, SubmitDraft) => (Author, EditorialReview),
            (EditorialReview, ApproveEditorial) => (Editor, Proofreading),
            (Proofreading, ApproveProofreading) => (Proofreader, Design),
            (Design, SubmitDesign) => (Designer, ArchiveReview),
            (ArchiveReview, ApproveArchive) => (Editor, ArchiveApproved),
            (ArchiveApproved, ApproveDistribution) => (Distributor, DistributionApproved),
            (EditorialReview | ArchiveReview, RequestRevision) => (Editor, Draft),
            (Proofreading, RequestRevision) => (Proofreader, Draft),
            (Design, RequestRevision) => (Designer, Draft),
            _ => return None,
        })
    }

    fn next_event(
        &self,
        actor_id: &str,
        action: PublishingAction,
        note: &str,
        handoff: Option<&EditionHandoff>,
    ) -> Result<PublishingEvent, PublishingError> {
        let role = *self
            .roster
            .get(actor_id)
            .ok_or(PublishingError::Unauthorized)?;
        let (required, to) =
            Self::transition(self.stage, action).ok_or(PublishingError::InvalidTransition)?;
        if role != required {
            return Err(PublishingError::Unauthorized);
        }
        if action.requires_reason() && note.trim().is_empty() {
            return Err(PublishingError::Invalid(
                "a revision request needs a reason",
            ));
        }
        if handoff.is_some_and(|binding| !binding.is_valid()) {
            return Err(PublishingError::Invalid("malformed edition handoff"));
        }
        let active = self.active_handoff();
        if action == PublishingAction::SubmitDraft {
            if let Some(previous) = active {
                if handoff.is_none_or(|binding| binding.digest() == previous.digest()) {
                    return Err(PublishingError::HandoffMismatch);
                }
            }
        } else if active != handoff {
            return Err(PublishingError::HandoffMismatch);
        }
        Ok(PublishingEvent {
            revision: self.revision() + 1,
            actor_id: actor_id.to_owned(),
            role,
            action,
            from: self.stage,
            to,
            note: note.to_owned(),
            handoff: handoff.cloned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster() -> BTreeMap<String, PublishingRole> {
        use PublishingRole::*;
        [
            ("author", Author),
            ("editor", Editor),
            ("proof", Proofreader),
            ("design", Designer),
            ("distribution", Distributor),
        ]
        .into_iter()
        .map(|(id, role)| (id.to_owned(), role))
        .collect()
    }

    #[test]
    fn pinned_local_handoff_proof_replays_roles_and_redacts_old_cycles_and_notes() {
        use PublishingAction::*;
        let project = "book-handoff";
        let old = EditionHandoff::for_bytes("old", b"Private old package").unwrap();
        let new = EditionHandoff::for_bytes("new", b"Private revised package").unwrap();
        let mut workflow = PublisherWorkflow::new(project.into(), roster()).unwrap();
        for (actor, action, handoff) in [
            ("author", SubmitDraft, &old),
            ("editor", RequestRevision, &old),
            ("author", SubmitDraft, &new),
            ("editor", ApproveEditorial, &new),
            ("proof", ApproveProofreading, &new),
        ] {
            workflow
                .apply_to_handoff(
                    workflow.revision(),
                    actor,
                    action,
                    "Private editorial note",
                    handoff,
                )
                .unwrap();
        }
        let bytes = serde_json::to_vec(&workflow.record).unwrap();
        let pin = blake3::hash(&bytes).to_hex();
        let replay = |raw: &[u8], digest: &str, expected: &EditionHandoff| {
            PublisherWorkflow::review_pinned_handoff(raw, digest, project, roster(), expected)
        };
        let result = replay(&bytes, pin.as_str(), &new).unwrap();
        assert_eq!(result.recorded_stage, PublishingStage::Design);
        assert_eq!(
            result
                .current_package_events
                .iter()
                .map(|event| event.revision)
                .collect::<Vec<_>>(),
            [3, 4, 5]
        );
        assert_eq!(
            result.current_package_events[2].role,
            PublishingRole::Proofreader
        );
        assert_eq!(result.handoff.digest(), new.digest());
        assert!(
            !result.identity_verified && !result.publication_approved && !result.files_accessed
        );
        let redacted = serde_json::to_string(&result).unwrap();
        for value in ["Private", "actor_id", "note", old.digest()] {
            assert!(!redacted.contains(value));
        }

        let mut changed = bytes.clone();
        changed.push(b' ');
        assert!(replay(&changed, pin.as_str(), &new).is_err());
        assert!(replay(&bytes, pin.as_str(), &old).is_err());
        let wrong_edition = EditionHandoff::for_bytes("other", b"Private revised package").unwrap();
        assert!(replay(&bytes, pin.as_str(), &wrong_edition).is_err());
        assert!(PublisherWorkflow::review_pinned_handoff(
            &bytes,
            pin.as_str(),
            "other",
            roster(),
            &new
        )
        .is_err());
        let mut wrong_roster = roster();
        wrong_roster.insert("proof".into(), PublishingRole::Designer);
        assert!(PublisherWorkflow::review_pinned_handoff(
            &bytes,
            pin.as_str(),
            project,
            wrong_roster,
            &new
        )
        .is_err());

        let mut forged: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        forged["events"][4]["actor_id"] = serde_json::json!("distribution");
        let forged = serde_json::to_vec(&forged).unwrap();
        assert!(replay(&forged, blake3::hash(&forged).to_hex().as_str(), &new).is_err());
        let oversized = vec![b' '; 256 * 1024 + 1];
        assert!(replay(&oversized, blake3::hash(&oversized).to_hex().as_str(), &new).is_err());
        let mut legacy = PublisherWorkflow::new(project.into(), roster()).unwrap();
        legacy.apply(0, "author", SubmitDraft, "").unwrap();
        let unbound = serde_json::to_vec(&legacy.record).unwrap();
        assert!(replay(&unbound, blake3::hash(&unbound).to_hex().as_str(), &new).is_err());
    }

    #[test]
    fn approvals_fail_closed_and_transitions_are_audited() {
        use PublishingAction::*;
        use PublishingStage::*;
        let mut w = PublisherWorkflow::new("book-1".into(), roster()).unwrap();
        assert!(matches!(
            w.apply(0, "editor", SubmitDraft, ""),
            Err(PublishingError::Unauthorized)
        ));
        assert!(matches!(
            w.apply(0, "outsider", SubmitDraft, ""),
            Err(PublishingError::Unauthorized)
        ));
        w.apply(0, "author", SubmitDraft, "First copy").unwrap();
        assert!(matches!(
            w.apply(0, "editor", ApproveEditorial, ""),
            Err(PublishingError::StaleRevision)
        ));
        assert!(matches!(
            w.apply(1, "editor", RequestRevision, " "),
            Err(PublishingError::Invalid(_))
        ));
        w.apply(1, "editor", RequestRevision, "Correct attributions")
            .unwrap();
        w.apply(2, "author", SubmitDraft, "").unwrap();
        w.apply(3, "editor", ApproveEditorial, "").unwrap();
        assert!(matches!(
            w.apply(4, "distribution", ApproveDistribution, ""),
            Err(PublishingError::InvalidTransition)
        ));
        w.apply(4, "proof", ApproveProofreading, "").unwrap();
        w.apply(5, "design", SubmitDesign, "").unwrap();
        w.apply(6, "editor", ApproveArchive, "").unwrap();
        assert_eq!(w.stage(), ArchiveApproved);
        w.apply(7, "distribution", ApproveDistribution, "").unwrap();
        assert_eq!(w.stage(), DistributionApproved);
        assert_eq!(w.history()[1].note, "Correct attributions");
        assert_eq!(w.history()[1].to, Draft);
        assert_eq!(w.revision(), 8);
    }

    #[test]
    fn reviewer_cannot_approve_different_bytes_or_replay_old_package() {
        use PublishingAction::*;
        let original = EditionHandoff::for_bytes("edition-1", b"review package v1").unwrap();
        let altered = EditionHandoff::for_bytes("edition-1", b"review package v2").unwrap();
        let other_id = EditionHandoff::for_bytes("edition-2", b"review package v1").unwrap();
        let mut w = PublisherWorkflow::new("book".into(), roster()).unwrap();
        w.apply_to_handoff(0, "author", SubmitDraft, "", &original)
            .unwrap();
        for handoff in [&altered, &other_id] {
            assert!(matches!(
                w.apply_to_handoff(1, "editor", ApproveEditorial, "", handoff),
                Err(PublishingError::HandoffMismatch)
            ));
        }
        assert!(matches!(
            w.apply(1, "editor", ApproveEditorial, ""),
            Err(PublishingError::HandoffMismatch)
        ));
        assert!(matches!(
            w.apply_to_handoff(1, "author", ApproveEditorial, "", &original),
            Err(PublishingError::Unauthorized)
        ));
        assert_eq!(w.revision(), 1);
        w.apply_to_handoff(
            1,
            "editor",
            RequestRevision,
            "Check the front matter",
            &original,
        )
        .unwrap();
        assert!(matches!(
            w.apply(2, "author", SubmitDraft, ""),
            Err(PublishingError::HandoffMismatch)
        ));
        assert!(matches!(
            w.apply_to_handoff(2, "author", SubmitDraft, "", &original),
            Err(PublishingError::HandoffMismatch)
        ));
        w.apply_to_handoff(2, "author", SubmitDraft, "", &altered)
            .unwrap();
        assert!(matches!(
            w.apply_to_handoff(3, "editor", ApproveEditorial, "", &original),
            Err(PublishingError::HandoffMismatch)
        ));
        assert!(matches!(
            w.apply_to_handoff(1, "editor", ApproveEditorial, "", &altered),
            Err(PublishingError::StaleRevision)
        ));
        w.apply_to_handoff(3, "editor", ApproveEditorial, "", &altered)
            .unwrap();
        assert_eq!(w.history()[1].handoff.as_ref(), Some(&original));
        assert_eq!(w.history()[3].handoff.as_ref(), Some(&altered));
    }
    #[test]
    fn persisted_bound_decisions_are_replayed_against_matching_handoff() {
        use PublishingAction::*;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "abf-bound-publisher-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let mut w = PublisherWorkflow::new("bound-book".into(), roster()).unwrap();
        let package =
            EditionHandoff::for_bytes("edition_1", b"synthetic HTML review package").unwrap();
        assert_eq!(package.edition_id(), "edition_1");
        assert!(EditionHandoff::for_bytes("../edition", b"test").is_err());
        assert!(EditionHandoff::for_bytes("edition-1", b"").is_err());
        w.apply_to_handoff(0, "author", SubmitDraft, "", &package)
            .unwrap();
        w.apply_to_handoff(1, "editor", ApproveEditorial, "", &package)
            .unwrap();
        w.save(&dir).unwrap();
        let mut loaded = PublisherWorkflow::load(&dir, "bound-book".into(), roster()).unwrap();
        assert_eq!(loaded.history(), w.history());
        assert!(matches!(
            loaded.apply(2, "proof", ApproveProofreading, ""),
            Err(PublishingError::HandoffMismatch)
        ));
        loaded
            .apply_to_handoff(2, "proof", ApproveProofreading, "", &package)
            .unwrap();
        let path = dir.join(PUBLISHER_WORKFLOW_FILE);
        let mut document: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(document["events"][0]["handoff"]["blake3"], package.digest());
        document["events"][1]["handoff"]["edition_id"] = "wrong-edition".into();
        fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        assert!(matches!(
            PublisherWorkflow::load(&dir, "bound-book".into(), roster()),
            Err(PublishingError::HandoffMismatch)
        ));
        fs::remove_file(path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn history_replays_against_project_and_current_trusted_roster() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("abf-publisher-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut w = PublisherWorkflow::new("book".into(), roster()).unwrap();
        w.apply(0, "author", PublishingAction::SubmitDraft, "")
            .unwrap();
        w.save(&dir).unwrap();
        assert!(!fs::read_to_string(dir.join(PUBLISHER_WORKFLOW_FILE))
            .unwrap()
            .contains("handoff"));
        assert_eq!(
            PublisherWorkflow::load(&dir, "book".into(), roster())
                .unwrap()
                .history(),
            w.history()
        );
        assert!(PublisherWorkflow::load(&dir, "another-book".into(), roster()).is_err());
        let mut wrong = roster();
        wrong.insert("author".into(), PublishingRole::Editor);
        assert!(PublisherWorkflow::load(&dir, "book".into(), wrong).is_err());
        assert!(PublisherWorkflow::new("book".into(), roster())
            .unwrap()
            .save(&dir)
            .is_err());
        fs::remove_file(dir.join(PUBLISHER_WORKFLOW_FILE)).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
