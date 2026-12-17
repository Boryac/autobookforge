//! Git 风格 Diff 审校台：逐条审校（accept）/ 回滚（revert）/ 一键剥离（strip_all），
//! 并输出统一 diff（unified diff）供人工核对。
//!
//! 所有操作只改内存中的补丁状态，再通过 [`abf_ir::Overlay`] 合成为“生效文本”；原文
//! （[`abf_ir::AuthorSource`]）始终只读，可随时还原。

use abf_ir::{AuthorSource, Overlay, OverlayError};
use serde::{Deserialize, Serialize};

use crate::patch::{PatchStatus, ProofPatch};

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

    fn find_mut(&mut self, id: u32) -> Option<&mut ProofPatch> {
        self.patches.iter_mut().find(|p| p.id == id)
    }

    /// 审校通过某条补丁。
    pub fn accept(&mut self, id: u32) -> bool {
        match self.find_mut(id) {
            Some(p) => {
                p.status = PatchStatus::Accepted;
                true
            }
            None => false,
        }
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

    pub fn accept_all(&mut self) {
        for p in &mut self.patches {
            p.status = PatchStatus::Accepted;
        }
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
