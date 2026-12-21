use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use abf_ir::{Block, Book, BookMeta, Chapter};
use abf_preflight::{
    analyze_compat_with_evidence, AccessibilityCheck, AccessibilityEvidence, BoundEvidence,
    CandidateKind, CheckOutcome, CompatStatus, FeatureFlags, FixtureMethod, ManualCriterion,
    ManualFixtureReview, PreflightCenter, PreflightOptions, QualityReviewInput,
    ReaderFixtureObservation, ReaderTarget, ReaderWorkflow, ReviewSubject,
};
use serde_json::{json, Value};

fn dossier() -> QualityReviewInput {
    let subject = ReviewSubject {
        kind: CandidateKind::Template,
        item_id: "template-fixture".into(),
        item_revision: "draft-3".into(),
        sample_id: "synthetic-sample".into(),
        sample_revision: "round-2".into(),
    };
    let mut book = Book::new(BookMeta {
        title: "Synthetic Dossier".into(),
        ..Default::default()
    });
    let mut chapter = Chapter::new("first", "First Chapter");
    chapter.push(Block::heading(1, "First Chapter"));
    chapter.push(Block::paragraph("Synthetic review fixture text."));
    book.push(chapter);
    let targets: Vec<_> = ["apple-books", "kobo"]
        .into_iter()
        .map(|id| ReaderTarget {
            reader_id: id.into(),
            version: Some("synthetic-build".into()),
            platform: Some("synthetic platform".into()),
            workflow: ReaderWorkflow::NativeEpub,
        })
        .collect();
    let observations: Vec<_> = targets
        .iter()
        .map(|target| ReaderFixtureObservation {
            target: target.clone(),
            feature: "epub3".into(),
            fixture_id: subject.sample_id.clone(),
            observation_id: format!("record-{}", target.reader_id),
            method: FixtureMethod::ReportedReaderApp,
            status: CompatStatus::Pass,
            notes: "Synthetic fixture only".into(),
        })
        .collect();
    let checks: Vec<_> = [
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
    ]
    .into_iter()
    .map(|id| AccessibilityCheck {
        id: id.into(),
        status: CheckOutcome::Pass,
        detail: "Synthetic automatic evidence".into(),
    })
    .collect();
    let manual_reviews = [
        ManualCriterion::ReadingOrder,
        ManualCriterion::ImageAlternatives,
        ManualCriterion::TemplateLayout,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, criterion)| ManualFixtureReview {
        subject: subject.clone(),
        criterion,
        reviewer: "synthetic-independent-reviewer".into(),
        record_id: format!("manual-{i}"),
        outcome: CheckOutcome::Pass,
        notes: "Synthetic independent record".into(),
    })
    .collect();
    QualityReviewInput {
        subject: subject.clone(),
        submitted_by: "synthetic-submitter".into(),
        reader_targets: targets.clone(),
        required_features: vec!["epub3".into()],
        preflight: Some(BoundEvidence {
            subject: subject.clone(),
            record_id: "preflight-fixture".into(),
            report: PreflightCenter::run(&book, &PreflightOptions::default()),
        }),
        accessibility: Some(BoundEvidence {
            subject: subject.clone(),
            record_id: "accessibility-fixture".into(),
            report: AccessibilityEvidence {
                passed: checks.len(),
                warnings: 0,
                failures: 0,
                checks,
            },
        }),
        compatibility: Some(BoundEvidence {
            subject,
            record_id: "compatibility-fixture".into(),
            report: analyze_compat_with_evidence(
                &book,
                FeatureFlags::detect(&book),
                &targets,
                &observations,
            )
            .unwrap(),
        }),
        manual_reviews,
    }
}

#[test]
fn quality_review_is_pending_failed_or_ready_without_issuing_certification() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("abf-quality-cli-{}-{now}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("input.json");
    let write = |value: Value| std::fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["quality-review", "input.json"])
            .args(args)
            .output()
            .unwrap()
    };
    let report = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(json["scope"].as_str().unwrap().contains("No certification"));
        assert!(json.get("badge").is_none());
        json
    };

    let ready = dossier();
    let mut pending = ready.clone();
    pending.compatibility = None;
    pending.manual_reviews[0].outcome = CheckOutcome::Unknown;
    write(json!({"schema_version":1,"evidence":pending}));
    assert_eq!(report(run(&[]))["readiness"], "pending_evidence");
    assert!(!root.join("dossier.json").exists());
    let mut failed = ready.clone();
    let a11y = &mut failed.accessibility.as_mut().unwrap().report;
    a11y.checks[0].status = CheckOutcome::Fail;
    a11y.passed -= 1;
    a11y.failures += 1;
    write(json!({"schema_version":1,"evidence":failed}));
    assert_eq!(report(run(&[]))["readiness"], "needs_remediation");

    write(json!({"schema_version":2,"evidence":ready}));
    assert!(!run(&["--out", "dossier.json"]).status.success());
    assert!(!root.join("dossier.json").exists());
    write(json!({"schema_version":1,"evidence":ready}));
    let input_before = std::fs::read(&file).unwrap();
    assert!(!run(&["--out", "report.svg"]).status.success());
    assert!(!root.join("report.svg").exists());
    let dossier = report(run(&["--out", "dossier.json"]));
    assert_eq!(dossier["readiness"], "ready_for_internal_review");
    assert!(dossier["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .all(|criterion| criterion["status"] == "pass"));
    let dossier_file = root.join("dossier.json");
    let bytes = std::fs::read(&dossier_file).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), dossier);
    assert!(!run(&["--out", "dossier.json"]).status.success());
    assert!(!run(&["--out", "input.json"]).status.success());
    assert_eq!(std::fs::read(dossier_file).unwrap(), bytes);
    assert_eq!(std::fs::read(&file).unwrap(), input_before);

    std::fs::write(&file, vec![b' '; 4 * 1024 * 1024 + 1]).unwrap();
    assert!(!run(&["--out", "oversize.json"]).status.success());
    assert!(!root.join("oversize.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}
