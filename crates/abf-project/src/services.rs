//! Local publisher/vendor service coordination. Artifact intents are metadata
//! only: no path access, ACL changes, payments, external notifications, or
//! identity verification. Caller supplies an authenticated actor, project roster,
//! and trusted UTC clock. Use one writer per project directory.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::PublishingRole;

pub const MAX_ACCESS_SECONDS: u64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    CoverDesign,
    PrintLayout,
    Proofreading,
    Audiobook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliverableFormat {
    Svg,
    Pdf,
    Epub,
    EditorialReport,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCapability {
    pub kind: ServiceKind,
    pub formats: BTreeSet<DeliverableFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceActor {
    Staff(PublishingRole),
    Provider(Vec<ServiceCapability>),
}

pub type ServiceRoster = BTreeMap<String, ServiceActor>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceRequest {
    pub id: String,
    pub kind: ServiceKind,
    pub format: DeliverableFormat,
    pub brief: String,
    /// Opaque IDs of the artifacts the editor may propose exposing.
    pub eligible_artifacts: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStage {
    Open,
    Assigned,
    Submitted,
    ChangesRequested,
    Accepted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactIntent {
    pub artifact_id: String,
    pub issued_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceDelivery {
    pub artifact_id: String,
    pub format: DeliverableFormat,
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("service workflow I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("invalid service workflow JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown or unauthorized actor")]
    Unauthorized,
    #[error("service stage does not permit this action")]
    InvalidTransition,
    #[error("stale service revision; reload before editing")]
    StaleRevision,
    #[error("invalid service operation: {0}")]
    Invalid(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    project_id: String,
    request: ServiceRequest,
    editor: String,
    revision: u64,
    stage: ServiceStage,
    provider: Option<String>,
    intents: BTreeMap<String, ArtifactIntent>,
    delivery: Option<ServiceDelivery>,
    revision_note: Option<String>,
}

#[derive(Debug)]
pub struct ServiceWorkflow {
    state: State,
    saved: Option<State>,
    roster: ServiceRoster,
}

impl ServiceWorkflow {
    pub fn new(
        project_id: String,
        request: ServiceRequest,
        editor: String,
        roster: ServiceRoster,
    ) -> Result<Self, ServiceError> {
        let state = State {
            project_id,
            request,
            editor,
            revision: 0,
            stage: ServiceStage::Open,
            provider: None,
            intents: BTreeMap::new(),
            delivery: None,
            revision_note: None,
        };
        validate(&state, &roster)?;
        Ok(Self {
            state,
            roster,
            saved: None,
        })
    }

    pub fn load(
        project_dir: &Path,
        project_id: &str,
        request_id: &str,
        roster: ServiceRoster,
    ) -> Result<Self, ServiceError> {
        let state: State =
            serde_json::from_slice(&fs::read(project_dir.join(filename(request_id)?))?)?;
        if state.project_id != project_id || state.request.id != request_id {
            return Err(ServiceError::Invalid(
                "request belongs to a different project or ID",
            ));
        }
        validate(&state, &roster)?;
        Ok(Self {
            saved: Some(state.clone()),
            state,
            roster,
        })
    }

    pub fn save(&mut self, project_dir: &Path) -> Result<(), ServiceError> {
        validate(&self.state, &self.roster)?;
        let filename = filename(&self.state.request.id)?;
        let target = project_dir.join(&filename);
        let found = match fs::read(&target) {
            Ok(bytes) => Some(serde_json::from_slice::<State>(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if found != self.saved {
            return Err(ServiceError::StaleRevision);
        }
        let json = serde_json::to_vec_pretty(&self.state)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temporary = project_dir.join(format!(
            "{filename}.{}.{}.tmp",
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
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(error.into());
        }
        self.saved = Some(self.state.clone());
        Ok(())
    }

    pub fn request(&self) -> &ServiceRequest {
        &self.state.request
    }
    pub fn stage(&self) -> ServiceStage {
        self.state.stage
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn delivery(&self) -> Option<&ServiceDelivery> {
        self.state.delivery.as_ref()
    }
    pub fn revision_note(&self) -> Option<&str> {
        self.state.revision_note.as_deref()
    }

    pub fn matching_providers(&self, editor: &str) -> Result<Vec<&str>, ServiceError> {
        self.editor(editor)?;
        Ok(self
            .roster
            .iter()
            .filter_map(|(id, actor)| {
                (id_valid(id) && matches_request(actor, &self.state.request)).then_some(id.as_str())
            })
            .collect())
    }

    pub fn assign(
        &mut self,
        expected: u64,
        editor: &str,
        provider: &str,
    ) -> Result<(), ServiceError> {
        self.editor(editor)?;
        self.fresh(expected)?;
        if self.stage() != ServiceStage::Open {
            return Err(ServiceError::InvalidTransition);
        }
        if !id_valid(provider)
            || !self
                .roster
                .get(provider)
                .is_some_and(|actor| matches_request(actor, &self.state.request))
        {
            return Err(ServiceError::Invalid("provider capabilities do not match"));
        }
        self.state.provider = Some(provider.into());
        self.state.stage = ServiceStage::Assigned;
        self.bump();
        Ok(())
    }

    pub fn grant_intent(
        &mut self,
        expected: u64,
        editor: &str,
        artifact_id: &str,
        now: u64,
        expires_at: u64,
    ) -> Result<&ArtifactIntent, ServiceError> {
        self.editor(editor)?;
        self.fresh(expected)?;
        if !in_progress(self.stage()) {
            return Err(ServiceError::InvalidTransition);
        }
        if !self.state.request.eligible_artifacts.contains(artifact_id)
            || !valid_interval(now, expires_at)
        {
            return Err(ServiceError::Invalid(
                "artifact or access interval is outside the request scope",
            ));
        }
        self.state.intents.insert(
            artifact_id.into(),
            ArtifactIntent {
                artifact_id: artifact_id.into(),
                issued_at: now,
                expires_at,
            },
        );
        self.bump();
        Ok(&self.state.intents[artifact_id])
    }

    pub fn revoke_intent(
        &mut self,
        expected: u64,
        editor: &str,
        artifact_id: &str,
    ) -> Result<(), ServiceError> {
        self.editor(editor)?;
        self.fresh(expected)?;
        if self.state.intents.remove(artifact_id).is_none() {
            return Err(ServiceError::Invalid("no such artifact intent"));
        }
        self.bump();
        Ok(())
    }

    /// A positive result is only a scoped, unexpired intent, not file access.
    pub fn artifact_intent(
        &self,
        project_id: &str,
        provider: &str,
        artifact_id: &str,
        now: u64,
    ) -> Option<&ArtifactIntent> {
        if project_id != self.state.project_id
            || !in_progress(self.stage())
            || self.provider(provider).is_err()
        {
            return None;
        }
        self.state
            .intents
            .get(artifact_id)
            .filter(|intent| intent.issued_at <= now && now < intent.expires_at)
    }

    pub fn submit(
        &mut self,
        expected: u64,
        provider: &str,
        delivery: ServiceDelivery,
    ) -> Result<(), ServiceError> {
        self.provider(provider)?;
        self.fresh(expected)?;
        if !in_progress(self.stage()) {
            return Err(ServiceError::InvalidTransition);
        }
        validate_delivery(&delivery, &self.state.request)?;
        if self
            .state
            .delivery
            .as_ref()
            .is_some_and(|previous| previous.artifact_id == delivery.artifact_id)
        {
            return Err(ServiceError::Invalid("a revision needs a new artifact ID"));
        }
        self.state.delivery = Some(delivery);
        self.state.intents.clear();
        self.state.stage = ServiceStage::Submitted;
        self.state.revision_note = None;
        self.bump();
        Ok(())
    }

    pub fn request_changes(
        &mut self,
        expected: u64,
        editor: &str,
        note: &str,
    ) -> Result<(), ServiceError> {
        self.editor(editor)?;
        self.fresh(expected)?;
        if self.stage() != ServiceStage::Submitted {
            return Err(ServiceError::InvalidTransition);
        }
        if !text(note, 4_000) {
            return Err(ServiceError::Invalid("missing or oversized revision note"));
        }
        self.state.stage = ServiceStage::ChangesRequested;
        self.state.revision_note = Some(note.trim().into());
        self.bump();
        Ok(())
    }

    pub fn accept(
        &mut self,
        expected: u64,
        editor: &str,
        delivered_artifact: &str,
    ) -> Result<(), ServiceError> {
        self.editor(editor)?;
        self.fresh(expected)?;
        if self.stage() != ServiceStage::Submitted {
            return Err(ServiceError::InvalidTransition);
        }
        if !self
            .state
            .delivery
            .as_ref()
            .is_some_and(|d| d.artifact_id == delivered_artifact)
        {
            return Err(ServiceError::Invalid(
                "acceptance does not match the submitted artifact",
            ));
        }
        self.state.stage = ServiceStage::Accepted;
        self.bump();
        Ok(())
    }

    fn editor(&self, actor: &str) -> Result<(), ServiceError> {
        if actor == self.state.editor
            && self.roster.get(actor) == Some(&ServiceActor::Staff(PublishingRole::Editor))
        {
            Ok(())
        } else {
            Err(ServiceError::Unauthorized)
        }
    }

    fn provider(&self, actor: &str) -> Result<(), ServiceError> {
        if self.state.provider.as_deref() == Some(actor)
            && self
                .roster
                .get(actor)
                .is_some_and(|a| matches_request(a, &self.state.request))
        {
            Ok(())
        } else {
            Err(ServiceError::Unauthorized)
        }
    }

    fn fresh(&self, expected: u64) -> Result<(), ServiceError> {
        if expected != self.revision() || expected == u64::MAX {
            Err(ServiceError::StaleRevision)
        } else {
            Ok(())
        }
    }

    fn bump(&mut self) {
        self.state.revision += 1;
    }
}

fn in_progress(stage: ServiceStage) -> bool {
    matches!(
        stage,
        ServiceStage::Assigned | ServiceStage::ChangesRequested
    )
}

fn matches_request(actor: &ServiceActor, request: &ServiceRequest) -> bool {
    match actor {
        ServiceActor::Provider(capabilities) => capabilities
            .iter()
            .any(|cap| cap.kind == request.kind && cap.formats.contains(&request.format)),
        ServiceActor::Staff(_) => false,
    }
}

fn valid_interval(issued: u64, expires: u64) -> bool {
    expires > issued && expires - issued <= MAX_ACCESS_SECONDS
}

fn id_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max
}

fn filename(request: &str) -> Result<String, ServiceError> {
    if !id_valid(request) {
        return Err(ServiceError::Invalid("invalid request ID"));
    }
    Ok(format!(".abf-service-{request}.json"))
}

fn validate_delivery(
    delivery: &ServiceDelivery,
    request: &ServiceRequest,
) -> Result<(), ServiceError> {
    if !id_valid(&delivery.artifact_id)
        || request.eligible_artifacts.contains(&delivery.artifact_id)
        || delivery.format != request.format
    {
        Err(ServiceError::Invalid(
            "expected a matching, distinct delivery artifact",
        ))
    } else {
        Ok(())
    }
}

fn validate(state: &State, roster: &ServiceRoster) -> Result<(), ServiceError> {
    filename(&state.request.id)?;
    if !id_valid(&state.project_id)
        || !text(&state.request.brief, 4_000)
        || state.request.eligible_artifacts.len() > 64
        || state
            .request
            .eligible_artifacts
            .iter()
            .any(|artifact| !id_valid(artifact))
        || !id_valid(&state.editor)
        || roster.get(&state.editor) != Some(&ServiceActor::Staff(PublishingRole::Editor))
    {
        return Err(ServiceError::Invalid("invalid project, request, or editor"));
    }
    if state.stage == ServiceStage::Open {
        if state.revision != 0 || state.provider.is_some() {
            return Err(ServiceError::Invalid("open service has an assignment"));
        }
    } else if state.revision == 0
        || !state.provider.as_ref().is_some_and(|provider| {
            id_valid(provider)
                && roster
                    .get(provider)
                    .is_some_and(|actor| matches_request(actor, &state.request))
        })
    {
        return Err(ServiceError::Invalid(
            "assigned service has an invalid provider",
        ));
    }
    if !state.intents.is_empty() && !in_progress(state.stage) {
        return Err(ServiceError::Invalid(
            "inactive request has artifact intents",
        ));
    }
    for (key, intent) in &state.intents {
        if key != &intent.artifact_id
            || !state.request.eligible_artifacts.contains(key)
            || !valid_interval(intent.issued_at, intent.expires_at)
        {
            return Err(ServiceError::Invalid("invalid artifact intent"));
        }
    }
    let expects_delivery = matches!(
        state.stage,
        ServiceStage::Submitted | ServiceStage::ChangesRequested | ServiceStage::Accepted
    );
    if state.delivery.is_some() != expects_delivery {
        return Err(ServiceError::Invalid("invalid delivery state"));
    }
    if let Some(delivery) = &state.delivery {
        validate_delivery(delivery, &state.request)?;
    }
    if (state.stage == ServiceStage::ChangesRequested) != state.revision_note.is_some()
        || state
            .revision_note
            .as_ref()
            .is_some_and(|note| !text(note, 4_000))
    {
        return Err(ServiceError::Invalid("invalid revision reason"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic() -> (ServiceRequest, ServiceRoster) {
        let cover = ServiceCapability {
            kind: ServiceKind::CoverDesign,
            formats: [DeliverableFormat::Svg].into(),
        };
        let incompatible = ServiceCapability {
            kind: ServiceKind::CoverDesign,
            formats: [DeliverableFormat::Pdf].into(),
        };
        let roster = [
            ("editor".into(), ServiceActor::Staff(PublishingRole::Editor)),
            (
                "other-editor".into(),
                ServiceActor::Staff(PublishingRole::Editor),
            ),
            ("designer".into(), ServiceActor::Provider(vec![cover])),
            (
                "print-designer".into(),
                ServiceActor::Provider(vec![incompatible]),
            ),
        ]
        .into();
        (
            ServiceRequest {
                id: "cover-revision".into(),
                kind: ServiceKind::CoverDesign,
                format: DeliverableFormat::Svg,
                brief: "Design a cover using the provided text summary.".into(),
                eligible_artifacts: ["summary".into()].into(),
            },
            roster,
        )
    }

    fn delivery(id: &str) -> ServiceDelivery {
        ServiceDelivery {
            artifact_id: id.into(),
            format: DeliverableFormat::Svg,
        }
    }

    #[test]
    fn matches_capabilities_and_blocks_cross_project_expired_and_unauthorized_access() {
        let (request, roster) = synthetic();
        let mut w = ServiceWorkflow::new("book".into(), request, "editor".into(), roster).unwrap();
        assert_eq!(w.matching_providers("editor").unwrap(), vec!["designer"]);
        assert!(w.matching_providers("other-editor").is_err());
        assert!(w.assign(0, "editor", "print-designer").is_err());
        w.assign(0, "editor", "designer").unwrap();
        assert!(matches!(
            w.grant_intent(0, "editor", "summary", 100, 105),
            Err(ServiceError::StaleRevision)
        ));
        assert!(w
            .grant_intent(1, "editor", "entire-project", 100, 105)
            .is_err());
        assert!(w
            .grant_intent(1, "editor", "summary", 100, MAX_ACCESS_SECONDS + 101)
            .is_err());
        w.grant_intent(1, "editor", "summary", 100, 105).unwrap();
        assert!(w
            .artifact_intent("book", "designer", "summary", 104)
            .is_some());
        for (project, actor, time) in [
            ("other-book", "designer", 104),
            ("book", "print-designer", 104),
            ("book", "designer", 105),
            ("book", "designer", 99),
        ] {
            assert!(w.artifact_intent(project, actor, "summary", time).is_none());
        }
        w.revoke_intent(2, "editor", "summary").unwrap();
        assert!(w
            .artifact_intent("book", "designer", "summary", 104)
            .is_none());
    }

    #[test]
    fn requires_submission_then_acceptance_and_reopens_only_for_explicit_changes() {
        let (request, roster) = synthetic();
        let mut w = ServiceWorkflow::new("book".into(), request, "editor".into(), roster).unwrap();
        w.assign(0, "editor", "designer").unwrap();
        assert!(matches!(
            w.accept(1, "editor", "first"),
            Err(ServiceError::InvalidTransition)
        ));
        w.grant_intent(1, "editor", "summary", 0, 10).unwrap();
        assert!(matches!(
            w.submit(2, "print-designer", delivery("first")),
            Err(ServiceError::Unauthorized)
        ));
        assert!(w.submit(2, "designer", delivery("summary")).is_err());
        w.submit(2, "designer", delivery("first")).unwrap();
        assert!(w
            .artifact_intent("book", "designer", "summary", 1)
            .is_none());
        assert!(w.accept(3, "editor", "other-delivery").is_err());
        assert!(w.request_changes(3, "editor", " ").is_err());
        w.request_changes(3, "editor", "Correct title placement")
            .unwrap();
        assert_eq!(w.revision_note(), Some("Correct title placement"));
        assert!(w.submit(4, "designer", delivery("first")).is_err());
        w.submit(4, "designer", delivery("second")).unwrap();
        w.accept(5, "editor", "second").unwrap();
        assert_eq!(w.stage(), ServiceStage::Accepted);
        assert_eq!(w.delivery(), Some(&delivery("second")));
        assert!(w.submit(6, "designer", delivery("third")).is_err());
    }

    #[test]
    fn persists_with_project_scope_and_detects_stale_writers() {
        let (request, roster) = synthetic();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("abf-service-{}-{unique}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut w =
            ServiceWorkflow::new("book".into(), request, "editor".into(), roster.clone()).unwrap();
        w.save(&dir).unwrap();
        assert!(
            ServiceWorkflow::load(&dir, "other-book", "cover-revision", roster.clone()).is_err()
        );
        assert!(ServiceWorkflow::load(&dir, "book", "../escape", roster.clone()).is_err());
        let mut stale =
            ServiceWorkflow::load(&dir, "book", "cover-revision", roster.clone()).unwrap();
        w.assign(0, "editor", "designer").unwrap();
        w.save(&dir).unwrap();
        assert!(matches!(stale.save(&dir), Err(ServiceError::StaleRevision)));
        let read = ServiceWorkflow::load(&dir, "book", "cover-revision", roster).unwrap();
        assert_eq!(read.stage(), ServiceStage::Assigned);
        fs::remove_file(dir.join(filename("cover-revision").unwrap())).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
