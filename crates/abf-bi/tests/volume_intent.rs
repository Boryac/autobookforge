use abf_bi::{analyze, analyze_volume_intent, VolumeIntentStatus, VolumeIssueKind};
use abf_ir::{Block, Book, BookMeta, Chapter, Span};

fn book(ids: &[&str]) -> Book {
    let mut b = Book::new(BookMeta::default());
    for &id in ids {
        b.push(Chapter::new(id, id));
    }
    b
}

#[test]
fn multiple_exact_author_declarations_form_read_only_contiguous_ranges() {
    let mut b = book(&["a", "b", "c", "d", "e"]);
    b.chapters[0].push(Block::heading(1, "First"));
    let mut first = Block::paragraph("【分卷】secret raw editorial label");
    first.span = Some(Span::new(12, 80));
    b.chapters[0].push(first);
    b.chapters[2].push(Block::paragraph("【分卷】Second"));
    b.chapters[4].push(Block::paragraph("【分卷】Third"));
    let before = format!("{b:?}");
    let analysis = analyze(&b);
    let r = &analysis.editorial.volume_intent;
    assert_eq!(r.status, VolumeIntentStatus::Preview);
    assert_eq!(
        r.volumes
            .iter()
            .map(|v| v.chapter_count)
            .collect::<Vec<_>>(),
        vec![2, 2, 1]
    );
    assert_eq!(r.volumes[0].declaration.block_index, Some(1));
    assert_eq!(
        r.volumes[0].declaration.source_span,
        Some(Span::new(12, 80))
    );
    assert_eq!(r.volumes[2].last_chapter.chapter_id, "e");
    assert!(!format!("{r:?}").contains("secret"));
    assert_eq!(format!("{b:?}"), before);
}

#[test]
fn detached_duplicate_and_unnamed_markers_require_review_without_partial_plan() {
    let mut b = book(&["a", "b", "c", "d"]);
    b.chapters[0].push(Block::paragraph("【分卷】One"));
    b.chapters[0].push(Block::paragraph("【分卷】Other"));
    b.chapters[1].push(Block::paragraph("Body"));
    b.chapters[1].push(Block::paragraph("【分卷】Two"));
    b.chapters[2].push(Block::paragraph("【分卷】One"));
    b.chapters[3].push(Block::paragraph("【分卷】"));
    let r = analyze_volume_intent(&b);
    assert_eq!(r.status, VolumeIntentStatus::NeedsReview);
    assert!(r.volumes.is_empty());
    let kinds = r.issues.iter().map(|x| x.kind).collect::<Vec<_>>();
    assert_eq!(
        kinds,
        vec![
            VolumeIssueKind::DuplicateDeclarationInChapter,
            VolumeIssueKind::NotAtChapterStart,
            VolumeIssueKind::RepeatedLabel,
            VolumeIssueKind::InvalidLabel
        ]
    );
}

#[test]
fn no_inference_from_quoted_marker_and_late_first_marker_does_not_claim_coverage() {
    let mut b = book(&["a", "b"]);
    b.chapters[0].push(Block::dialogue("【分卷】not a declaration"));
    assert_eq!(
        analyze_volume_intent(&b).status,
        VolumeIntentStatus::NotDeclared
    );
    b.chapters[1].push(Block::paragraph("【分卷】Late"));
    let r = analyze_volume_intent(&b);
    assert_eq!(r.status, VolumeIntentStatus::NeedsReview);
    assert_eq!(r.issues[0].kind, VolumeIssueKind::MissingFirstDeclaration);
    b.chapters[1].id = "a".into();
    assert!(analyze_volume_intent(&b)
        .issues
        .iter()
        .any(|i| i.kind == VolumeIssueKind::DuplicateChapterIdentity));
}

#[test]
fn refuses_above_volume_cap_without_outputting_partial_ranges() {
    let ids = (0..33).map(|i| format!("ch-{i}")).collect::<Vec<_>>();
    let mut b = book(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    for (i, ch) in b.chapters.iter_mut().enumerate() {
        ch.push(Block::paragraph(format!("【分卷】Volume {i}")));
    }
    let r = analyze_volume_intent(&b);
    assert_eq!(r.status, VolumeIntentStatus::LimitExceeded);
    assert!(r.volumes.is_empty());
}
