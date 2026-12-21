use super::*;
use abf_export::{
    chapter_opener_anchor_candidate, figure_block_fingerprint, ChapterOpenerAsset, FigureCaption,
    FigurePlacement, WholeBookNotes, WholeBookOptions, WholeBookSource,
};
use abf_layout::LayoutSettings;
use abf_visual::offline_cover::CoverDirection;

const SOURCE: &[u8] = b"# Chapter one\n\nA definition is needed.[^1]\n\n[^1]: Original note in the local test fixture.\n";
const PLATE: &[u8] = include_bytes!("../../../assets/premium-open-art/met-70033-original.jpg");
const PAPER: &[u8] = include_bytes!("../../../assets/premium-textures/paper-fiber-neutral.png");

fn snapshot() -> SelectedWholeBookSnapshot {
    SelectedWholeBookSnapshot {
        manuscript: SOURCE.to_vec().into_boxed_slice(),
        source: WholeBookSource {
            schema_version: 1,
            manuscript_blake3: abf_ir::content_fingerprint(SOURCE),
            title: "Synthetic native preview".into(),
            subtitle: None,
            rights: None,
            language: Some("en".into()),
        },
        heading_policy: Default::default(),
        profile_id: "folio-quiet".into(),
        options: WholeBookOptions {
            cover_page: true,
            half_title: true,
            notes: WholeBookNotes::BookEndnotes,
            ..WholeBookOptions::default()
        },
        layout: LayoutSettings::default(),
        cover_direction: Some(CoverDirection::ClassicalSpare),
        figures: None,
        chapter_openers: None,
        paper_texture: None,
        moon_plum_half_title: None,
        classical: None,
        system_message_panels: false,
    }
}

#[test]
fn real_receipt_owns_the_exact_assets_and_cannot_be_replayed() {
    let mut snap = snapshot();
    let text = std::str::from_utf8(SOURCE).unwrap();
    let (book, _) = abf_ingest::structure::reconstruct_with_meta(text, abf_ir::BookMeta::default());
    let (index, heading) =
        chapter_opener_anchor_candidate(&book.chapters[0], &snap.layout).unwrap();
    let p = FigurePlacement {
        chapter_id: book.chapters[0].id.clone(),
        block_index: index,
        block_fingerprint: figure_block_fingerprint(heading),
        alt: "A synthetic fixture uses an approved paper stencil.".into(),
        caption: FigureCaption::Text("The fixture is a preview only.".into()),
    };
    let mut buffer = PLATE.to_vec();
    snap.chapter_openers = Some(SelectedWholeBookOpener {
        asset: ChapterOpenerAsset::Met70033,
        bytes: buffer.clone().into_boxed_slice(),
        placements: vec![p],
    });
    snap.paper_texture = Some(PAPER.to_vec().into_boxed_slice());
    let mut host = WholeBookPreviewSession::default();
    let reviewed = host.plan(snap).unwrap();
    buffer.fill(42);
    let permit = host
        .begin_preview(&reviewed.ticket, &reviewed.plan.plan_blake3)
        .unwrap();
    assert!(host.is_busy());
    assert!(matches!(
        host.plan(snapshot()),
        Err(PreviewSessionError::Busy)
    ));
    let rendered = permit.render().unwrap();
    let proof = host.finish_preview(rendered).unwrap();
    assert!(!proof.publication_approved && !host.is_busy());
    assert_eq!(proof.epub_blake3, abf_ir::content_fingerprint(&proof.epub));
    assert_eq!(proof.plan_blake3, reviewed.plan.plan_blake3);
    for expected in [
        b"OEBPS/text/cover.xhtml".as_slice(),
        b"OEBPS/nav.xhtml",
        b"OEBPS/text/endnotes.xhtml",
        b"OEBPS/images/editorial-paper.png",
        PLATE,
        PAPER,
    ] {
        assert!(proof
            .epub
            .windows(expected.len())
            .any(|bytes| bytes == expected));
    }
    assert!(matches!(
        host.begin_preview(&reviewed.ticket, &reviewed.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));
}

#[test]
fn wrong_session_replaced_generation_and_invalid_plan_have_no_approval() {
    let mut host = WholeBookPreviewSession::default();
    let one = host.plan(snapshot()).unwrap();
    let mut other = WholeBookPreviewSession::default();
    let two = other.plan(snapshot()).unwrap();
    assert_eq!(one.plan.plan_blake3, two.plan.plan_blake3);
    assert!(matches!(
        other.begin_preview(&one.ticket, &one.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));
    let replacement = host.plan(snapshot()).unwrap();
    assert!(matches!(
        host.begin_preview(&one.ticket, &one.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));
    assert!(matches!(
        host.begin_preview(&replacement.ticket, "not-reviewed"),
        Err(PreviewSessionError::StaleReview)
    ));
    assert!(matches!(
        host.begin_preview(&replacement.ticket, &replacement.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));

    let pending = host.plan(snapshot()).unwrap();
    let mut invalid = snapshot();
    invalid.manuscript[0] = 42;
    assert!(matches!(
        host.plan(invalid),
        Err(PreviewSessionError::Pipeline(_))
    ));
    assert!(matches!(
        host.begin_preview(&pending.ticket, &pending.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));
    let mut huge = snapshot();
    huge.paper_texture = Some(vec![0; 128 * 1024 + 1].into_boxed_slice());
    assert!(matches!(
        host.plan(huge),
        Err(PreviewSessionError::SnapshotTooLarge)
    ));
}

#[test]
fn expiry_and_generation_changes_withhold_native_bytes_before_and_after_render() {
    let mut host = WholeBookPreviewSession::default();
    let now = Instant::now();
    let pending = host.plan_at(snapshot(), now).unwrap();
    assert!(matches!(
        host.begin_at(
            &pending.ticket,
            &pending.plan.plan_blake3,
            now + PREVIEW_TTL
        ),
        Err(PreviewSessionError::Expired)
    ));
    let pending = host.plan_at(snapshot(), now).unwrap();
    let build = host
        .begin_at(&pending.ticket, &pending.plan.plan_blake3, now)
        .unwrap();
    assert!(matches!(
        build.render_at(now + PREVIEW_TTL),
        Err(PreviewSessionError::Expired)
    ));
    assert!(!host.is_busy());
    let pending = host.plan_at(snapshot(), now).unwrap();
    let build = host
        .begin_at(&pending.ticket, &pending.plan.plan_blake3, now)
        .unwrap();
    host.invalidate_generation();
    assert!(matches!(
        build.render_at(now),
        Err(PreviewSessionError::Invalidated)
    ));
    let pending = host.plan_at(snapshot(), now).unwrap();
    let built = host
        .begin_at(&pending.ticket, &pending.plan.plan_blake3, now)
        .unwrap()
        .render_at(now)
        .unwrap();
    assert!(matches!(
        host.finish_at(built, now + PREVIEW_TTL),
        Err(PreviewSessionError::Expired)
    ));
    let pending = host.plan_at(snapshot(), now).unwrap();
    let built = host
        .begin_at(&pending.ticket, &pending.plan.plan_blake3, now)
        .unwrap()
        .render_at(now)
        .unwrap();
    host.invalidate_generation();
    assert!(host.is_busy());
    assert!(matches!(
        host.finish_at(built, now),
        Err(PreviewSessionError::Invalidated)
    ));
    assert!(!host.is_busy());
}

#[test]
fn another_session_cannot_finish_a_prepared_native_artifact() {
    let mut one = WholeBookPreviewSession::default();
    let mut two = WholeBookPreviewSession::default();
    let review = one.plan(snapshot()).unwrap();
    let built = one
        .begin_preview(&review.ticket, &review.plan.plan_blake3)
        .unwrap()
        .render()
        .unwrap();
    assert!(matches!(
        two.finish_preview(built),
        Err(PreviewSessionError::Invalidated)
    ));
    assert!(!one.is_busy());
    assert!(matches!(
        one.begin_preview(&review.ticket, &review.plan.plan_blake3),
        Err(PreviewSessionError::UnknownTicket)
    ));
}
