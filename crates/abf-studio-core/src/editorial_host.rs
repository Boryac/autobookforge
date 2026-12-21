//! Private one-scope desktop editing session. No source writes, I/O or agents.
use abf_ir::{AuthorSource, Span};
use abf_proofread::{EditorialError, EditorialSession};
use serde::{Deserialize, Serialize};

pub use abf_proofread::EditorialPreview;

#[derive(Deserialize)]
pub struct StudioEditorialPreviewRequest {
    draft_id: String,
    source: String,
    scope: Span,
}

#[derive(Deserialize)]
pub struct StudioEditorialApprovalRequest {
    draft_id: String,
    source: String,
    current_revision: u64,
    preview_id: u64,
    patch_ids: Vec<u32>,
}

#[derive(Deserialize)]
pub struct StudioEditorialRollbackRequest {
    draft_id: String,
    source: String,
    current_revision: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum StudioEditorialResult {
    Applied { revision: u64, effective_text: String, rollback_available: bool },
    RolledBack { revision: u64, effective_text: String, rollback_available: bool },
    Stale { message: &'static str },
    Unavailable { message: String },
}

#[derive(Default)]
pub struct StudioEditorialHost {
    slot: Option<Active>,
    next_epoch: u64,
    next_offer: u64,
}

struct Active {
    draft_id: String,
    source: String,
    scope: Span,
    epoch_base: u64,
    session: EditorialSession,
    pending: Option<(u64, u64)>,
}

const EPOCH_STEP: u64 = 1024; // Underlying session allows at most 256 audited actions.
const WIRE_MAX: u64 = (1 << 53) - 1;

fn stale() -> StudioEditorialResult {
    StudioEditorialResult::Stale { message: "Draft, scope, or review revision changed. Request a fresh preview." }
}

fn unavailable(error: EditorialError) -> StudioEditorialResult {
    StudioEditorialResult::Unavailable { message: error.to_string() }
}

impl Active {
    fn wire_revision(&self) -> u64 { self.epoch_base + self.session.revision() }
    fn matches(&self, id: &str, source: &str, revision: u64) -> bool {
        self.draft_id == id && self.source == source && self.wire_revision() == revision
    }
}

impl StudioEditorialHost {
    pub fn preview(&mut self, request: StudioEditorialPreviewRequest) -> Result<EditorialPreview, String> {
        let StudioEditorialPreviewRequest { draft_id, source, scope } = request;
        if draft_id.is_empty() || draft_id.len() > 200 || !draft_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || scope.is_empty() || scope.len() > 128_000 || source.len() > 2_000_000 || source.get(scope.start..scope.end).is_none()
        { return Err("Invalid bounded draft or UTF-8 scope.".into()); }
        let offer = self.next_offer.checked_add(1).filter(|n| *n <= WIRE_MAX).ok_or("End of local preview capacity.")?;
        if !self.slot.as_ref().is_some_and(|s| s.draft_id == draft_id && s.source == source && s.scope == scope) {
            let epoch_base = self.next_epoch.checked_add(EPOCH_STEP).filter(|n| *n <= WIRE_MAX - EPOCH_STEP)
                .ok_or("End of local review capacity.")?;
            let session = EditorialSession::new(AuthorSource::new(source.clone()), scope).map_err(|error| error.to_string())?;
            self.next_epoch = epoch_base;
            self.slot = Some(Active { draft_id, source, scope, epoch_base, session, pending: None });
        }
        let active = self.slot.as_mut().ok_or("No review session.")?;
        active.pending = None;
        let mut preview = active.session.preview(scope).map_err(|e| e.to_string())?;
        active.pending = Some((offer, preview.preview_id));
        self.next_offer = offer;
        preview.preview_id = offer;
        preview.revision = active.wire_revision();
        Ok(preview)
    }

    /// Desktop's explicit selected-only callback; never registered as an MCP or model tool.
    pub fn approve_selection(&mut self, r: StudioEditorialApprovalRequest) -> StudioEditorialResult {
        let Some(active) = self.slot.as_mut() else { return stale() };
        let Some((offer, local_id)) = active.pending else { return stale() };
        if offer != r.preview_id { return stale() }
        active.pending = None; // Even an invalid submission cannot reuse a UI confirmation.
        if !active.matches(&r.draft_id, &r.source, r.current_revision) { return stale() }
        if r.patch_ids.is_empty() || r.patch_ids.len() > 128 { return unavailable(EditorialError::InvalidSelection) }
        let result = active.session.apply_human_approved(local_id, active.session.revision(), &active.source, &r.patch_ids);
        if let Err(error) = result { return unavailable(error) }
        match active.session.effective_text() {
            Ok(effective_text) => StudioEditorialResult::Applied { revision: active.wire_revision(), effective_text, rollback_available: active.session.can_rollback() },
            Err(error) => unavailable(error),
        }
    }

    pub fn rollback_last(&mut self, r: StudioEditorialRollbackRequest) -> StudioEditorialResult {
        let Some(active) = self.slot.as_mut() else { return stale() };
        if !active.matches(&r.draft_id, &r.source, r.current_revision) { return stale() }
        active.pending = None;
        if let Err(error) = active.session.rollback_human_approved() { return unavailable(error) }
        match active.session.effective_text() {
            Ok(effective_text) => StudioEditorialResult::RolledBack { revision: active.wire_revision(), effective_text, rollback_available: active.session.can_rollback() },
            Err(error) => unavailable(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editorial_host_reports_each_remaining_human_undo_exactly() {
        let mut host=StudioEditorialHost::default();
        let src="甲迫不急待。。";
        let draft_id="local-draft";
        let request=||StudioEditorialPreviewRequest {
            draft_id:draft_id.into(),source:src.into(),scope:Span::new(0,src.len()),
        };
        let approval=|p:&EditorialPreview,id|StudioEditorialApprovalRequest {
            draft_id:draft_id.into(),source:src.into(),current_revision:p.revision,preview_id:p.preview_id,patch_ids:vec![id],
        };
        let rollback=|revision|StudioEditorialRollbackRequest {
            draft_id:draft_id.into(),source:src.into(),current_revision:revision,
        };
        let first=host.preview(request()).unwrap();
        let id=first.patches.iter().find(|p|p.original=="迫不急待").unwrap().id;
        assert_eq!(host.approve_selection(approval(&first,id)),StudioEditorialResult::Applied {
            revision:first.revision+1,effective_text:"甲迫不及待。。".into(),rollback_available:true,
        });
        let second=host.preview(request()).unwrap();
        let id=second.patches.iter().find(|p|p.original=="。").unwrap().id;
        assert_eq!(host.approve_selection(approval(&second,id)),StudioEditorialResult::Applied {
            revision:second.revision+1,effective_text:"甲迫不及待。".into(),rollback_available:true,
        });
        assert!(matches!(host.rollback_last(rollback(second.revision)),StudioEditorialResult::Stale{..}));
        assert_eq!(host.rollback_last(rollback(second.revision+1)),StudioEditorialResult::RolledBack {
            revision:second.revision+2,effective_text:"甲迫不及待。。".into(),rollback_available:true,
        });
        assert!(matches!(host.rollback_last(rollback(second.revision+1)),StudioEditorialResult::Stale{..}));
        assert_eq!(host.rollback_last(rollback(second.revision+2)),StudioEditorialResult::RolledBack {
            revision:second.revision+3,effective_text:src.into(),rollback_available:false,
        });
        assert!(matches!(host.rollback_last(rollback(second.revision+3)),StudioEditorialResult::Unavailable{..}));
        assert!(matches!(host.approve_selection(approval(&second,id)),StudioEditorialResult::Stale{..}));
        assert_eq!(src,"甲迫不急待。。");
    }


    #[test]
    fn studio_host_applies_only_selected_and_rejects_stale_preview_and_rollback_across_contexts() {
        let mut host = StudioEditorialHost::default();
        let src = "前言。\n\n迫不急待地出发了。。";
        let scope = Span::new("前言。\n\n".len(), src.len());
        let proposal = |draft: &str, source: &str| StudioEditorialPreviewRequest { draft_id: draft.into(), source: source.into(), scope };
        let selected = |p: &EditorialPreview, source: &str| StudioEditorialApprovalRequest {
            draft_id: "draft-1".into(), source: source.into(), current_revision: p.revision, preview_id: p.preview_id,
            patch_ids: vec![p.patches.iter().find(|patch| patch.original == "迫不急待").unwrap().id],
        };
        let rollback = |revision| StudioEditorialRollbackRequest { draft_id: "draft-1".into(), source: src.into(), current_revision: revision };
        let p = host.preview(proposal("draft-1", src)).unwrap();
        assert!(p.patches.len() >= 2);
        assert!(matches!(host.approve_selection(selected(&p, &src.replace("前言", "后记"))), StudioEditorialResult::Stale { .. }));
        assert!(matches!(host.approve_selection(selected(&p, src)), StudioEditorialResult::Stale { .. }));
        let q = host.preview(proposal("draft-1", src)).unwrap();
        assert_eq!(host.approve_selection(selected(&q, src)), StudioEditorialResult::Applied {
            revision: q.revision + 1, rollback_available: true, effective_text: "前言。\n\n迫不及待地出发了。。".into(),
        });
        assert!(matches!(host.approve_selection(selected(&q, src)), StudioEditorialResult::Stale { .. }));
        assert_eq!(host.rollback_last(rollback(q.revision + 1)), StudioEditorialResult::RolledBack {
            revision: q.revision + 2, rollback_available: false, effective_text: src.into(),
        });
        host.preview(proposal("draft-2", src)).unwrap();
        let r = host.preview(proposal("draft-1", src)).unwrap();
        assert!(matches!(host.approve_selection(selected(&q, src)), StudioEditorialResult::Stale { .. }));
        assert!(matches!(host.rollback_last(rollback(q.revision + 1)), StudioEditorialResult::Stale { .. }));
        assert!(matches!(host.approve_selection(selected(&r, src)), StudioEditorialResult::Applied { .. }));
        assert!(host.preview(StudioEditorialPreviewRequest { draft_id: "draft-3".into(), source: src.into(), scope: Span::new(1, src.len()) }).is_err());
    }
}

