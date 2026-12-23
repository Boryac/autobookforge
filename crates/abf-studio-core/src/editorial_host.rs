//! Private one-scope desktop editing session. No source writes, I/O or agents.
use abf_ir::{AuthorSource, Span};
use abf_proofread::editorial::WorkbenchEditorialRequest;
use abf_proofread::{EditorialError, EditorialSession, WorkbenchNavigationError, WorkbenchNavigationMode};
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
    workbench_slot: Option<Active>,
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


#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum WorkbenchMode {
    Conservative,
    Standard,
    Custom { rule_ids: Vec<String> },
    Deep,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkbenchSettings {
    mode: WorkbenchMode,
    protection: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudioWorkbenchPreviewRequest {
    draft_id: String,
    source: String,
    scope: Span,
    settings: WorkbenchSettings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudioWorkbenchApprovalRequest {
    draft_id: String,
    source: String,
    scope: Span,
    settings: WorkbenchSettings,
    current_revision: u64,
    preview_id: u64,
    patch_ids: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudioWorkbenchRollbackRequest {
    draft_id: String,
    source: String,
    scope: Span,
    current_revision: u64,
}

impl WorkbenchSettings {
    fn run<T>(&self, scope: Span, f: impl FnOnce(WorkbenchEditorialRequest<'_>) -> Result<T, EditorialError>) -> Result<T, EditorialError> {
        // Bound borrowed-vector allocation before passing decoded settings to the rule engine.
        if self.protection.len() > 20 {
            return Err(EditorialError::WorkbenchPreview(WorkbenchNavigationError::Protection));
        }
        let protection = self.protection.iter().map(String::as_str).collect::<Vec<_>>();
        let custom_rules;
        let mode = match &self.mode {
            WorkbenchMode::Conservative => WorkbenchNavigationMode::Conservative,
            WorkbenchMode::Standard => WorkbenchNavigationMode::Standard,
            WorkbenchMode::Custom { rule_ids } => {
                if rule_ids.len() > 2 {
                    return Err(EditorialError::WorkbenchPreview(WorkbenchNavigationError::Rule));
                }
                custom_rules = rule_ids.iter().map(String::as_str).collect::<Vec<_>>();
                WorkbenchNavigationMode::Custom(&custom_rules)
            }
            WorkbenchMode::Deep => WorkbenchNavigationMode::Deep,
        };
        f(WorkbenchEditorialRequest { scope, mode, protection: &protection })
    }
}

impl StudioEditorialHost {
    pub fn preview_workbench(&mut self, r: StudioWorkbenchPreviewRequest) -> Result<EditorialPreview, String> {
        if let Some(active) = self.workbench_slot.as_mut() { active.pending = None; }
        if r.draft_id.is_empty() || r.draft_id.len() > 200 || !r.draft_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || r.scope.is_empty() || r.scope.len() > 128_000 || r.source.len() > 256 * 1024
            || r.source.get(r.scope.start..r.scope.end).is_none()
        { return Err("Invalid bounded draft or UTF-8 scope.".into()); }
        let offer = self.next_offer.checked_add(1).filter(|n| *n <= WIRE_MAX).ok_or("End of local preview capacity.")?;
        let is_same_context = self.workbench_slot.as_ref().is_some_and(|s| s.draft_id == r.draft_id && s.source == r.source && s.scope == r.scope);
        let mut replacement = if is_same_context { None } else {
            let epoch_base = self.next_epoch.checked_add(EPOCH_STEP).filter(|n| *n <= WIRE_MAX - EPOCH_STEP)
                .ok_or("End of local review capacity.")?;
            let session = EditorialSession::new(AuthorSource::new(r.source.clone()), r.scope).map_err(|error| error.to_string())?;
            Some(Active { draft_id: r.draft_id, source: r.source, scope: r.scope, epoch_base, session, pending: None })
        };
        let active = replacement.as_mut().or(self.workbench_slot.as_mut()).ok_or("No Workbench session.")?;
        let mut preview = r.settings.run(r.scope, |request| active.session.preview_workbench_navigation(request)).map_err(|e| e.to_string())?;
        active.pending = Some((offer, preview.preview_id));
        preview.preview_id = offer;
        preview.revision = active.wire_revision();
        self.next_offer = offer;
        if let Some(active) = replacement {
            self.next_epoch = active.epoch_base;
            self.workbench_slot = Some(active);
        }
        Ok(preview)
    }

    /// Only the explicitly approved IDs from this Workbench offer may be applied.
    pub fn approve_workbench(&mut self, r: StudioWorkbenchApprovalRequest) -> StudioEditorialResult {
        let Some(active) = self.workbench_slot.as_mut() else { return stale() };
        let Some((offer, local_id)) = active.pending else { return stale() };
        if offer != r.preview_id { return stale() }
        active.pending = None;
        if active.scope != r.scope || !active.matches(&r.draft_id, &r.source, r.current_revision) { return stale() }
        if r.patch_ids.is_empty() || r.patch_ids.len() > 128 { return unavailable(EditorialError::InvalidSelection) }
        let result = r.settings.run(r.scope, |request| {
            active.session.apply_workbench_human_approved(local_id, active.session.revision(), &r.source, request, &r.patch_ids)
        });
        match result {
            Ok(_) => {},
            Err(EditorialError::StaleWorkbenchContext) => return stale(),
            Err(error) => return unavailable(error),
        }
        match active.session.effective_text() {
            Ok(effective_text) => StudioEditorialResult::Applied { revision: active.wire_revision(), effective_text, rollback_available: active.session.can_rollback() },
            Err(error) => unavailable(error),
        }
    }

    /// Preview the structure of the currently applied Workbench snapshot without
    /// touching the original text or consuming the available rollback.
    pub fn preview_workbench_structure(&self, r: StudioWorkbenchRollbackRequest) -> Result<crate::BookAst, String> {
        let active = self.workbench_slot.as_ref().ok_or("没有可预览的原生清洗稿。")?;
        if active.scope != r.scope
            || active.scope != Span::new(0, active.source.len())
            || !active.matches(&r.draft_id, &r.source, r.current_revision)
            || !active.session.can_rollback()
        {
            return Err("请先应用完整原文的原生清洗建议，再预览当前版本。".into());
        }
        let effective = active.session.effective_text().map_err(|error| error.to_string())?;
        // Both source and overlay are already strict UTF-8 Rust text; only the
        // structural reading view consumes a leading BOM. Rollback stays exact.
        let text = effective.strip_prefix('\u{feff}').unwrap_or(&effective);
        if text.trim().is_empty() {
            return Err("清洗稿没有可导入的内容。".into());
        }
        let (book, _) = abf_ingest::structure::reconstruct(text, "清洗稿");
        let ast = crate::book_to_ast(&book, "txt", Some("UTF-8".into()), None);
        if !ast.chapters.iter().flat_map(|chapter| chapter.blocks.iter())
            .any(|block| !matches!(block.kind.as_str(), "heading" | "separator") && !block.text.trim().is_empty())
        {
            return Err("清洗稿没有可导入的正文。".into());
        }
        Ok(ast)
    }

    pub fn rollback_workbench(&mut self, r: StudioWorkbenchRollbackRequest) -> StudioEditorialResult {
        let Some(active) = self.workbench_slot.as_mut() else { return stale() };
        if active.scope != r.scope || !active.matches(&r.draft_id, &r.source, r.current_revision) { return stale() }
        active.pending = None;
        if let Err(error) = active.session.rollback_human_approved() { return unavailable(error) }
        match active.session.effective_text() {
            Ok(effective_text) => StudioEditorialResult::RolledBack { revision: active.wire_revision(), effective_text, rollback_available: active.session.can_rollback() },
            Err(error) => unavailable(error),
        }
    }
}

#[cfg(test)]
mod workbench_host_tests {
    use super::*;

    #[test]
    fn workbench_wire_tokens_do_not_cross_l2_and_failed_preview_retires_offer() {
        let mut host = StudioEditorialHost::default();
        let source = "\u{feff}上一章 | 目录 | 下一章\r\n正文\r\n上一章 | 目录 | 下一章\n";
        let scope = Span::new(0, source.len());
        let settings = || WorkbenchSettings { mode: WorkbenchMode::Conservative, protection: vec![] };
        let preview = |settings| StudioWorkbenchPreviewRequest {
            draft_id: "draft".into(), source: source.into(), scope, settings,
        };
        let approve = |p: &EditorialPreview, settings| StudioWorkbenchApprovalRequest {
            draft_id: "draft".into(), source: source.into(), scope, settings,
            current_revision: p.revision, preview_id: p.preview_id, patch_ids: vec![p.patches[0].id],
        };
        let l2 = host.preview(StudioEditorialPreviewRequest { draft_id: "draft".into(), source: source.into(), scope }).unwrap();
        let p = host.preview_workbench(preview(settings())).unwrap();
        assert_ne!(l2.preview_id, p.preview_id);
        assert_ne!(l2.revision, p.revision);
        assert_eq!(p.patches.len(), 2);
        assert!(matches!(host.approve_selection(StudioEditorialApprovalRequest {
            draft_id: "draft".into(), source: source.into(), current_revision: p.revision, preview_id: p.preview_id,
            patch_ids: vec![p.patches[0].id],
        }), StudioEditorialResult::Stale { .. }));
        let changed = WorkbenchSettings { mode: WorkbenchMode::Standard, protection: vec![] };
        assert!(matches!(host.approve_workbench(approve(&p, changed)), StudioEditorialResult::Stale { .. }));
        assert!(matches!(host.approve_workbench(approve(&p, settings())), StudioEditorialResult::Stale { .. }));
        let p = host.preview_workbench(preview(settings())).unwrap();
        let oversized = "上一章 | 目录 | 下一章\n".repeat(129);
        let mut limited = preview(settings());
        limited.scope = Span::new(0, oversized.len());
        limited.source = oversized;
        assert!(host.preview_workbench(limited).is_err());
        assert!(matches!(host.approve_workbench(approve(&p, settings())), StudioEditorialResult::Stale { .. }));
        let p = host.preview_workbench(preview(settings())).unwrap();
        assert_eq!(host.approve_workbench(approve(&p, settings())), StudioEditorialResult::Applied {
            revision: p.revision + 1, effective_text: "\u{feff}正文\r\n上一章 | 目录 | 下一章\n".into(), rollback_available: true,
        });
        assert_eq!(host.rollback_workbench(StudioWorkbenchRollbackRequest {
            draft_id: "draft".into(), source: source.into(), scope, current_revision: p.revision + 1,
        }), StudioEditorialResult::RolledBack {
            revision: p.revision + 2, effective_text: source.into(), rollback_available: false,
        });
    }
}


#[cfg(test)]
mod workbench_structure_tests {
    use super::*;

    #[test]
    fn structure_preview_requires_current_applied_full_snapshot_and_does_not_consume_rollback() {
        let mut host = StudioEditorialHost::default();
        let nav = "上一章 | 目录 | 下一章\r\n";
        let source = format!("\u{feff}第一章 夜雨\r\n\r\n{nav}甲段正文。\r\n\r\n第二章 晨光\r\n\r\n乙段正文。\r\n");
        let scope = Span::new(0, source.len());
        let settings = || WorkbenchSettings { mode: WorkbenchMode::Conservative, protection: vec![] };
        let identity = |revision| StudioWorkbenchRollbackRequest {
            draft_id: "draft".into(), source: source.clone(), scope, current_revision: revision,
        };
        let preview = host.preview_workbench(StudioWorkbenchPreviewRequest {
            draft_id: "draft".into(), source: source.clone(), scope, settings: settings(),
        }).unwrap();
        assert!(host.preview_workbench_structure(identity(preview.revision)).is_err());
        assert_eq!(preview.patches.len(), 1);
        let applied = host.approve_workbench(StudioWorkbenchApprovalRequest {
            draft_id: "draft".into(), source: source.clone(), scope, settings: settings(),
            current_revision: preview.revision, preview_id: preview.preview_id, patch_ids: vec![preview.patches[0].id],
        });
        let StudioEditorialResult::Applied { revision, effective_text, .. } = applied else { panic!("expected applied revision") };
        assert_eq!(effective_text, source.replace(nav, ""));
        assert!(host.preview_workbench_structure(identity(revision - 1)).is_err());
        let changed_source = StudioWorkbenchRollbackRequest { source: effective_text.clone(), ..identity(revision) };
        assert!(host.preview_workbench_structure(changed_source).is_err());
        let changed_scope = StudioWorkbenchRollbackRequest { scope: Span::new(3, source.len()), ..identity(revision) };
        assert!(host.preview_workbench_structure(changed_scope).is_err());
        let ast = host.preview_workbench_structure(identity(revision)).unwrap();
        assert_eq!(ast.source_kind, "txt");
        assert_eq!(ast.chapters.len(), 2);
        assert!(ast.chapters[0].title.contains("夜雨"));
        assert!(ast.chapters[1].title.contains("晨光"));
        let text: Vec<_> = ast.chapters.iter().flat_map(|ch| ch.blocks.iter().map(|block| block.text.as_str())).collect();
        assert!(text.contains(&"甲段正文。"));
        assert!(text.contains(&"乙段正文。"));
        assert!(!text.iter().any(|block| block.contains("下一章")));
        assert!(host.preview_workbench_structure(identity(revision)).is_ok());
        assert_eq!(host.rollback_workbench(identity(revision)), StudioEditorialResult::RolledBack {
            revision: revision + 1, effective_text: source.clone(), rollback_available: false,
        });
        assert!(host.preview_workbench_structure(identity(revision)).is_err());
        assert!(host.preview_workbench_structure(identity(revision + 1)).is_err());
    }
}
