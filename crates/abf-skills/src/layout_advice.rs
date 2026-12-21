//! Isolated draft: bounded advisory proposals only. This module intentionally
//! has no network adapter, artifact renderer, file access or evidence authority.
use serde::{Deserialize, Serialize};

const MAX_REPLY_BYTES: usize = 4096;
const MAX_APPROVAL_SECONDS: u64 = 3_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    Literary,
    PlotForward,
    Script,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptMix {
    Cjk,
    Latin,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    ReflowableEpub,
    PrintPdf,
}

/// Only bounded aggregate structure travels to a provider. Never manuscript
/// text, names, excerpts, paths, media, credentials, or source fingerprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StructuredSummary {
    pub script: ScriptMix,
    pub chapters: u16,
    pub dialogue_share_bp: u16,
    pub has_explicit_system_blocks: bool,
    pub has_notes: bool,
}

impl StructuredSummary {
    fn valid(self) -> bool {
        (1..=4096).contains(&self.chapters) && self.dialogue_share_bp <= 10_000
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digest(String);

impl Digest {
    pub fn parse(value: &str) -> Option<Self> {
        (value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| Self(value.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdviceBinding {
    pub manuscript: Digest,
    pub catalog: Digest,
    pub rights_selection: Digest,
    pub output: OutputKind,
    pub profile: Profile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CatalogInventory {
    /// Only IDs actually prepared by the host for this catalog revision.
    /// The unintegrated draft never discovers or loads candidates itself.
    pub enabled_structures: [Option<StructureId>; 6],
    /// An already validated approved plate and fixed anchor exist; not a
    /// request for the model to choose a picture or invent an anchor.
    pub has_bound_plate: bool,
    pub has_approved_paper_fiber: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StructureId {
    OfflineDefault,
    FolioQuiet,
    EpigraphRail,
    IllustrationLead,
    ScholarlyReader,
    RibbonRomance,
    LearningObjectives,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motif {
    Linen,
    Ledger,
    Orbit,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialogue {
    Plain,
    Bubbles,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemBlocks {
    Plain,
    Panel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    Plain,
    ApprovedFiber,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plate {
    TextOnly,
    KeepBoundPlate,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverStructure {
    Typographic,
    InsetApprovedArt,
}

/// An allowlist of choices; no title, caption, CSS, paths, URLs or action axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub structure_id: StructureId,
    pub motif: Motif,
    pub dialogue: Dialogue,
    pub system: SystemBlocks,
    pub paper: Paper,
    pub plate: Plate,
    pub cover: CoverStructure,
}

fn compatible(
    recipe: Recipe,
    summary: StructuredSummary,
    inventory: CatalogInventory,
    job: &AdviceBinding,
) -> bool {
    let epub = job.output == OutputKind::ReflowableEpub;
    let has_dialogue = summary.dialogue_share_bp > 0 && job.profile != Profile::Literary;
    let can_keep_plate = inventory.has_bound_plate && epub;
    let known = recipe.structure_id == StructureId::OfflineDefault
        || (epub
            && inventory
                .enabled_structures
                .contains(&Some(recipe.structure_id)));
    let genre_match = match recipe.structure_id {
        StructureId::OfflineDefault | StructureId::FolioQuiet => true,
        StructureId::EpigraphRail => job.profile == Profile::Literary,
        StructureId::IllustrationLead => can_keep_plate,
        StructureId::RibbonRomance => job.profile == Profile::PlotForward,
        // This slice does not claim a scholarly or textbook source profile.
        StructureId::ScholarlyReader | StructureId::LearningObjectives => false,
    };
    known && genre_match
        && recipe.plate == (if can_keep_plate { Plate::KeepBoundPlate } else { Plate::TextOnly })
        && (recipe.dialogue == Dialogue::Plain || (has_dialogue && epub))
        && (recipe.system == SystemBlocks::Plain || (summary.has_explicit_system_blocks && epub))
        && (recipe.paper == Paper::Plain || (inventory.has_approved_paper_fiber && can_keep_plate))
        && (recipe.plate == Plate::TextOnly || can_keep_plate)
        && (recipe.paper == Paper::Plain || recipe.plate == Plate::KeepBoundPlate)
        // A bound interior plate is not a separately approved cover image.
        && recipe.cover == CoverStructure::Typographic
        && (job.profile != Profile::Script || recipe.motif != Motif::Orbit)
}

fn offline(summary: StructuredSummary, inventory: CatalogInventory, job: &AdviceBinding) -> Recipe {
    let epub = job.output == OutputKind::ReflowableEpub;
    let has_dialogue =
        summary.valid() && summary.dialogue_share_bp >= 1800 && job.profile != Profile::Literary;
    let has_plate = inventory.has_bound_plate && epub && summary.valid();
    Recipe {
        structure_id: StructureId::OfflineDefault,
        motif: match job.profile {
            Profile::Literary => Motif::Linen,
            Profile::PlotForward => Motif::Orbit,
            Profile::Script => Motif::Ledger,
        },
        dialogue: if epub && has_dialogue {
            Dialogue::Bubbles
        } else {
            Dialogue::Plain
        },
        system: if epub && summary.valid() && summary.has_explicit_system_blocks {
            SystemBlocks::Panel
        } else {
            SystemBlocks::Plain
        },
        paper: Paper::Plain,
        plate: if has_plate {
            Plate::KeepBoundPlate
        } else {
            Plate::TextOnly
        },
        cover: CoverStructure::Typographic,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderId {
    provider: String,
    model: String,
}

impl ProviderId {
    pub fn new(provider: &str, model: &str) -> Option<Self> {
        fn valid(s: &str) -> bool {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        }
        (valid(provider) && valid(model)).then(|| Self {
            provider: provider.into(),
            model: model.into(),
        })
    }
    pub fn provider(&self) -> &str {
        &self.provider
    }
    pub fn model(&self) -> &str {
        &self.model
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    LayoutAdvice,
    GenerateImage,
    EmbedImage,
    Publish,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputClass {
    StructuredSummaryOnly,
    Manuscript,
    Images,
}
#[derive(Debug, Clone, Copy)]
pub enum Calls {
    One,
    Two,
}
impl Calls {
    fn number(self) -> u8 {
        if matches!(self, Self::One) {
            1
        } else {
            2
        }
    }
}

/// Trusted host presents the disclosure and creates this grant only after
/// explicit consent. Not serializable, cloneable, or issuable by a model.
/// Consuming it in one run also prevents cross-job reuse in this component.
pub struct HostApproval {
    bind: AdviceBinding,
    summary: StructuredSummary,
    inventory: CatalogInventory,
    provider: ProviderId,
    intent: Intent,
    inputs: InputClass,
    issued_utc: u64,
    expires_utc: u64,
    calls: Calls,
    cost_limit_microunits: u64,
}

impl HostApproval {
    // Crate-private while no verified application host exists. Do not expose a
    // JSON/frontend constructor; a future trusted host must mint this only after
    // a real, scoped approval.
    #[allow(dead_code, clippy::too_many_arguments)]
    pub(crate) fn for_confirmed_request(
        bind: AdviceBinding,
        summary: StructuredSummary,
        inventory: CatalogInventory,
        provider: ProviderId,
        intent: Intent,
        inputs: InputClass,
        issued_utc: u64,
        expires_utc: u64,
        calls: Calls,
        cost_limit_microunits: u64,
    ) -> Option<Self> {
        let duration = expires_utc.checked_sub(issued_utc)?;
        (1..=MAX_APPROVAL_SECONDS)
            .contains(&duration)
            .then(|| Self {
                bind,
                summary,
                inventory,
                provider,
                intent,
                inputs,
                issued_utc,
                expires_utc,
                calls,
                cost_limit_microunits,
            })
    }
}

/// Future host adapters implement this interface. This module contains none.
/// Inputs cannot include disk locations and an adapter must cap its wire read.
pub trait AdviceProvider {
    fn identity(&self) -> &ProviderId;
    fn advertised_upper_cost_microunits(&self) -> u64;
    fn request(&mut self, structured: &AdviceRequest<'_>) -> Result<Vec<u8>, ProviderFailure>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderFailure;

#[derive(Debug, Serialize)]
pub struct AdviceRequest<'a> {
    pub schema_version: u8,
    pub catalog_revision: &'a str,
    pub profile: Profile,
    pub output: OutputKind,
    pub summary: StructuredSummary,
    pub inventory: CatalogInventory,
    pub offline_baseline: Recipe,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireProposal {
    schema_version: u8,
    catalog_revision: String,
    profile: Profile,
    recipe: Recipe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    OfflineDefault,
    InvalidSummary,
    ApprovalUnavailable,
    ApprovalMismatch,
    ProviderUnavailable,
    BudgetExceeded,
    InvalidReply,
    SameAsOffline,
    CandidateForComparison,
}

/// Neither variant denotes artifact creation, an approved placement, quality
/// acceptance or authorization to publish. Future evidence must bind actual
/// baseline/candidate artifacts independently to source, settings and assets.
#[derive(Debug, PartialEq, Eq)]
pub struct AdviceDecision {
    pub binding: AdviceBinding,
    pub baseline: Recipe,
    pub candidate: Option<Recipe>,
    pub calls_made: u8,
    pub outcome: Outcome,
}

pub fn advise(
    summary: StructuredSummary,
    inventory: CatalogInventory,
    job: AdviceBinding,
    mut now_utc: impl FnMut() -> u64,
    approval: Option<HostApproval>,
    provider: Option<&mut dyn AdviceProvider>,
) -> AdviceDecision {
    let baseline = offline(summary, inventory, &job);
    let finish = |outcome, candidate, calls_made| AdviceDecision {
        binding: job.clone(),
        baseline,
        candidate,
        calls_made,
        outcome,
    };
    if !summary.valid() {
        return finish(Outcome::InvalidSummary, None, 0);
    }
    let Some(grant) = approval else {
        return finish(Outcome::OfflineDefault, None, 0);
    };
    let mut active = || {
        let now = now_utc();
        grant.issued_utc <= now && now < grant.expires_utc
    };
    if !active() {
        return finish(Outcome::ApprovalUnavailable, None, 0);
    }
    if grant.intent != Intent::LayoutAdvice
        || grant.inputs != InputClass::StructuredSummaryOnly
        || grant.bind != job
        || grant.summary != summary
        || grant.inventory != inventory
    {
        return finish(Outcome::ApprovalMismatch, None, 0);
    }
    let Some(provider) = provider else {
        return finish(Outcome::ProviderUnavailable, None, 0);
    };
    if provider.identity() != &grant.provider {
        return finish(Outcome::ApprovalMismatch, None, 0);
    }
    let calls = grant.calls.number();
    if provider
        .advertised_upper_cost_microunits()
        .checked_mul(u64::from(calls))
        .is_none_or(|cost| cost > grant.cost_limit_microunits)
    {
        return finish(Outcome::BudgetExceeded, None, 0);
    }
    let request = AdviceRequest {
        schema_version: 1,
        catalog_revision: &job.catalog.0,
        profile: job.profile,
        output: job.output,
        summary,
        inventory,
        offline_baseline: baseline,
    };
    for made in 1..=calls {
        if !active() {
            return finish(Outcome::ApprovalUnavailable, None, made - 1);
        }
        let Ok(bytes) = provider.request(&request) else {
            // No automatic replacement provider or retries for ambiguous failures.
            return finish(Outcome::ProviderUnavailable, None, made);
        };
        if bytes.len() > MAX_REPLY_BYTES {
            continue;
        }
        let Ok(wire) = serde_json::from_slice::<WireProposal>(&bytes) else {
            continue;
        };
        if wire.schema_version != 1
            || wire.catalog_revision != job.catalog.0
            || wire.profile != job.profile
            || !compatible(wire.recipe, summary, inventory, &job)
        {
            continue;
        }
        if wire.recipe == baseline {
            return finish(Outcome::SameAsOffline, None, made);
        }
        return finish(Outcome::CandidateForComparison, Some(wire.recipe), made);
    }
    finish(Outcome::InvalidReply, None, calls)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::VecDeque;

    fn binding() -> AdviceBinding {
        AdviceBinding {
            manuscript: Digest::parse(&"a".repeat(64)).unwrap(),
            catalog: Digest::parse(&"b".repeat(64)).unwrap(),
            rights_selection: Digest::parse(&"c".repeat(64)).unwrap(),
            output: OutputKind::ReflowableEpub,
            profile: Profile::PlotForward,
        }
    }
    const SUMMARY: StructuredSummary = StructuredSummary {
        script: ScriptMix::Cjk,
        chapters: 3,
        dialogue_share_bp: 3100,
        has_explicit_system_blocks: true,
        has_notes: false,
    };
    const INVENTORY: CatalogInventory = CatalogInventory {
        enabled_structures: [Some(StructureId::FolioQuiet), None, None, None, None, None],
        has_bound_plate: true,
        has_approved_paper_fiber: true,
    };

    struct Mock {
        id: ProviderId,
        cost: u64,
        replies: VecDeque<Result<Vec<u8>, ProviderFailure>>,
        requests: Vec<Value>,
    }
    impl AdviceProvider for Mock {
        fn identity(&self) -> &ProviderId {
            &self.id
        }
        fn advertised_upper_cost_microunits(&self) -> u64 {
            self.cost
        }
        fn request(&mut self, r: &AdviceRequest<'_>) -> Result<Vec<u8>, ProviderFailure> {
            self.requests.push(serde_json::to_value(r).unwrap());
            self.replies
                .pop_front()
                .expect("unexpected extra mock call")
        }
    }
    fn mocked(items: Vec<Result<Vec<u8>, ProviderFailure>>) -> Mock {
        Mock {
            id: ProviderId::new("mock", "local-1").unwrap(),
            cost: 3,
            replies: items.into(),
            requests: vec![],
        }
    }
    fn approval(job: AdviceBinding, p: &Mock, calls: Calls) -> HostApproval {
        HostApproval::for_confirmed_request(
            job,
            SUMMARY,
            INVENTORY,
            p.id.clone(),
            Intent::LayoutAdvice,
            InputClass::StructuredSummaryOnly,
            100,
            200,
            calls,
            6,
        )
        .unwrap()
    }
    fn response(job: &AdviceBinding) -> Value {
        json!({"schema_version":1,"catalog_revision":job.catalog.0,"profile":job.profile,
            "recipe":{"structure_id":"folio-quiet","motif":"linen","dialogue":"plain","system":"panel","paper":"approved_fiber",
                      "plate":"keep_bound_plate","cover":"typographic"}})
    }

    #[test]
    fn offline_by_default_and_wrong_identity_scope_expiry_or_budget_are_zero_calls() {
        let job = binding();
        let mut p = mocked(vec![]);
        let f = advise(SUMMARY, INVENTORY, job.clone(), || 150, None, Some(&mut p));
        assert_eq!(f.outcome, Outcome::OfflineDefault);
        assert_eq!(f.binding, job);
        let mut bad = approval(job.clone(), &p, Calls::One);
        bad.intent = Intent::GenerateImage;
        assert_eq!(
            advise(
                SUMMARY,
                INVENTORY,
                job.clone(),
                || 150,
                Some(bad),
                Some(&mut p)
            )
            .outcome,
            Outcome::ApprovalMismatch
        );
        let mut bad = approval(job.clone(), &p, Calls::One);
        bad.provider = ProviderId::new("mock", "another-model").unwrap();
        assert_eq!(
            advise(
                SUMMARY,
                INVENTORY,
                job.clone(),
                || 150,
                Some(bad),
                Some(&mut p)
            )
            .outcome,
            Outcome::ApprovalMismatch
        );
        let mut bad = approval(job.clone(), &p, Calls::One);
        bad.bind.rights_selection = Digest::parse(&"d".repeat(64)).unwrap();
        assert_eq!(
            advise(
                SUMMARY,
                INVENTORY,
                job.clone(),
                || 150,
                Some(bad),
                Some(&mut p)
            )
            .outcome,
            Outcome::ApprovalMismatch
        );
        let expired = approval(job.clone(), &p, Calls::One);
        assert_eq!(
            advise(
                SUMMARY,
                INVENTORY,
                job.clone(),
                || 200,
                Some(expired),
                Some(&mut p)
            )
            .outcome,
            Outcome::ApprovalUnavailable
        );
        let capped = approval(job.clone(), &p, Calls::Two);
        p.cost = 4;
        assert_eq!(
            advise(SUMMARY, INVENTORY, job, || 150, Some(capped), Some(&mut p)).outcome,
            Outcome::BudgetExceeded
        );
        assert!(p.requests.is_empty());
    }

    #[test]
    fn two_explicit_attempts_keep_the_same_source_baseline_and_never_send_manuscript_identity() {
        let job = binding();
        let mut bad = response(&job);
        bad["recipe"]["css"] = json!("http://invalid.example/");
        let good = response(&job);
        let mut p = mocked(vec![
            Ok(serde_json::to_vec(&bad).unwrap()),
            Ok(serde_json::to_vec(&good).unwrap()),
        ]);
        let permit = approval(job.clone(), &p, Calls::Two);
        let result = advise(
            SUMMARY,
            INVENTORY,
            job.clone(),
            || 150,
            Some(permit),
            Some(&mut p),
        );
        assert_eq!(result.outcome, Outcome::CandidateForComparison);
        assert_eq!(result.calls_made, 2);
        assert_eq!(result.baseline, offline(SUMMARY, INVENTORY, &job));
        assert_eq!(result.candidate.unwrap().motif, Motif::Linen);
        assert_eq!(p.requests[0], p.requests[1]);
        let disclosed = p.requests[0].to_string();
        assert!(!disclosed.contains(&job.manuscript.0));
        assert!(!disclosed.contains(&job.rights_selection.0));
        assert!(!disclosed.contains("http"));
    }

    #[test]
    fn one_approved_call_fails_closed_for_incompatible_or_unknown_fields() {
        let job = binding();
        let valid = response(&job);
        for denied in [
            {
                let mut r = valid.clone();
                r["approved"] = json!(true);
                r
            },
            {
                let mut r = valid.clone();
                r["catalog_revision"] = json!("stale");
                r
            },
            {
                let mut r = valid.clone();
                r["recipe"]["cover"] = json!("inset_approved_art");
                r
            },
        ] {
            let mut p = mocked(vec![Ok(serde_json::to_vec(&denied).unwrap())]);
            let permit = approval(job.clone(), &p, Calls::One);
            let result = advise(
                SUMMARY,
                INVENTORY,
                job.clone(),
                || 150,
                Some(permit),
                Some(&mut p),
            );
            assert_eq!(result.outcome, Outcome::InvalidReply);
            assert_eq!(result.calls_made, 1);
            assert!(result.candidate.is_none());
        }
        let mut p = mocked(vec![Err(ProviderFailure)]);
        let permit = approval(job.clone(), &p, Calls::Two);
        let result = advise(SUMMARY, INVENTORY, job, || 150, Some(permit), Some(&mut p));
        assert_eq!(result.outcome, Outcome::ProviderUnavailable);
        assert_eq!(result.calls_made, 1);
        assert!(result.candidate.is_none());
    }

    #[test]
    fn a_geometry_summary_change_or_expiry_before_retry_is_not_authorized() {
        let job = binding();
        let mut no_calls = mocked(vec![]);
        let permit = approval(job.clone(), &no_calls, Calls::Two);
        let altered = StructuredSummary {
            chapters: 5,
            ..SUMMARY
        };
        let refused = advise(
            altered,
            INVENTORY,
            job.clone(),
            || 150,
            Some(permit),
            Some(&mut no_calls),
        );
        assert_eq!(refused.outcome, Outcome::ApprovalMismatch);
        assert!(no_calls.requests.is_empty());

        let mut one_call = mocked(vec![Ok(b"not json".to_vec())]);
        let permit = approval(job.clone(), &one_call, Calls::Two);
        let mut times = [150, 150, 200].into_iter();
        let refused = advise(
            SUMMARY,
            INVENTORY,
            job,
            || times.next().expect("no third attempt"),
            Some(permit),
            Some(&mut one_call),
        );
        assert_eq!(refused.outcome, Outcome::ApprovalUnavailable);
        assert_eq!(refused.calls_made, 1);
        assert!(refused.candidate.is_none());
    }
}
