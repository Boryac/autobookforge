//! Read-only author source plus a privately managed, undoable editorial overlay.
//! Tool/model callers may preview. Embedder code must obtain actual operator
//! confirmation before calling apply_human_approved; do not expose it to an agent.

use std::collections::BTreeSet;

use abf_ir::{AuthorSource, Overlay, OverlayError, Span};
use serde::Serialize;

use crate::cleaning::contains_http_literal;
use crate::{preview_workbench_navigation, WorkbenchNavigationError, WorkbenchNavigationMode, WorkbenchNavigationRule};
use crate::{
    detect_protect_regions, PatchStatus, ProofLevel, ProofPatch, ProofreadConfig, ProofreadEngine,
};

const MAX_SOURCE_BYTES: usize = 2_000_000;
const MAX_SCOPE_BYTES: usize = 128_000;
const MAX_PATCHES: usize = 128;
const MAX_AUDIT: usize = 256;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EditorialError {
    #[error("manuscript exceeds the local review session limit")]
    SourceTooLarge,
    #[error("scope must be a nonempty UTF-8 byte span of at most 128000 bytes")]
    InvalidScope,
    #[error("review session reached its audit capacity")]
    Capacity,
    #[error("preview is not pending; review the latest result")]
    NoPendingPreview,
    #[error("author source or overlay revision changed; request a fresh preview")]
    StaleSource,
    #[error("choose one or more distinct patch IDs from the pending preview")]
    InvalidSelection,
    #[error("workbench proposal could not be prepared: {0:?}")]
    WorkbenchPreview(WorkbenchNavigationError),
    #[error("workbench preview exceeded capacity; choose a smaller scope")]
    WorkbenchLimited,
    #[error("workbench settings or scope changed; request a fresh preview")]
    StaleWorkbenchContext,
    #[error("no applied overlay batch to roll back")]
    NothingToRollBack,
    #[error(transparent)]
    Overlay(#[from] OverlayError),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditorialPreview {
    pub preview_id: u64,
    pub revision: u64,
    pub scope: Span,
    pub patches: Vec<ProofPatch>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum EditorialAuditEvent {
    Previewed {
        preview_id: u64,
        revision: u64,
        scope: Span,
        patch_count: usize,
    },
    Applied {
        preview_id: u64,
        revision: u64,
        patch_ids: Vec<u32>,
    },
    RolledBack {
        revision: u64,
    },
}

/// Keeps one pending proposal set and immutable rollback snapshots in memory.
/// Does not open files, send requests, or publish anything.
pub struct EditorialSession {
    source: AuthorSource,
    approved_scope: Span,
    pending: Option<(EditorialPreview, EditorialOrigin)>,
    overlay: Overlay,
    snapshots: Vec<Overlay>,
    audit: Vec<EditorialAuditEvent>,
    revision: u64,
    next_preview_id: u64,
}

impl EditorialSession {
    /// The trusted host explicitly scopes the session before proposing edits.
    pub fn new(source: AuthorSource, approved_scope: Span) -> Result<Self, EditorialError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(EditorialError::SourceTooLarge);
        }
        if approved_scope.is_empty() || source.slice(approved_scope).is_none() {
            return Err(EditorialError::InvalidScope);
        }
        Ok(Self {
            source,
            approved_scope,
            pending: None,
            overlay: Overlay::new(),
            snapshots: Vec::new(),
            audit: Vec::new(),
            revision: 0,
            next_preview_id: 1,
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether one more explicitly authorized batch undo can restore a prior overlay.
    pub fn can_rollback(&self) -> bool {
        !self.snapshots.is_empty()
    }

    pub fn effective_text(&self) -> Result<String, EditorialError> {
        Ok(self.overlay.apply(&self.source)?)
    }

    pub fn audit(&self) -> &[EditorialAuditEvent] {
        &self.audit
    }

    /// Use deterministic L2 rules only. Coordinates always refer to the original
    /// manuscript, never to text shifted by previous overlays.
    pub fn preview(&mut self, scope: Span) -> Result<EditorialPreview, EditorialError> {
        self.require_capacity()?;
        if scope.is_empty()
            || scope.len() > MAX_SCOPE_BYTES
            || scope.start < self.approved_scope.start
            || scope.end > self.approved_scope.end
        {
            return Err(EditorialError::InvalidScope);
        }
        let scoped_text = self
            .source
            .slice(scope)
            .ok_or(EditorialError::InvalidScope)?;
        let mut protected = detect_protect_regions(self.source.as_str());
        let mut offset = 0;
        for line in self.source.as_str().split_inclusive('\n') {
            let end = offset + line.len();
            // Protect authored links before narrowing to the selected scope:
            // the user may select just the URL path, without its scheme.
            if contains_http_literal(line) {
                protected.push(Span::new(offset, end));
                offset = end;
                continue;
            }
            let folded = line.to_ascii_lowercase();
            if [
                "©",
                "授权",
                "版权所有",
                "著作权",
                "版权声明",
                "署名",
                "watermark",
                "copyright",
                "license",
                "attribution",
            ]
            .iter()
            .any(|marker| folded.contains(*marker))
            {
                protected.push(Span::new(offset, end));
            }
            offset = end;
        }
        protected.extend(self.overlay.ops().iter().map(|op| op.span()));
        let protect_regions = protected
            .into_iter()
            .filter(|span| span.overlaps(&scope))
            .map(|span| {
                Span::new(
                    span.start.max(scope.start) - scope.start,
                    span.end.min(scope.end) - scope.start,
                )
            })
            .collect();
        let config = ProofreadConfig {
            levels: vec![ProofLevel::L2],
            protect_regions,
            ..Default::default()
        };
        let report = ProofreadEngine::run(&AuthorSource::new(scoped_text), &config, None, None);
        let truncated = report.patches.len() > MAX_PATCHES;
        let patches: Vec<_> = report
            .patches
            .into_iter()
            .take(MAX_PATCHES)
            .map(|mut patch| {
                patch.span =
                    Span::new(patch.span.start + scope.start, patch.span.end + scope.start);
                patch.status = PatchStatus::Proposed;
                patch
            })
            .collect();
        Ok(self.publish_preview(scope, patches, truncated, EditorialOrigin::L2))
    }

    fn publish_preview(
        &mut self,
        scope: Span,
        patches: Vec<ProofPatch>,
        truncated: bool,
        origin: EditorialOrigin,
    ) -> EditorialPreview {
        let preview = EditorialPreview {
            preview_id: self.next_preview_id,
            revision: self.revision,
            scope,
            patches,
            truncated,
        };
        self.next_preview_id += 1;
        self.audit.push(EditorialAuditEvent::Previewed {
            preview_id: preview.preview_id,
            revision: preview.revision,
            scope,
            patch_count: preview.patches.len(),
        });
        self.pending = Some((preview.clone(), origin));
        preview
    }

    /// Trusted UI/CLI callback only, after displaying the selected preview items and
    /// obtaining human confirmation. Never interpret an agent-supplied boolean as consent.
    pub fn apply_human_approved(
        &mut self,
        preview_id: u64,
        current_revision: u64,
        current_source: &str,
        ids: &[u32],
    ) -> Result<u64, EditorialError> {
        self.apply_pending(preview_id, current_revision, current_source, ids, None)
    }

    fn apply_pending(
        &mut self,
        preview_id: u64,
        current_revision: u64,
        current_source: &str,
        ids: &[u32],
        workbench: Option<WorkbenchEditorialRequest<'_>>,
    ) -> Result<u64, EditorialError> {
        self.require_capacity()?;
        let (pending, origin) = self
            .pending
            .as_ref()
            .filter(|(p, _)| p.preview_id == preview_id)
            .ok_or(EditorialError::NoPendingPreview)?;
        match (origin, workbench) {
            (EditorialOrigin::L2, None) => {}
            (EditorialOrigin::Workbench { mode, protection }, Some(request)) => {
                if request.scope != pending.scope
                    || !mode.matches(request.mode)
                    || !protection.iter().map(String::as_str).eq(request.protection.iter().copied())
                {
                    self.pending = None;
                    return Err(EditorialError::StaleWorkbenchContext);
                }
            }
            _ => return Err(EditorialError::NoPendingPreview),
        }
        if current_revision != self.revision
            || pending.revision != self.revision
            || self.source.as_str() != current_source
        {
            self.pending = None;
            return Err(EditorialError::StaleSource);
        }
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        if selected.is_empty()
            || selected.len() != ids.len()
            || !selected
                .iter()
                .all(|id| pending.patches.iter().any(|p| p.id == *id))
        {
            return Err(EditorialError::InvalidSelection);
        }
        let mut next = self.overlay.clone();
        for patch in pending.patches.iter().filter(|p| selected.contains(&p.id)) {
            if self.source.slice(patch.span) != Some(patch.original.as_str()) {
                self.pending = None;
                return Err(EditorialError::StaleSource);
            }
            next.push(patch.to_overlay_op());
        }
        next.apply(&self.source)?;
        self.snapshots
            .push(std::mem::replace(&mut self.overlay, next));
        self.pending = None;
        self.revision += 1;
        self.audit.push(EditorialAuditEvent::Applied {
            preview_id,
            revision: self.revision,
            patch_ids: selected.into_iter().collect(),
        });
        Ok(self.revision)
    }

    /// Reverts the whole last approved batch atomically, not the author source.
    pub fn rollback_human_approved(&mut self) -> Result<u64, EditorialError> {
        self.overlay = self
            .snapshots
            .pop()
            .ok_or(EditorialError::NothingToRollBack)?;
        self.pending = None;
        self.revision += 1;
        self.audit.push(EditorialAuditEvent::RolledBack {
            revision: self.revision,
        });
        Ok(self.revision)
    }

    fn require_capacity(&self) -> Result<(), EditorialError> {
        if self.audit.len() >= MAX_AUDIT {
            Err(EditorialError::Capacity)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn studio_preview_holds_http_literals_even_when_scope_starts_inside_the_url() {
        let literal = "她抄录 HTTPS://例子.测试/迫不急待/cafe\u{0301} 并合上记录簿。";
        let bare = "http://example.invalid/迫不急待/字";
        let prose = "她迫不急待地赶往车站。";
        let raw = format!("{literal}\r\n{bare}\r\n{prose}\r\n");
        let source = AuthorSource::new(raw.as_str());
        let full = source.full_span();
        let mut session = EditorialSession::new(source, full).unwrap();
        let inside_url = raw.find("迫不急待").unwrap();
        let clipped = session.preview(Span::new(inside_url, inside_url + "迫不急待".len())).unwrap();
        assert!(clipped.patches.is_empty(), "{:?}", clipped.patches);

        let preview = session.preview(full).unwrap();
        assert_eq!(preview.patches.len(), 1);
        let patch = &preview.patches[0];
        let expected = raw.rfind("迫不急待").unwrap();
        assert_eq!(patch.span, Span::new(expected, expected + "迫不急待".len()));
        session.apply_human_approved(preview.preview_id, preview.revision, &raw, &[patch.id]).unwrap();
        assert_eq!(session.effective_text().unwrap(),
            format!("{literal}\r\n{bare}\r\n她迫不及待地赶往车站。\r\n"));
        session.rollback_human_approved().unwrap();
        assert_eq!(session.effective_text().unwrap(), raw);
    }

    #[test]
    fn approval_is_single_use_and_batch_rollback_is_atomic() {
        let text = "前缀。迫不急待地出发了。。";
        let source = AuthorSource::new(text);
        let scope = Span::new("前缀。".len(), source.len());
        let mut session = EditorialSession::new(source.clone(), source.full_span()).unwrap();
        let preview = session.preview(scope).unwrap();
        assert!(preview.patches.len() >= 2);
        for patch in &preview.patches {
            assert_eq!(source.slice(patch.span), Some(patch.original.as_str()));
            assert_eq!(patch.status, PatchStatus::Proposed);
        }
        assert_eq!(session.effective_text().unwrap(), text);
        let ids: Vec<_> = preview.patches.iter().map(|p| p.id).collect();
        assert_eq!(
            session
                .apply_human_approved(preview.preview_id, 0, text, &ids)
                .unwrap(),
            1
        );
        assert_eq!(
            session.effective_text().unwrap(),
            "前缀。迫不及待地出发了。"
        );
        assert_eq!(
            session.apply_human_approved(preview.preview_id, 0, text, &ids),
            Err(EditorialError::NoPendingPreview)
        );
        assert_eq!(session.rollback_human_approved().unwrap(), 2);
        assert_eq!(session.effective_text().unwrap(), text);
        assert!(
            matches!(&session.audit()[1], EditorialAuditEvent::Applied { patch_ids, .. } if patch_ids == &ids)
        );
    }

    #[test]
    fn stale_source_invalidates_preview_and_workspace_bounds_are_checked() {
        let text = "甲迫不急待乙";
        let source = AuthorSource::new(text);
        let scope = source.find("迫不急待").unwrap();
        let mut session = EditorialSession::new(source.clone(), scope).unwrap();
        assert_eq!(
            session.preview(source.full_span()),
            Err(EditorialError::InvalidScope)
        );
        assert_eq!(
            session.preview(Span::new(scope.start + 1, scope.end)),
            Err(EditorialError::InvalidScope)
        );
        let p = session.preview(scope).unwrap();
        assert_eq!(
            session.apply_human_approved(p.preview_id, 0, "换过源", &[p.patches[0].id]),
            Err(EditorialError::StaleSource)
        );
        assert_eq!(
            session.apply_human_approved(p.preview_id, 0, text, &[p.patches[0].id]),
            Err(EditorialError::NoPendingPreview)
        );
        assert_eq!(session.effective_text().unwrap(), text);
    }

    #[test]
    fn protections_cross_scope_edges_and_a_new_preview_replaces_the_old_one() {
        let text = "版权所有：迫不急待\n===\n迫不急待";
        let source = AuthorSource::new(text);
        let mut session = EditorialSession::new(source.clone(), source.full_span()).unwrap();
        let protected = session.preview(source.find("迫不急待").unwrap()).unwrap();
        assert!(protected.patches.is_empty());
        let p = session.preview(source.full_span()).unwrap();
        assert_eq!(p.patches.len(), 1);
        assert_eq!(
            session.apply_human_approved(protected.preview_id, 0, text, &[p.patches[0].id]),
            Err(EditorialError::NoPendingPreview)
        );
        assert_eq!(
            session.apply_human_approved(p.preview_id, 0, text, &[99]),
            Err(EditorialError::InvalidSelection)
        );
        assert_eq!(session.effective_text().unwrap(), text);
    }
}

/// Exact borrowed settings for a raw-source Workbench offer and its trusted approval.
#[derive(Debug, Clone, Copy)]
pub struct WorkbenchEditorialRequest<'a> {
    pub scope: Span,
    pub mode: crate::WorkbenchNavigationMode<'a>,
    pub protection: &'a [&'a str],
}

enum EditorialOrigin {
    L2,
    Workbench { mode: OwnedWorkbenchMode, protection: Vec<String> },
}

enum OwnedWorkbenchMode {
    Conservative,
    Standard,
    Custom(Vec<String>),
}

impl OwnedWorkbenchMode {
    fn matches(&self, mode: WorkbenchNavigationMode<'_>) -> bool {
        match (self, mode) {
            (Self::Conservative, WorkbenchNavigationMode::Conservative)
            | (Self::Standard, WorkbenchNavigationMode::Standard) => true,
            (Self::Custom(stored), WorkbenchNavigationMode::Custom(current)) =>
                stored.iter().map(String::as_str).eq(current.iter().copied()),
            _ => false,
        }
    }
}

impl EditorialSession {
    /// Generate an offer from immutable raw bytes. Failed or limited attempts retire any older offer.
    pub fn preview_workbench_navigation(
        &mut self,
        request: WorkbenchEditorialRequest<'_>,
    ) -> Result<EditorialPreview, EditorialError> {
        self.pending = None;
        self.require_capacity()?;
        if request.scope.start < self.approved_scope.start
            || request.scope.end > self.approved_scope.end
        {
            return Err(EditorialError::InvalidScope);
        }
        let preview = preview_workbench_navigation(
            self.source.as_str(),
            request.scope,
            request.mode,
            request.protection,
        ).map_err(EditorialError::WorkbenchPreview)?;
        if preview.limited {
            return Err(EditorialError::WorkbenchLimited);
        }
        let mode = match request.mode {
            WorkbenchNavigationMode::Conservative => OwnedWorkbenchMode::Conservative,
            WorkbenchNavigationMode::Standard => OwnedWorkbenchMode::Standard,
            WorkbenchNavigationMode::Custom(rules) =>
                OwnedWorkbenchMode::Custom(rules.iter().map(|rule| (*rule).to_owned()).collect()),
            WorkbenchNavigationMode::Deep =>
                return Err(EditorialError::WorkbenchPreview(WorkbenchNavigationError::UnsupportedMode)),
        };
        let patches = preview.proposals.into_iter()
            .filter(|proposal| !self.overlay.ops().iter().any(|op| proposal.span.overlaps(&op.span())))
            .map(|proposal| {
                let reason = match proposal.rule {
                    WorkbenchNavigationRule::Exact => "nav-exact",
                    WorkbenchNavigationRule::Expanded => "nav-expanded",
                };
                self.source.slice(proposal.span)
                    .map(|original| ProofPatch::strip(proposal.row as u32, proposal.span, original, ProofLevel::L1, reason))
                    .ok_or(EditorialError::StaleSource)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let protection = request.protection.iter().map(|term| (*term).to_owned()).collect();
        Ok(self.publish_preview(request.scope, patches, false, EditorialOrigin::Workbench { mode, protection }))
    }

    /// Trusted host callback after explicit approval of the selected pending offers.
    /// Never accept agent-supplied consent or a caller-supplied list of edits.
    pub fn apply_workbench_human_approved(
        &mut self,
        preview_id: u64,
        current_revision: u64,
        current_source: &str,
        request: WorkbenchEditorialRequest<'_>,
        ids: &[u32],
    ) -> Result<u64, EditorialError> {
        self.apply_pending(preview_id, current_revision, current_source, ids, Some(request))
    }
}

#[cfg(test)]
mod workbench_approval_tests {
    use super::*;
    use crate::WorkbenchNavigationMode::*;

    const NAV: &str = "上一章 | 目录 | 下一章";
    const EXPANDED: &str = "【上一章】 【目录】 【下一章】";

    #[test]
    fn workbench_selected_batches_use_original_coordinates_and_shared_rollback() {
        let raw = format!("\u{feff}{NAV}\r\nauthored prose\n{EXPANDED}\r");
        let source = AuthorSource::new(raw.as_str());
        let request = WorkbenchEditorialRequest { scope: source.full_span(), mode: Standard, protection: &[] };
        let mut session = EditorialSession::new(source.clone(), source.full_span()).unwrap();
        let first = session.preview_workbench_navigation(request).unwrap();
        assert_eq!(first.patches.len(), 2);
        assert_eq!(first.patches[0].span.start, 3);
        let id = first.patches[0].id;
        assert_eq!(session.apply_human_approved(first.preview_id, 0, &raw, &[id]), Err(EditorialError::NoPendingPreview));
        for ids in [&[id, id][..], &[id, u32::MAX], &[]] {
            assert_eq!(session.apply_workbench_human_approved(first.preview_id, 0, &raw, request, ids), Err(EditorialError::InvalidSelection));
            assert_eq!(session.effective_text().unwrap(), raw);
        }
        assert_eq!(session.apply_workbench_human_approved(first.preview_id, 0, &raw, request, &[id]), Ok(1));
        assert_eq!(session.effective_text().unwrap(), format!("\u{feff}authored prose\n{EXPANDED}\r"));
        assert_eq!(session.apply_workbench_human_approved(first.preview_id, 1, &raw, request, &[id]), Err(EditorialError::NoPendingPreview));
        let second = session.preview_workbench_navigation(request).unwrap();
        assert_eq!(second.patches.len(), 1);
        assert_eq!(second.patches[0].span, first.patches[1].span);
        assert_eq!(session.apply_workbench_human_approved(second.preview_id, 1, &raw, request, &[second.patches[0].id]), Ok(2));
        assert_eq!(session.effective_text().unwrap(), "\u{feff}authored prose\n");
        assert_eq!(session.rollback_human_approved(), Ok(3));
        assert_eq!(session.effective_text().unwrap(), format!("\u{feff}authored prose\n{EXPANDED}\r"));
        let fresh = session.preview_workbench_navigation(request).unwrap();
        assert_eq!(fresh.patches.len(), 1);
        assert_eq!(session.rollback_human_approved(), Ok(4));
        assert_eq!(session.apply_workbench_human_approved(fresh.preview_id, 4, &raw, request, &[fresh.patches[0].id]), Err(EditorialError::NoPendingPreview));
        assert_eq!(session.effective_text().unwrap(), raw);
        assert_eq!(source.as_str(), raw);
    }

    #[test]
    fn workbench_binds_exact_context_and_retires_limited_or_invalid_offers() {
        let raw = format!("{NAV}\r\n").repeat(129);
        let source = AuthorSource::new(raw.as_str());
        let first_row = Span::new(0, NAV.len() + 2);
        let request = WorkbenchEditorialRequest { scope: first_row, mode: Custom(&["nav-exact", "nav-expanded"]), protection: &["prose", "other"] };
        let mut session = EditorialSession::new(source.clone(), source.full_span()).unwrap();
        for changed in [
            WorkbenchEditorialRequest { scope: source.full_span(), ..request },
            WorkbenchEditorialRequest { mode: Standard, ..request },
            WorkbenchEditorialRequest { mode: Custom(&["nav-expanded", "nav-exact"]), ..request },
            WorkbenchEditorialRequest { protection: &["other", "prose"], ..request },
        ] {
            let preview = session.preview_workbench_navigation(request).unwrap();
            let ids = &[preview.patches[0].id];
            assert!(session.apply_workbench_human_approved(preview.preview_id, 0, &raw, changed, ids).is_err());
            assert_eq!(session.apply_workbench_human_approved(preview.preview_id, 0, &raw, request, ids), Err(EditorialError::NoPendingPreview));
        }
        for (revision, changed_source) in [(1, raw.as_str()), (0, "different")] {
            let preview = session.preview_workbench_navigation(request).unwrap();
            assert_eq!(session.apply_workbench_human_approved(preview.preview_id, revision, changed_source, request, &[preview.patches[0].id]), Err(EditorialError::StaleSource));
        }
        for mode in [Standard, Deep] {
            let prior = session.preview_workbench_navigation(request).unwrap();
            assert!(session.preview_workbench_navigation(WorkbenchEditorialRequest { scope: source.full_span(), mode, ..request }).is_err());
            assert_eq!(session.apply_workbench_human_approved(prior.preview_id, 0, &raw, request, &[prior.patches[0].id]), Err(EditorialError::NoPendingPreview));
        }
        let l2 = session.preview(first_row).unwrap();
        assert_eq!(session.apply_workbench_human_approved(l2.preview_id, 0, &raw, request, &[1]), Err(EditorialError::NoPendingPreview));
        assert_eq!(session.revision(), 0);
        assert_eq!(session.effective_text().unwrap(), raw);
    }
}
