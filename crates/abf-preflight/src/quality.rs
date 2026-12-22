//! Offline evidence dossier for internal marketplace review. This module only
//! evaluates supplied records. It cannot issue, publish or approve anything.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::{
    CompatEvidence, CompatMatrix, CompatStatus, GateReport, Location, ReaderTarget, ReaderWorkflow,
    Severity, READER_CATALOG,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    Template,
    Skill,
    Asset,
}

/// A reviewed product revision and the specific reference artifact used for checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewSubject {
    pub kind: CandidateKind,
    pub item_id: String,
    pub item_revision: String,
    pub sample_id: String,
    pub sample_revision: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundEvidence<T> {
    pub subject: ReviewSubject,
    pub record_id: String,
    pub report: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    Pass,
    Warn,
    Fail,
    Unknown,
}

/// Wire-compatible with the relevant fields of abf-export A11yReport. Legal
/// language and summary flags are not taken as evidence of readiness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityEvidence {
    pub checks: Vec<AccessibilityCheck>,
    pub passed: usize,
    pub warnings: usize,
    pub failures: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityCheck {
    pub id: String,
    pub status: CheckOutcome,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualCriterion {
    ReadingOrder,
    ImageAlternatives,
    TemplateLayout,
    SkillSafetyAndOutput,
    AssetProvenanceAndDisplay,
}

impl ManualCriterion {
    fn code(self) -> &'static str {
        match self {
            Self::ReadingOrder => "manual.reading_order",
            Self::ImageAlternatives => "manual.image_alternatives",
            Self::TemplateLayout => "manual.template_layout",
            Self::SkillSafetyAndOutput => "manual.skill_safety_and_output",
            Self::AssetProvenanceAndDisplay => "manual.asset_provenance_and_display",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualFixtureReview {
    pub subject: ReviewSubject,
    pub criterion: ManualCriterion,
    pub reviewer: String,
    pub record_id: String,
    pub outcome: CheckOutcome,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualityReviewInput {
    pub subject: ReviewSubject,
    pub submitted_by: String,
    #[serde(default)]
    pub reader_targets: Vec<ReaderTarget>,
    #[serde(default)]
    pub required_features: Vec<String>,
    pub preflight: Option<BoundEvidence<GateReport>>,
    pub accessibility: Option<BoundEvidence<AccessibilityEvidence>>,
    pub compatibility: Option<BoundEvidence<CompatMatrix>>,
    #[serde(default)]
    pub manual_reviews: Vec<ManualFixtureReview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityCriterionStatus {
    Pass,
    Missing,
    NeedsReview,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalReviewReadiness {
    ReadyForInternalReview,
    PendingEvidence,
    NeedsRemediation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QualityCriterionResult {
    pub code: String,
    pub status: QualityCriterionStatus,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ReaderTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QualityDossier {
    pub schema_version: u8,
    pub subject: ReviewSubject,
    pub readiness: InternalReviewReadiness,
    pub criteria: Vec<QualityCriterionResult>,
    pub scope: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QualityEvidenceError {
    #[error("candidate, sample, revision and submitter identifiers must be nonempty and bounded")]
    InvalidSubject,
    #[error("evidence exceeds the supported dossier size")]
    EvidenceLimit,
}

/// Build a deterministic read-only internal evidence report. A ready result
/// means evidence is complete for review, not that any outside party verified it.
pub fn evaluate_quality_review(
    input: &QualityReviewInput,
) -> Result<QualityDossier, QualityEvidenceError> {
    if ![
        &input.subject.item_id,
        &input.subject.item_revision,
        &input.subject.sample_id,
        &input.subject.sample_revision,
        &input.submitted_by,
    ]
    .into_iter()
    .all(|s| label(s, 256))
    {
        return Err(QualityEvidenceError::InvalidSubject);
    }
    if input.reader_targets.len() > 40
        || input.required_features.len() > 9
        || input.manual_reviews.len() > 64
        || input
            .preflight
            .as_ref()
            .is_some_and(|e| e.report.diagnostics.len() > 1000)
        || input
            .accessibility
            .as_ref()
            .is_some_and(|e| e.report.checks.len() > 1000)
        || input.compatibility.as_ref().is_some_and(|e| {
            e.report.readers.len() > 40
                || e.report.rows.len() > 32
                || e.report.rows.iter().any(|row| row.cells.len() > 40)
        })
    {
        return Err(QualityEvidenceError::EvidenceLimit);
    }

    let mut criteria = Vec::new();
    let manual_passed = check_manual(input, &mut criteria);
    check_preflight(input, &mut criteria);
    check_accessibility(input, &manual_passed, &mut criteria);
    check_compatibility(input, &mut criteria);
    let readiness = if criteria
        .iter()
        .any(|c| c.status == QualityCriterionStatus::Failed)
    {
        InternalReviewReadiness::NeedsRemediation
    } else if criteria
        .iter()
        .any(|c| c.status != QualityCriterionStatus::Pass)
    {
        InternalReviewReadiness::PendingEvidence
    } else {
        InternalReviewReadiness::ReadyForInternalReview
    };
    Ok(QualityDossier { schema_version:1, subject:input.subject.clone(), readiness, criteria,
        scope:"Internal review only. Supplied evidence is not independently authenticated. No certification, compliance determination or approval is issued." })
}

fn label(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.trim() == s && !s.chars().any(char::is_control)
}

fn result(
    code: impl Into<String>,
    status: QualityCriterionStatus,
    detail: impl Into<String>,
) -> QualityCriterionResult {
    QualityCriterionResult {
        code: code.into(),
        status,
        detail: detail.into(),
        record_id: None,
        target: None,
        location: None,
    }
}

fn bound<'a, T>(
    evidence: Option<&'a BoundEvidence<T>>,
    subject: &ReviewSubject,
    code: &str,
    criteria: &mut Vec<QualityCriterionResult>,
) -> Option<&'a BoundEvidence<T>> {
    match evidence {
        None => {
            criteria.push(result(
                code,
                QualityCriterionStatus::Missing,
                "No evidence supplied",
            ));
            None
        }
        Some(e) if &e.subject != subject || !label(&e.record_id, 256) => {
            criteria.push(result(code, QualityCriterionStatus::NeedsReview, "Evidence must match the exact candidate and sample revisions and include a record ID"));
            None
        }
        Some(e) => Some(e),
    }
}

fn check_manual(
    input: &QualityReviewInput,
    criteria: &mut Vec<QualityCriterionResult>,
) -> Vec<ManualCriterion> {
    use QualityCriterionStatus as S;
    let specific = match input.subject.kind {
        CandidateKind::Template => ManualCriterion::TemplateLayout,
        CandidateKind::Skill => ManualCriterion::SkillSafetyAndOutput,
        CandidateKind::Asset => ManualCriterion::AssetProvenanceAndDisplay,
    };
    let mut passed = Vec::new();
    for required in [
        ManualCriterion::ReadingOrder,
        ManualCriterion::ImageAlternatives,
        specific,
    ] {
        let mut matches = input
            .manual_reviews
            .iter()
            .filter(|r| r.criterion == required && r.subject == input.subject);
        let Some(record) = matches.next() else {
            criteria.push(result(
                required.code(),
                S::Missing,
                "No matching manual fixture review for these revisions",
            ));
            continue;
        };
        let mut row = if matches.next().is_some() {
            result(
                required.code(),
                S::NeedsReview,
                "Conflicting or duplicate records; supply one named review per criterion",
            )
        } else if !label(&record.reviewer, 256)
            || !label(&record.record_id, 256)
            || record.notes.trim().is_empty()
            || record.reviewer.to_lowercase() == input.submitted_by.to_lowercase()
        {
            result(required.code(),S::NeedsReview,"Record needs an identified reviewer different from the submitter, a record ID, and observations")
        } else {
            let state = match record.outcome {
                CheckOutcome::Pass => S::Pass,
                CheckOutcome::Fail => S::Failed,
                CheckOutcome::Warn => S::NeedsReview,
                CheckOutcome::Unknown => S::Missing,
            };
            result(
                required.code(),
                state,
                format!("Reported by {}: {}", record.reviewer, record.notes),
            )
        };
        if label(&record.record_id, 256) {
            row.record_id = Some(record.record_id.clone());
        }
        if row.status == S::Pass {
            passed.push(required);
        }
        criteria.push(row);
    }
    passed
}

fn check_preflight(input: &QualityReviewInput, criteria: &mut Vec<QualityCriterionResult>) {
    use QualityCriterionStatus as S;
    let Some(e) = bound(
        input.preflight.as_ref(),
        &input.subject,
        "preflight.report",
        criteria,
    ) else {
        return;
    };
    let report = &e.report;
    let mut summary = [0usize; 3];
    for diagnostic in &report.diagnostics {
        let (status, count) = match diagnostic.severity {
            Severity::Error => (S::Failed, 0),
            Severity::Warning => (S::NeedsReview, 1),
            Severity::Info => (S::Pass, 2),
        };
        summary[count] += 1;
        if status != S::Pass {
            let mut row = result(
                format!("preflight.{}", diagnostic.code),
                status,
                &diagnostic.message,
            );
            row.location = Some(diagnostic.location.clone());
            row.record_id = Some(e.record_id.clone());
            criteria.push(row);
        }
    }
    let consistent = summary
        == [
            report.summary.errors,
            report.summary.warnings,
            report.summary.infos,
        ]
        && report.ready == (summary[0] == 0)
        && report.summary.auto_fixable
            == report.diagnostics.iter().filter(|d| d.auto_fixable).count();
    let mut row = result(
        "preflight.report",
        if consistent { S::Pass } else { S::NeedsReview },
        if consistent {
            "Automatic preflight summary checked"
        } else {
            "Preflight summary contradicts its diagnostics"
        },
    );
    row.record_id = Some(e.record_id.clone());
    criteria.push(row);
}

const REQUIRED_A11Y: &[&str] = &[
    "doc.lang",
    "doc.title",
    "structure.chapters",
    "structure.headings",
    "navigation.toc",
    "navigation.landmarks",
    "structure.reading_order",
    "media.images",
    "type.readability",
    "color.text",
    "color.muted",
    "color.accent",
];

fn check_accessibility(
    input: &QualityReviewInput,
    manual: &[ManualCriterion],
    criteria: &mut Vec<QualityCriterionResult>,
) {
    use QualityCriterionStatus as S;
    let Some(e) = bound(
        input.accessibility.as_ref(),
        &input.subject,
        "accessibility.report",
        criteria,
    ) else {
        return;
    };
    let report = &e.report;
    let mut counts = [0usize; 3];
    let mut covered = BTreeSet::new();
    let mut unique = true;
    let mut unknown = false;
    for check in &report.checks {
        // Invalid colors may legitimately emit several color.parse errors.
        if !covered.insert(check.id.as_str()) && check.id != "color.parse" {
            unique = false;
        }
        let (status, detail) = match check.status {
            CheckOutcome::Pass => {
                counts[0] += 1;
                (S::Pass, check.detail.clone())
            }
            CheckOutcome::Warn => {
                counts[1] += 1;
                let reviewer = match check.id.as_str() {
                    "structure.reading_order" => Some(ManualCriterion::ReadingOrder),
                    "media.images" => Some(ManualCriterion::ImageAlternatives),
                    _ => None,
                };
                if reviewer.is_some_and(|c| manual.contains(&c)) {
                    (
                        S::Pass,
                        "Automatic warning reviewed in the separate manual fixture record"
                            .to_string(),
                    )
                } else {
                    (S::NeedsReview, check.detail.clone())
                }
            }
            CheckOutcome::Fail => {
                counts[2] += 1;
                (S::Failed, check.detail.clone())
            }
            CheckOutcome::Unknown => {
                unknown = true;
                (S::Missing, check.detail.clone())
            }
        };
        let mut row = result(format!("accessibility.{}", check.id), status, detail);
        row.record_id = Some(e.record_id.clone());
        criteria.push(row);
    }
    for required in REQUIRED_A11Y {
        if !covered.contains(*required) {
            criteria.push(result(
                format!("accessibility.{required}"),
                S::Missing,
                "Required automatic check is missing",
            ));
        }
    }
    let consistent =
        unique && !unknown && counts == [report.passed, report.warnings, report.failures];
    let mut row = result(
        "accessibility.report",
        if consistent { S::Pass } else { S::NeedsReview },
        if consistent {
            "Automatic accessibility summary checked; not a compliance assertion"
        } else {
            "Accessibility report contains unknown, duplicate or inconsistent results"
        },
    );
    row.record_id = Some(e.record_id.clone());
    criteria.push(row);
}

fn check_compatibility(input: &QualityReviewInput, criteria: &mut Vec<QualityCriterionResult>) {
    use QualityCriterionStatus as S;
    let families: BTreeSet<_> = input
        .reader_targets
        .iter()
        .map(|t| t.reader_id.as_str())
        .collect();
    let distinct: BTreeSet<_> = input.reader_targets.iter().collect();
    if families.len() < 2
        || distinct.len() != input.reader_targets.len()
        || input.reader_targets.iter().any(|t| {
            !READER_CATALOG.iter().any(|(id, _, _)| *id == t.reader_id)
                || !t.version.as_ref().is_some_and(|v| label(v, 96))
                || !t.platform.as_ref().is_some_and(|v| label(v, 160))
                || t.workflow == ReaderWorkflow::Unspecified
        })
    {
        criteria.push(result("compatibility.targets",S::Missing,
            "Select exact versions, platforms and workflows for at least two distinct reader families"));
        return;
    }
    let Some(e) = bound(
        input.compatibility.as_ref(),
        &input.subject,
        "compatibility.report",
        criteria,
    ) else {
        return;
    };
    let matrix = &e.report;
    let mut features = BTreeSet::new();
    let mut target_keys = BTreeSet::new();
    let shape_ok = matrix.readers.iter().all(|profile| {
        profile
            .target
            .as_ref()
            .is_some_and(|target| profile.id == target.reader_id && target_keys.insert(target))
    }) && matrix.rows.iter().all(|row| {
        row.cells.len() == matrix.readers.len()
            && features.insert(row.feature.as_str())
            && crate::compat_evidence::FEATURE_IDS.contains(&row.feature.as_str())
    }) && features.contains("epub3");
    if !shape_ok {
        criteria.push(result("compatibility.report",S::NeedsReview,"Matrix lacks a baseline, has duplicate entries, or has unbound columns / malformed rows"));
        return;
    }

    let declared: BTreeSet<_> = input.required_features.iter().map(String::as_str).collect();
    if declared.len() != input.required_features.len()
        || declared
            .iter()
            .any(|f| !crate::compat_evidence::FEATURE_IDS.contains(f))
    {
        criteria.push(result(
            "compatibility.features",
            S::NeedsReview,
            "Feature requirements must be unique known reader features",
        ));
    }
    for available in declared {
        if !features.contains(available) {
            criteria.push(result(
                format!("compatibility.{available}"),
                S::Missing,
                "The declared feature is not covered by the supplied sample matrix",
            ));
        }
    }
    for required in &input.reader_targets {
        let index = matrix
            .readers
            .iter()
            .position(|r| r.target.as_ref() == Some(required));
        if let Some(index) = index {
            for feature in &matrix.rows {
                let cell = &feature.cells[index];
                let observation = match &cell.evidence {
                    CompatEvidence::ReportedFixture {
                        fixture_id,
                        observation_id,
                        ..
                    } if fixture_id == &input.subject.sample_id && label(observation_id, 256) => {
                        Some(observation_id)
                    }
                    _ => None,
                };
                let status = match (observation, cell.status) {
                    (Some(_), CompatStatus::Pass) => S::Pass,
                    (Some(_), CompatStatus::Fail) => S::Failed,
                    (Some(_), CompatStatus::Warn) => S::NeedsReview,
                    _ => S::Missing,
                };
                let detail = if observation.is_some() {
                    cell.note.clone()
                } else {
                    "No observed fixture matching this sample, reader version, platform, workflow and feature".to_string()
                };
                let mut row = result(format!("compatibility.{}", feature.feature), status, detail);
                row.record_id = observation.cloned();
                row.target = Some(required.clone());
                if let Some(source) = feature.locations.first() {
                    let base = Location::doc(&input.subject.sample_id)
                        .with_node(format!("{}:{}", source.chapter_id, source.block_index));
                    row.location = Some(match source.source_span {
                        Some(span) => base.with_span(span),
                        None => base,
                    });
                }
                criteria.push(row);
            }
        } else {
            let mut row = result(
                "compatibility.target",
                S::Missing,
                "No exact selected reader target in the matrix",
            );
            row.target = Some(required.clone());
            criteria.push(row);
        }
    }
}

#[cfg(test)]
#[path = "quality_tests.rs"]
mod tests;
