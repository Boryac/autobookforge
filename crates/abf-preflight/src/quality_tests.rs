use super::*;
use crate::{
    analyze_compat, analyze_compat_with_evidence, FeatureFlags, FixtureMethod, PreflightCenter,
    PreflightOptions, ReaderFixtureObservation,
};
use abf_ir::{Block, Book, BookMeta, Chapter};

fn subject() -> ReviewSubject {
    ReviewSubject {
        kind: CandidateKind::Template,
        item_id: "test-template".into(),
        item_revision: "3".into(),
        sample_id: "synthetic-fixture".into(),
        sample_revision: "run-42".into(),
    }
}

fn book() -> Book {
    let mut b = Book::new(BookMeta {
        title: "测试书".into(),
        ..Default::default()
    });
    let mut chapter = Chapter::new("ch1", "第一章");
    chapter.push(Block::heading(1, "第一章"));
    chapter.push(Block::paragraph("这是出版测试正文。"));
    b.push(chapter);
    b
}

fn target(reader: &str) -> ReaderTarget {
    ReaderTarget {
        reader_id: reader.into(),
        version: Some("synthetic-build".into()),
        platform: Some("instrumented test platform".into()),
        workflow: ReaderWorkflow::NativeEpub,
    }
}

fn dossier_input() -> QualityReviewInput {
    let subject = subject();
    let b = book();
    let targets = [target("apple-books"), target("kobo")];
    let observations: Vec<_> = targets
        .iter()
        .map(|t| ReaderFixtureObservation {
            target: t.clone(),
            feature: "epub3".into(),
            fixture_id: subject.sample_id.clone(),
            observation_id: format!("record-{}", t.reader_id),
            method: FixtureMethod::ReportedReaderApp,
            status: CompatStatus::Pass,
            notes: "Synthetic run completed".into(),
        })
        .collect();
    let checks: Vec<_> = REQUIRED_A11Y
        .iter()
        .map(|&id| AccessibilityCheck {
            id: id.into(),
            detail: "Synthetic test check".into(),
            status: if matches!(id, "structure.reading_order" | "media.images") {
                CheckOutcome::Warn
            } else {
                CheckOutcome::Pass
            },
        })
        .collect();
    let manual_reviews = [
        ManualCriterion::ReadingOrder,
        ManualCriterion::ImageAlternatives,
        ManualCriterion::TemplateLayout,
    ]
    .into_iter()
    .map(|criterion| ManualFixtureReview {
        subject: subject.clone(),
        criterion,
        reviewer: "independent-reader".into(),
        record_id: format!("manual-{}", criterion.code()),
        outcome: CheckOutcome::Pass,
        notes: "Synthetic fixture inspected against named criterion".into(),
    })
    .collect();
    QualityReviewInput {
        subject: subject.clone(),
        submitted_by: "template-author".into(),
        reader_targets: targets.to_vec(),
        required_features: vec!["epub3".into()],
        preflight: Some(BoundEvidence {
            subject: subject.clone(),
            record_id: "preflight-run".into(),
            report: PreflightCenter::run(&b, &PreflightOptions::default()),
        }),
        compatibility: Some(BoundEvidence {
            subject: subject.clone(),
            record_id: "compatibility-run".into(),
            report: analyze_compat_with_evidence(
                &b,
                FeatureFlags::detect(&b),
                &targets,
                &observations,
            )
            .unwrap(),
        }),
        accessibility: Some(BoundEvidence {
            subject,
            record_id: "accessibility-run".into(),
            report: AccessibilityEvidence {
                passed: checks.len() - 2,
                warnings: 2,
                failures: 0,
                checks,
            },
        }),
        manual_reviews,
    }
}

#[test]
fn missing_records_stay_pending_and_do_not_make_a_claim() {
    let mut input = dossier_input();
    input.preflight = None;
    input.accessibility = None;
    input.compatibility = None;
    input.manual_reviews.clear();
    let evaluation = evaluate_quality_review(&input).unwrap();
    assert_eq!(
        evaluation.readiness,
        InternalReviewReadiness::PendingEvidence
    );
    assert!(evaluation
        .criteria
        .iter()
        .all(|r| r.status == QualityCriterionStatus::Missing));
    let json = serde_json::to_value(evaluation).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json["scope"].as_str().unwrap().contains("No certification"));
}

#[test]
fn exact_bound_reports_and_independent_manual_records_are_review_ready_not_certified() {
    let input = dossier_input();
    let evaluation = evaluate_quality_review(&input).unwrap();
    assert_eq!(
        evaluation.readiness,
        InternalReviewReadiness::ReadyForInternalReview
    );
    assert!(evaluation
        .criteria
        .iter()
        .all(|r| r.status == QualityCriterionStatus::Pass));
    assert_eq!(
        evaluation
            .criteria
            .iter()
            .filter(|r| r.target.is_some())
            .count(),
        2
    );
    let mut wire = serde_json::to_value(input).unwrap();
    // Ignore the exporter legal-facing flag and accept the wire fields it emits.
    wire["accessibility"]["report"]["compliant"] = serde_json::json!(false);
    wire["accessibility"]["report"]["standard"] = serde_json::json!("named test dataset");
    assert_eq!(
        evaluate_quality_review(&serde_json::from_value(wire).unwrap())
            .unwrap()
            .readiness,
        InternalReviewReadiness::ReadyForInternalReview
    );
}

#[test]
fn fails_are_specific_and_not_masked_by_summary_or_manual_pass() {
    let mut input = dossier_input();
    let report = &mut input.accessibility.as_mut().unwrap().report;
    report
        .checks
        .iter_mut()
        .find(|c| c.id == "color.text")
        .unwrap()
        .status = CheckOutcome::Fail;
    let preflight = &mut input.preflight.as_mut().unwrap().report;
    preflight.diagnostics.push(crate::Diagnostic::new(
        Severity::Error,
        "FixtureFault",
        "synthetic fault",
        Location::doc("sample").with_node("ch1:2"),
    ));
    let compat = &mut input.compatibility.as_mut().unwrap().report;
    compat.rows[0].cells[1].status = CompatStatus::Fail;
    input.manual_reviews[2].outcome = CheckOutcome::Fail;
    let report = evaluate_quality_review(&input).unwrap();
    assert_eq!(report.readiness, InternalReviewReadiness::NeedsRemediation);
    for code in [
        "accessibility.color.text",
        "preflight.FixtureFault",
        "compatibility.epub3",
        "manual.template_layout",
    ] {
        assert!(
            report
                .criteria
                .iter()
                .any(|r| r.code == code && r.status == QualityCriterionStatus::Failed),
            "{code}"
        );
    }
    assert_eq!(
        report
            .criteria
            .iter()
            .find(|r| r.code == "preflight.FixtureFault")
            .unwrap()
            .location
            .as_ref()
            .unwrap()
            .node
            .as_deref(),
        Some("ch1:2")
    );
}

#[test]
fn excludes_unverified_fixtures_same_submitter_and_stale_revisions() {
    let mut input = dossier_input();
    input.manual_reviews[0].reviewer = "TEMPLATE-AUTHOR".into();
    input.preflight.as_mut().unwrap().subject.item_revision = "2".into();
    input.compatibility.as_mut().unwrap().report = analyze_compat(&book(), FeatureFlags::default());
    let report = evaluate_quality_review(&input).unwrap();
    assert_eq!(report.readiness, InternalReviewReadiness::PendingEvidence);
    assert!(report
        .criteria
        .iter()
        .any(|r| r.code == "accessibility.structure.reading_order"
            && r.status == QualityCriterionStatus::NeedsReview));
    assert!(report
        .criteria
        .iter()
        .any(|r| r.code == "preflight.report" && r.status == QualityCriterionStatus::NeedsReview));
    assert!(report
        .criteria
        .iter()
        .any(|r| r.code == "compatibility.target" && r.status == QualityCriterionStatus::Missing));
}

#[test]
fn declared_feature_gaps_keep_an_otherwise_ready_dossier_pending() {
    let mut input = dossier_input();
    input.required_features.push("ruby".into());
    let report = evaluate_quality_review(&input).unwrap();
    assert_eq!(report.readiness, InternalReviewReadiness::PendingEvidence);
    assert!(report
        .criteria
        .iter()
        .any(|r| r.code == "compatibility.ruby" && r.status == QualityCriterionStatus::Missing));
}
