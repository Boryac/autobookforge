//! Native Rust preview session over an already selected, immutable local bundle.
//!
//! This is not a picker, grant issuer, IPC command, or file writer. The future
//! native host must establish actual local consent, protect its desktop window
//! generation, and keep both tickets and preview EPUB bytes out of the webview.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Weak,
    },
    time::{Duration, Instant},
};

use abf_export::{
    ApprovedChapterOpener, ChapterOpenerAsset, EpubExporter, FigureCaption, FigurePlacement, MetFigureEdition,
    WholeBookEdition, WholeBookOptions, WholeBookSource,
};
use abf_ingest::structure::HeadingPolicy;
use abf_layout::{classical_plan::ClassicalChapterPlan, LayoutSettings};
use abf_pipeline::whole_book_plan::{
    build_verified_whole_book_epub_with_front_artwork, plan_whole_book_inputs_with_front_artwork,
    PlannedWholeBookAssetRole, VerifiedWholeBookEpub, WholeBookFrontArtwork, WholeBookInputPlan,
    WholeBookPlanInput,
};
use abf_visual::offline_cover::CoverDirection;
use thiserror::Error;

const PREVIEW_TTL: Duration = Duration::from_secs(120);
const MIB: usize = 1024 * 1024;
const RECIPE_BYTES: usize = 128 * 1024;

/// Constructed by trusted native code, not deserialized from a webview request.
/// Exact data are revalidated before staging; no field accepts a path or URL.
pub struct SelectedWholeBookSnapshot {
    pub manuscript: Box<[u8]>,
    pub source: WholeBookSource,
    pub heading_policy: HeadingPolicy,
    pub profile_id: String,
    pub options: WholeBookOptions,
    pub layout: LayoutSettings,
    pub cover_direction: Option<CoverDirection>,
    pub figures: Option<SelectedWholeBookFigure>,
    pub chapter_openers: Option<SelectedWholeBookOpener>,
    pub paper_texture: Option<Box<[u8]>>,
    pub moon_plum_half_title: Option<Box<[u8]>>,
    pub classical: Option<ClassicalChapterPlan>,
    pub system_message_panels: bool,
}

pub struct SelectedWholeBookFigure {
    pub bytes: Box<[u8]>,
    pub placements: Vec<FigurePlacement>,
}

pub struct SelectedWholeBookOpener {
    pub asset: ChapterOpenerAsset,
    pub bytes: Box<[u8]>,
    pub placements: Vec<FigurePlacement>,
}

impl SelectedWholeBookSnapshot {
    fn with_input<T>(&self, run: impl FnOnce(&WholeBookPlanInput<'_>) -> T) -> T {
        let pictures = self.figures.as_ref().map(|figure| MetFigureEdition {
            bytes: &figure.bytes,
            placements: &figure.placements,
        });
        let edition = WholeBookEdition {
            profile_id: &self.profile_id,
            options: &self.options,
            figures: pictures.as_ref(),
        };
        run(&WholeBookPlanInput {
            manuscript: &self.manuscript,
            source: &self.source,
            heading_policy: self.heading_policy,
            edition: &edition,
            layout: &self.layout,
            cover_direction: self.cover_direction,
            chapter_openers: self
                .chapter_openers
                .as_ref()
                .map(|opener| ApprovedChapterOpener {
                    asset: opener.asset,
                    bytes: &opener.bytes,
                    placements: &opener.placements,
                }),
            paper_texture: self.paper_texture.as_deref(),
            classical: self.classical.as_ref(),
            system_message_panels: self.system_message_panels,
        })
    }

    fn front_artwork(&self) -> Option<WholeBookFrontArtwork<'_>> {
        self.moon_plum_half_title.as_deref().map(WholeBookFrontArtwork::MoonPlum)
    }

    fn check_bounds(&self) -> Result<(), PreviewSessionError> {
        let body = self.figures.as_ref().map_or(0, |fig| fig.bytes.len());
        let opener = self
            .chapter_openers
            .as_ref()
            .map_or(0, |fig| fig.bytes.len());
        let paper = self.paper_texture.as_ref().map_or(0, |bytes| bytes.len());
        let moon_plum = self.moon_plum_half_title.as_ref().map_or(0, |bytes| bytes.len());
        let sum = self
            .manuscript
            .len()
            .saturating_add(body)
            .saturating_add(opener)
            .saturating_add(paper)
            .saturating_add(moon_plum);
        if self.manuscript.is_empty()
            || self.manuscript.len() > 8 * MIB
            || body > 8 * MIB
            || opener > 8 * MIB
            || paper > RECIPE_BYTES
            || moon_plum as u64 > EpubExporter::MOON_PLUM_HALF_TITLE_BYTES
            || sum > 25 * MIB
        {
            return Err(PreviewSessionError::SnapshotTooLarge);
        }
        let body_anchors = self
            .figures
            .as_ref()
            .map_or(&[][..], |fig| fig.placements.as_slice());
        let opener_anchors = self
            .chapter_openers
            .as_ref()
            .map_or(&[][..], |fig| fig.placements.as_slice());
        let chapter_roles = self
            .classical
            .as_ref()
            .map_or(&[][..], |plan| plan.chapters.as_slice());
        if body_anchors.len() + opener_anchors.len() > 4096 || chapter_roles.len() > 4096 {
            return Err(PreviewSessionError::SnapshotTooLarge);
        }
        let fields = [
            Some(self.profile_id.as_str()),
            Some(self.source.title.as_str()),
            Some(self.source.manuscript_blake3.as_str()),
            self.source.subtitle.as_deref(),
            self.source.rights.as_deref(),
            self.source.language.as_deref(),
            self.options.edition_note.as_deref(),
            self.classical
                .as_ref()
                .map(|plan| plan.manuscript_blake3.as_str()),
        ];
        let mut text = fields
            .into_iter()
            .flatten()
            .fold(0usize, |size, s| size.saturating_add(s.len()));
        for anchor in body_anchors.iter().chain(opener_anchors) {
            let caption = match &anchor.caption {
                FigureCaption::Omitted => 0,
                FigureCaption::Text(text) => text.len(),
            };
            for len in [
                anchor.chapter_id.len(),
                anchor.block_fingerprint.len(),
                anchor.alt.len(),
                caption,
            ] {
                text = text.saturating_add(len);
            }
        }
        for role in chapter_roles {
            for len in [
                role.chapter_id.len(),
                role.expected_title.len(),
                role.stanza
                    .as_ref()
                    .map_or(0, |stanza| stanza.text_blake3.len()),
            ] {
                text = text.saturating_add(len);
            }
        }
        if text > RECIPE_BYTES {
            return Err(PreviewSessionError::SnapshotTooLarge);
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum PreviewSessionError {
    #[error("A native preview is already being prepared.")]
    Busy,
    #[error("The selected snapshot exceeds native preview limits.")]
    SnapshotTooLarge,
    #[error("The preview ticket does not match this session or has already been used.")]
    UnknownTicket,
    #[error("The preview expired; review the selected bundle again.")]
    Expired,
    #[error("The manuscript review changed; review the selected bundle again.")]
    StaleReview,
    #[error("The native window's preview generation changed.")]
    Invalidated,
    #[error(transparent)]
    Pipeline(#[from] abf_pipeline::PipelineError),
}

/// Rust-only object identity, not a serialized token or a grant. A future
/// IPC host must supply a separate OS-issued nonce lookup, if one is needed.
pub struct PreviewTicket(Arc<()>);

pub struct WholeBookPreviewReview {
    pub ticket: PreviewTicket,
    pub plan: WholeBookInputPlan,
}

impl WholeBookPreviewReview {
    /// Expose a trusted reviewed role, not an arbitrary manifest label.
    pub fn has_moon_plum_half_title(&self) -> bool {
        self.plan.assets.iter().any(|asset| {
            asset.role == PlannedWholeBookAssetRole::AfterLiveHalfTitle
                && asset.asset_key == "cma-1978.49" && asset.rights == "CC0-1.0"
        })
    }
}

struct Pending {
    ticket: Arc<()>,
    selected: SelectedWholeBookSnapshot,
    plan_blake3: String,
    staged_at: Instant,
}

/// One instance per native window. Call invalidate_generation on close,
/// navigation, or explicit cancellation. Do not hold a native mutex over render.
#[derive(Default)]
pub struct WholeBookPreviewSession {
    pending: Option<Pending>,
    in_flight: Weak<AtomicBool>,
}

/// Consumes its owned snapshot once. Only a successful finish on the issuing
/// session can expose the resulting EPUB to native Rust.
pub struct PreparedWholeBookPreview {
    pending: Pending,
    valid: Arc<AtomicBool>,
}

pub struct RenderedWholeBookPreview {
    preview: VerifiedWholeBookEpub,
    staged_at: Instant,
    valid: Arc<AtomicBool>,
}

fn check_age(staged_at: Instant, now: Instant) -> Result<(), PreviewSessionError> {
    if now
        .checked_duration_since(staged_at)
        .is_some_and(|age| age < PREVIEW_TTL)
    {
        Ok(())
    } else {
        Err(PreviewSessionError::Expired)
    }
}

impl WholeBookPreviewSession {
    pub fn is_busy(&self) -> bool {
        self.in_flight.strong_count() > 0
    }

    pub fn invalidate_generation(&mut self) {
        self.pending = None;
        if let Some(active) = self.in_flight.upgrade() {
            active.store(false, Ordering::Release);
        }
    }

    pub fn plan(
        &mut self,
        selected: SelectedWholeBookSnapshot,
    ) -> Result<WholeBookPreviewReview, PreviewSessionError> {
        self.plan_at(selected, Instant::now())
    }

    pub fn begin_preview(
        &mut self,
        ticket: &PreviewTicket,
        reviewed_digest: &str,
    ) -> Result<PreparedWholeBookPreview, PreviewSessionError> {
        self.begin_at(ticket, reviewed_digest, Instant::now())
    }

    pub fn finish_preview(
        &mut self,
        rendered: RenderedWholeBookPreview,
    ) -> Result<VerifiedWholeBookEpub, PreviewSessionError> {
        self.finish_at(rendered, Instant::now())
    }

    fn plan_at(
        &mut self,
        selected: SelectedWholeBookSnapshot,
        now: Instant,
    ) -> Result<WholeBookPreviewReview, PreviewSessionError> {
        if self.is_busy() {
            return Err(PreviewSessionError::Busy);
        }
        self.pending = None;
        selected.check_bounds()?;
        let plan = selected.with_input(|input| plan_whole_book_inputs_with_front_artwork(input, selected.front_artwork()))?;
        let ticket = Arc::new(());
        self.pending = Some(Pending {
            ticket: ticket.clone(),
            selected,
            plan_blake3: plan.plan_blake3.clone(),
            staged_at: now,
        });
        Ok(WholeBookPreviewReview {
            ticket: PreviewTicket(ticket),
            plan,
        })
    }

    fn begin_at(
        &mut self,
        ticket: &PreviewTicket,
        reviewed_digest: &str,
        now: Instant,
    ) -> Result<PreparedWholeBookPreview, PreviewSessionError> {
        if self.is_busy() {
            return Err(PreviewSessionError::Busy);
        }
        if self
            .pending
            .as_ref()
            .is_none_or(|pending| !Arc::ptr_eq(&pending.ticket, &ticket.0))
        {
            return Err(PreviewSessionError::UnknownTicket);
        }
        let pending = self
            .pending
            .take()
            .ok_or(PreviewSessionError::UnknownTicket)?;
        check_age(pending.staged_at, now)?;
        if pending.plan_blake3 != reviewed_digest {
            return Err(PreviewSessionError::StaleReview);
        }
        let valid = Arc::new(AtomicBool::new(true));
        self.in_flight = Arc::downgrade(&valid);
        Ok(PreparedWholeBookPreview { pending, valid })
    }

    fn finish_at(
        &mut self,
        rendered: RenderedWholeBookPreview,
        now: Instant,
    ) -> Result<VerifiedWholeBookEpub, PreviewSessionError> {
        if !self.in_flight.ptr_eq(&Arc::downgrade(&rendered.valid))
            || !rendered.valid.load(Ordering::Acquire)
        {
            return Err(PreviewSessionError::Invalidated);
        }
        check_age(rendered.staged_at, now)?;
        self.in_flight = Weak::new();
        Ok(rendered.preview)
    }
}

impl PreparedWholeBookPreview {
    pub fn render(self) -> Result<RenderedWholeBookPreview, PreviewSessionError> {
        self.render_at(Instant::now())
    }

    fn render_at(self, now: Instant) -> Result<RenderedWholeBookPreview, PreviewSessionError> {
        let Self { pending, valid } = self;
        check_age(pending.staged_at, now)?;
        if !valid.load(Ordering::Acquire) {
            return Err(PreviewSessionError::Invalidated);
        }
        let preview = pending
            .selected
            .with_input(|input| build_verified_whole_book_epub_with_front_artwork(
                input, pending.selected.front_artwork(), &pending.plan_blake3,
            ))?;
        if !valid.load(Ordering::Acquire) {
            return Err(PreviewSessionError::Invalidated);
        }
        Ok(RenderedWholeBookPreview {
            preview,
            staged_at: pending.staged_at,
            valid,
        })
    }
}

#[cfg(test)]
#[path = "whole_book_preview_tests.rs"]
mod tests;
