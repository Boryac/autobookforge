//! Git 风格 Diff 审校台：逐条审校（accept）/ 回滚（revert）/ 一键剥离（strip_all），
//! 并输出统一 diff（unified diff）供人工核对。
//!
//! 所有操作只改内存中的补丁状态，再通过 [`abf_ir::Overlay`] 合成为“生效文本”；原文
//! （[`abf_ir::AuthorSource`]）始终只读，可随时还原。

use std::collections::HashSet;

use abf_ir::{content_fingerprint, text_fingerprint, AuthorSource, Overlay, OverlayError};
use serde::{Deserialize, Serialize};

use crate::patch::{PatchKind, PatchStatus, ProofPatch};

/// Diff 行标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffTag {
    Equal,
    Delete,
    Insert,
}

/// 一行 diff。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub tag: DiffTag,
    pub text: String,
}

/// 行级最优 diff（LCS）。
///
/// 对超大输入（行数乘积超过阈值）退化为“先全删后全插”，避免 O(n·m) 内存爆炸。
pub fn diff_lines(a: &str, b: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = a.split('\n').collect();
    let b: Vec<&str> = b.split('\n').collect();
    let n = a.len();
    let m = b.len();

    if n.saturating_mul(m) > 4_000_000 {
        let mut out = Vec::with_capacity(n + m);
        for x in &a {
            out.push(DiffLine {
                tag: DiffTag::Delete,
                text: (*x).to_string(),
            });
        }
        for y in &b {
            out.push(DiffLine {
                tag: DiffTag::Insert,
                text: (*y).to_string(),
            });
        }
        return out;
    }

    // LCS DP。
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine {
                tag: DiffTag::Equal,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                tag: DiffTag::Delete,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                tag: DiffTag::Insert,
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            tag: DiffTag::Delete,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            tag: DiffTag::Insert,
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

/// 生成统一 diff（`---/+++/@@` 头 + 上下文行）。无差异返回空串。
pub fn unified_diff(original: &str, revised: &str, context: usize) -> String {
    let d = diff_lines(original, revised);
    if d.iter().all(|l| l.tag == DiffTag::Equal) {
        return String::new();
    }

    // 预计算每行对应的旧/新行号（1 基）。
    let mut meta = Vec::with_capacity(d.len());
    let (mut oldno, mut newno) = (1usize, 1usize);
    for l in &d {
        meta.push((oldno, newno));
        match l.tag {
            DiffTag::Equal => {
                oldno += 1;
                newno += 1;
            }
            DiffTag::Delete => oldno += 1,
            DiffTag::Insert => newno += 1,
        }
    }

    let changes: Vec<usize> = d
        .iter()
        .enumerate()
        .filter(|(_, l)| l.tag != DiffTag::Equal)
        .map(|(i, _)| i)
        .collect();
    if changes.is_empty() {
        return String::new();
    }

    // 按上下文把相邻改动聚成 hunk。
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut gs = changes[0];
    let mut ge = changes[0];
    for &c in &changes[1..] {
        if c <= ge + 2 * context + 1 {
            ge = c;
        } else {
            groups.push((gs, ge));
            gs = c;
            ge = c;
        }
    }
    groups.push((gs, ge));

    let mut out = String::new();
    out.push_str("--- 原文\n+++ 修订\n");
    for (gs, ge) in groups {
        let lo = gs.saturating_sub(context);
        let hi = (ge + context).min(d.len() - 1);
        let old_start = meta[lo].0;
        let new_start = meta[lo].1;
        let old_count = d[lo..=hi]
            .iter()
            .filter(|l| l.tag != DiffTag::Insert)
            .count();
        let new_count = d[lo..=hi]
            .iter()
            .filter(|l| l.tag != DiffTag::Delete)
            .count();
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for l in &d[lo..=hi] {
            let prefix = match l.tag {
                DiffTag::Equal => ' ',
                DiffTag::Delete => '-',
                DiffTag::Insert => '+',
            };
            out.push(prefix);
            out.push_str(&l.text);
            out.push('\n');
        }
    }
    out
}

/// 审校台：对一组补丁做逐条审校 / 回滚 / 剥离。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewConsole {
    source: String,
    patches: Vec<ProofPatch>,
}

/// Exact source/action coordinates for an explicit approval, not an identity credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalTicket {
    pub patch_id: u32,
    pub source_blake3: String,
    pub action_blake3: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReviewApprovalError {
    #[error("Patch ID is missing or ambiguous.")]
    PatchIdentity,
    #[error("Source or patch changed since approval was prepared.")]
    StaleTicket,
    #[error("Only a pending patch can be approved using an exact ticket.")]
    NotProposed,
    #[error("Patch metadata or original span does not match the current source.")]
    InvalidPatch,
    #[error("Approval would create overlapping operations.")]
    Overlap,
}

fn action_fingerprint(patch: &ProofPatch) -> Result<String, ReviewApprovalError> {
    let material = serde_json::to_vec(&(
        patch.id,
        patch.span,
        patch.kind,
        patch.level,
        patch.status,
        text_fingerprint(&patch.original),
        patch.replacement.as_deref().map(text_fingerprint),
    ))
    .map_err(|_| ReviewApprovalError::InvalidPatch)?;
    Ok(content_fingerprint(&material))
}

impl ReviewConsole {
    pub fn new(source: AuthorSource, patches: Vec<ProofPatch>) -> Self {
        Self {
            source: source.as_str().to_string(),
            patches,
        }
    }

    pub fn source_text(&self) -> &str {
        &self.source
    }

    pub fn patches(&self) -> &[ProofPatch] {
        &self.patches
    }

    pub fn proposed_count(&self) -> usize {
        self.patches
            .iter()
            .filter(|p| p.status == PatchStatus::Proposed)
            .count()
    }

    pub fn accepted_count(&self) -> usize {
        self.patches
            .iter()
            .filter(|p| p.status == PatchStatus::Accepted)
            .count()
    }

    fn unique_index(&self, id: u32) -> Result<usize, ReviewApprovalError> {
        let mut matches = self
            .patches
            .iter()
            .enumerate()
            .filter(|(_, patch)| patch.id == id);
        let index = matches
            .next()
            .map(|(index, _)| index)
            .ok_or(ReviewApprovalError::PatchIdentity)?;
        if matches.next().is_some() {
            return Err(ReviewApprovalError::PatchIdentity);
        }
        Ok(index)
    }

    fn find_mut(&mut self, id: u32) -> Option<&mut ProofPatch> {
        let index = self.unique_index(id).ok()?;
        self.patches.get_mut(index)
    }

    fn check_patch(&self, patch: &ProofPatch) -> Result<(), ReviewApprovalError> {
        if patch.span.slice(&self.source) != Some(patch.original.as_str())
            || !matches!(
                (patch.kind, &patch.replacement),
                (PatchKind::Review, Some(_)) | (PatchKind::Strip, None)
            )
        {
            return Err(ReviewApprovalError::InvalidPatch);
        }
        Ok(())
    }

    fn commit_acceptance(&mut self, individual: Option<usize>) -> Result<(), ReviewApprovalError> {
        let mut ids = HashSet::new();
        let mut spans = Vec::new();
        for (index, patch) in self.patches.iter().enumerate() {
            if individual.is_some_and(|selected| selected != index) && !patch.is_accepted() {
                continue;
            }
            if !ids.insert(patch.id) {
                return Err(ReviewApprovalError::PatchIdentity);
            }
            self.check_patch(patch)?;
            spans.push(patch.span);
        }
        // Same span ordering and crossing rule as Overlay::apply.
        spans.sort_unstable_by_key(|span| (span.start, span.end));
        if spans.windows(2).any(|pair| pair[1].start < pair[0].end) {
            return Err(ReviewApprovalError::Overlap);
        }
        if let Some(index) = individual {
            self.patches[index].status = PatchStatus::Accepted;
        } else {
            for patch in &mut self.patches {
                patch.status = PatchStatus::Accepted;
            }
        }
        Ok(())
    }

    /// Prepare an exact ticket for the current pending action. This does not accept it.
    pub fn approval_ticket(&self, id: u32) -> Result<ApprovalTicket, ReviewApprovalError> {
        let patch = &self.patches[self.unique_index(id)?];
        if patch.status != PatchStatus::Proposed {
            return Err(ReviewApprovalError::NotProposed);
        }
        self.check_patch(patch)?;
        Ok(ApprovalTicket {
            patch_id: id,
            source_blake3: text_fingerprint(&self.source),
            action_blake3: action_fingerprint(patch)?,
        })
    }

    /// Accept only the exact current action. A failure never changes any status.
    pub fn accept_exact(&mut self, ticket: &ApprovalTicket) -> Result<(), ReviewApprovalError> {
        let index = self.unique_index(ticket.patch_id)?;
        let patch = &self.patches[index];
        if text_fingerprint(&self.source) != ticket.source_blake3
            || action_fingerprint(patch)? != ticket.action_blake3
        {
            return Err(ReviewApprovalError::StaleTicket);
        }
        if patch.status != PatchStatus::Proposed {
            return Err(ReviewApprovalError::NotProposed);
        }
        self.commit_acceptance(Some(index))
    }

    /// Compatibility entry point for a local approval without a snapshot ticket.
    pub fn accept(&mut self, id: u32) -> bool {
        self.unique_index(id)
            .and_then(|index| self.commit_acceptance(Some(index)))
            .is_ok()
    }

    /// 驳回某条补丁。
    pub fn reject(&mut self, id: u32) -> bool {
        match self.find_mut(id) {
            Some(p) => {
                p.status = PatchStatus::Rejected;
                true
            }
            None => false,
        }
    }

    /// 回滚某条补丁（恢复到待审）。
    pub fn revert(&mut self, id: u32) -> bool {
        match self.find_mut(id) {
            Some(p) => {
                p.status = PatchStatus::Proposed;
                true
            }
            None => false,
        }
    }

    /// Explicit bulk approval succeeds only when the entire selection is valid.
    pub fn accept_all_checked(&mut self) -> Result<(), ReviewApprovalError> {
        self.commit_acceptance(None)
    }

    /// Compatibility entry point: an invalid selection leaves every status unchanged.
    pub fn accept_all(&mut self) {
        let _ = self.accept_all_checked();
    }

    pub fn reject_all(&mut self) {
        for p in &mut self.patches {
            p.status = PatchStatus::Rejected;
        }
    }

    /// 一键剥离：丢弃全部建议（叠加层清空，还原为原文）。
    pub fn strip_all(&mut self) {
        self.patches.clear();
    }

    /// 由已采纳补丁构建叠加层。
    pub fn overlay(&self) -> Overlay {
        let mut ov = Overlay::new();
        for p in self
            .patches
            .iter()
            .filter(|p| p.status == PatchStatus::Accepted)
        {
            ov.push(p.to_overlay_op());
        }
        ov
    }

    /// 合成生效文本（原文只读）。
    pub fn effective_text(&self) -> Result<String, OverlayError> {
        let src = AuthorSource::new(self.source.clone());
        self.overlay().apply(&src)
    }

    /// 原文 vs 生效文本的统一 diff。
    pub fn unified_diff(&self) -> Result<String, OverlayError> {
        let revised = self.effective_text()?;
        Ok(unified_diff(&self.source, &revised, 3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::{PatchStatus, ProofLevel, ProofPatch};
    use abf_ir::Span;

    #[test]
    fn single_acceptance_refuses_wrong_source_text_and_crossing_actions_before_status_change() {
        let text = "甲乙丙\r\n丁。";
        let mut review = ReviewConsole::new(
            AuthorSource::new(text),
            vec![
                ProofPatch::review(
                    1,
                    Span::new(0, 6),
                    "甲乙",
                    "甲",
                    ProofLevel::L1,
                    "精确",
                    1.0,
                ),
                ProofPatch::review(
                    2,
                    Span::new(3, 9),
                    "乙丙",
                    "丙",
                    ProofLevel::L1,
                    "冲突",
                    1.0,
                ),
                ProofPatch::strip(3, Span::new(0, 3), "不是原片段", ProofLevel::L1, "过期"),
                ProofPatch::strip(4, Span::new(1, 3), "", ProofLevel::L1, "字符中间"),
            ],
        );
        assert!(!review.accept(3));
        assert!(!review.accept(4));
        assert_eq!(review.accepted_count(), 0);
        assert!(review.accept(1));
        let before = review.effective_text().unwrap();
        assert!(!review.accept(2));
        assert_eq!(review.accepted_count(), 1);
        assert_eq!(review.effective_text().unwrap(), before);
        assert!(review.revert(1));
        assert_eq!(review.effective_text().unwrap(), text);
        assert_eq!(review.source_text(), text);
    }

    #[test]
    fn legacy_bulk_acceptance_never_creates_a_partially_or_invalidly_applied_selection() {
        let text = "before\r\nafter";
        let mut review = ReviewConsole::new(
            AuthorSource::new(text),
            vec![
                ProofPatch::review(
                    1,
                    Span::new(0, 6),
                    "before",
                    "left",
                    ProofLevel::L1,
                    "a",
                    1.0,
                ),
                ProofPatch::review(2, Span::new(3, 6), "ore", "end", ProofLevel::L1, "b", 1.0),
            ],
        );
        assert!(review.reject(1));
        review.accept_all();
        assert_eq!(review.accepted_count(), 0);
        assert_eq!(review.patches()[0].status, PatchStatus::Rejected);
        assert_eq!(review.patches()[1].status, PatchStatus::Proposed);
        assert_eq!(review.effective_text().unwrap(), text);
    }

    #[test]
    fn exact_approval_rejects_changed_source_action_or_status_and_undo_restores_bytes() {
        let text = "甲乙\r\n以后。";
        let make = |source: &str, replacement: &str| {
            ReviewConsole::new(
                AuthorSource::new(source),
                vec![ProofPatch::review(
                    1,
                    Span::new(0, 3),
                    "甲",
                    replacement,
                    ProofLevel::L1,
                    "review",
                    1.0,
                )],
            )
        };
        let mut current = make(text, "丙");
        let ticket = current.approval_ticket(1).unwrap();
        for mut stale in [make("甲乙\r\n从前。", "丙"), make(text, "丁")] {
            assert_eq!(
                stale.accept_exact(&ticket),
                Err(ReviewApprovalError::StaleTicket)
            );
            assert_eq!(stale.accepted_count(), 0);
        }
        assert!(current.reject(1));
        assert_eq!(
            current.accept_exact(&ticket),
            Err(ReviewApprovalError::StaleTicket)
        );
        assert_eq!(current.patches()[0].status, PatchStatus::Rejected);
        assert!(current.revert(1));
        let fresh = current.approval_ticket(1).unwrap();
        current.accept_exact(&fresh).unwrap();
        assert_eq!(current.effective_text().unwrap(), "丙乙\r\n以后。");
        assert!(current.revert(1));
        assert_eq!(current.effective_text().unwrap(), text);
        assert_eq!(current.source_text(), text);
    }

    #[test]
    fn duplicate_ids_fail_closed_for_single_bulk_and_ticket_actions() {
        let mut current = console();
        current.patches[1].id = current.patches[0].id;
        assert_eq!(
            current.approval_ticket(1),
            Err(ReviewApprovalError::PatchIdentity)
        );
        assert_eq!(
            current.accept_all_checked(),
            Err(ReviewApprovalError::PatchIdentity)
        );
        assert!(!current.accept(1));
        assert!(!current.revert(1));
        assert_eq!(current.accepted_count(), 0);
    }

    fn console() -> ReviewConsole {
        let src = AuthorSource::new("中文广告正文");
        let patches = vec![
            ProofPatch::strip(1, Span::new(6, 12), "广告", ProofLevel::L1, "去广告"),
            ProofPatch::review(
                2,
                Span::new(12, 18),
                "正文",
                "内容",
                ProofLevel::L2,
                "润色",
                0.9,
            ),
        ];
        ReviewConsole::new(src, patches)
    }

    #[test]
    fn accept_reject_revert_flow() {
        let mut c = console();
        assert_eq!(c.effective_text().unwrap(), "中文广告正文");
        assert!(c.accept(1));
        assert_eq!(c.effective_text().unwrap(), "中文正文");
        assert_eq!(c.accepted_count(), 1);
        assert!(c.revert(1));
        assert_eq!(c.effective_text().unwrap(), "中文广告正文");
        assert!(c.reject(2));
        assert_eq!(c.patches()[1].status, PatchStatus::Rejected);
        c.accept_all();
        assert_eq!(c.effective_text().unwrap(), "中文内容");
    }

    #[test]
    fn strip_all_restores_original() {
        let mut c = console();
        c.accept_all();
        c.strip_all();
        assert_eq!(c.effective_text().unwrap(), "中文广告正文");
        assert!(c.patches().is_empty());
    }

    #[test]
    fn unified_diff_has_hunk() {
        let d = unified_diff("a\nb\nc\n", "a\nB\nc\n", 1);
        assert!(d.contains("@@"));
        assert!(d.contains("-b"));
        assert!(d.contains("+B"));
    }
}
