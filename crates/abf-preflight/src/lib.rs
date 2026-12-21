//! # abf-preflight —— 出版前体检中心
//!
//! Diagnostic & Fix Bus：全部检查器产出统一 [`Diagnostic`]，汇总至 [`PreflightCenter`]，
//! **绿灯全亮才签发**（无 error 即 `ready`）。可自动修复项由 [`FixBus`] 汇总为结构化
//! 修复清单，交由底层执行。

pub mod center;
pub mod checks;
pub mod compat;
pub mod compat_evidence;
pub mod diagnostic;
pub mod fix;
pub mod quality;

pub use center::{FixBus, GateReport, GateSummary, PreflightCenter};
pub use checks::{run as run_checks, PreflightOptions};
pub use compat::{
    analyze as analyze_compat, analyze_with_evidence as analyze_compat_with_evidence, CompatCell,
    CompatLocation, CompatMatrix, CompatRow, CompatScope, CompatStatus, FeatureFlags,
    ReaderProfile,
};
pub use compat_evidence::{
    default_reader_targets, CompatEvidence, CompatEvidenceError, FixtureMethod,
    ReaderFixtureObservation, ReaderTarget, ReaderWorkflow, READERS as READER_CATALOG,
};
pub use diagnostic::{Diagnostic, Location, Severity, SuggestedFix};
pub use fix::{FixBusExec, FixOutcome};

pub use quality::{
    evaluate_quality_review, AccessibilityCheck, AccessibilityEvidence, BoundEvidence,
    CandidateKind, CheckOutcome, InternalReviewReadiness, ManualCriterion, ManualFixtureReview,
    QualityCriterionResult, QualityCriterionStatus, QualityDossier, QualityEvidenceError,
    QualityReviewInput, ReviewSubject,
};
