//! 社区提交 / 审核流程：状态机 + 审核清单 + 留痕事件。
//!
//! 状态迁移有严格守卫，任何越轨迁移都返回错误；审核清单把双闸门结果与文档 / 许可
//! 合规聚合成可勾选清单，全部通过方可 `Approved → Published`。

use serde::{Deserialize, Serialize};

use crate::pack::SkillPack;
use crate::validate::PackValidation;
use crate::SkillRegError;

/// 提交状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionState {
    /// 草稿。
    Draft,
    /// 已提交。
    Submitted,
    /// 审核中。
    InReview,
    /// 需修改。
    ChangesRequested,
    /// 已通过。
    Approved,
    /// 已发布。
    Published,
    /// 已拒绝。
    Rejected,
}

impl SubmissionState {
    /// 展示名。
    pub fn as_str(&self) -> &'static str {
        match self {
            SubmissionState::Draft => "draft",
            SubmissionState::Submitted => "submitted",
            SubmissionState::InReview => "in_review",
            SubmissionState::ChangesRequested => "changes_requested",
            SubmissionState::Approved => "approved",
            SubmissionState::Published => "published",
            SubmissionState::Rejected => "rejected",
        }
    }

    /// 是否允许迁移到 `next`。
    pub fn can_transition_to(&self, next: SubmissionState) -> bool {
        use SubmissionState::*;
        matches!(
            (self, next),
            (Draft, Submitted)
                | (Draft, Rejected)
                | (Submitted, InReview)
                | (Submitted, Rejected)
                | (InReview, ChangesRequested)
                | (InReview, Approved)
                | (InReview, Rejected)
                | (ChangesRequested, Submitted)
                | (Approved, Published)
                | (Approved, Rejected)
        )
    }
}

/// 一条审核事件（不可变留痕）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEvent {
    pub seq: usize,
    pub from: SubmissionState,
    pub to: SubmissionState,
    pub actor: String,
    #[serde(default)]
    pub note: String,
}

/// 一次社区提交。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub pack_name: String,
    pub version: String,
    pub state: SubmissionState,
    #[serde(default)]
    pub history: Vec<ReviewEvent>,
}

impl Submission {
    /// 以技能包建立草稿提交。
    pub fn new(pack: &SkillPack) -> Self {
        Self {
            pack_name: pack.manifest.name.clone(),
            version: pack.manifest.version.clone(),
            state: SubmissionState::Draft,
            history: Vec::new(),
        }
    }

    /// 执行一次状态迁移（守卫校验 + 留痕）。
    pub fn transition(
        &mut self,
        to: SubmissionState,
        actor: impl Into<String>,
        note: impl Into<String>,
    ) -> Result<(), SkillRegError> {
        let from = self.state;
        if !from.can_transition_to(to) {
            return Err(SkillRegError::State(format!(
                "不允许 {} → {}",
                from.as_str(),
                to.as_str()
            )));
        }
        self.history.push(ReviewEvent {
            seq: self.history.len(),
            from,
            to,
            actor: actor.into(),
            note: note.into(),
        });
        self.state = to;
        Ok(())
    }

    /// 提交。
    pub fn submit(&mut self, actor: impl Into<String>) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::Submitted, actor, "提交审核")
    }

    /// 进入审核。
    pub fn start_review(&mut self, actor: impl Into<String>) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::InReview, actor, "开始审核")
    }

    /// 要求修改。
    pub fn request_changes(
        &mut self,
        actor: impl Into<String>,
        note: impl Into<String>,
    ) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::ChangesRequested, actor, note)
    }

    /// 审核通过。
    pub fn approve(&mut self, actor: impl Into<String>) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::Approved, actor, "审核通过")
    }

    /// 发布。
    pub fn publish(&mut self, actor: impl Into<String>) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::Published, actor, "发布到社区仓库")
    }

    /// 拒绝。
    pub fn reject(
        &mut self,
        actor: impl Into<String>,
        note: impl Into<String>,
    ) -> Result<(), SkillRegError> {
        self.transition(SubmissionState::Rejected, actor, note)
    }
}

/// 审核清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewChecklist {
    /// Schema 校验通过。
    pub schema_pass: bool,
    /// 幻觉防火墙通过。
    pub firewall_pass: bool,
    /// 许可合规。
    pub license_ok: bool,
    /// 文档完整（SKILL.md 正文非空）。
    pub docs_ok: bool,
    /// 无直出 HTML / 原文。
    pub no_direct_html: bool,
}

impl ReviewChecklist {
    /// 汇总双闸门结果 + 文档 / 许可。
    pub fn evaluate(pack: &SkillPack, validation: &PackValidation) -> Self {
        let schema_pass = !validation.issues.iter().any(|i| i.contains("Schema"));
        let firewall_pass = !validation.issues.iter().any(|i| i.contains("防火墙"));
        let license_ok =
            !pack.license_text.trim().is_empty() && !pack.manifest.license.trim().is_empty();
        let docs_ok = !pack.skill_md.trim().is_empty();
        Self {
            schema_pass,
            firewall_pass,
            license_ok,
            docs_ok,
            no_direct_html: firewall_pass,
        }
    }

    /// 是否全部通过。
    pub fn all_pass(&self) -> bool {
        self.schema_pass && self.firewall_pass && self.license_ok && self.docs_ok && self.no_direct_html
    }

    /// 未通过项清单。
    pub fn failures(&self) -> Vec<&'static str> {
        let mut f = Vec::new();
        if !self.schema_pass {
            f.push("Schema 校验");
        }
        if !self.firewall_pass {
            f.push("幻觉防火墙");
        }
        if !self.license_ok {
            f.push("许可合规");
        }
        if !self.docs_ok {
            f.push("文档完整");
        }
        if !self.no_direct_html {
            f.push("无直出 HTML");
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::SkillPackManifest;
    use std::collections::BTreeMap;

    fn pack() -> SkillPack {
        let m = SkillPackManifest {
            name: "p".into(),
            version: "1.0.0".into(),
            domain: "d".into(),
            output_schema: "art-direction".into(),
            author: String::new(),
            license: "MIT".into(),
            description: String::new(),
            tags: Vec::new(),
            min_engine: "0.1.0".into(),
        };
        SkillPack::from_parts(
            m,
            "---\nname: p\ndomain: d\noutput_schema: art-direction\n---\n# 规范\n",
            None,
            BTreeMap::new(),
            "MIT text",
        )
    }

    #[test]
    fn happy_path_state_machine() {
        let mut s = Submission::new(&pack());
        assert_eq!(s.state, SubmissionState::Draft);
        s.submit("alice").unwrap();
        s.start_review("bob").unwrap();
        s.approve("bob").unwrap();
        s.publish("carol").unwrap();
        assert_eq!(s.state, SubmissionState::Published);
        assert_eq!(s.history.len(), 4);
    }

    #[test]
    fn illegal_transition_rejected() {
        let mut s = Submission::new(&pack());
        let err = s.publish("x").unwrap_err();
        assert!(matches!(err, SkillRegError::State(_)));
        assert_eq!(s.state, SubmissionState::Draft);
    }

    #[test]
    fn changes_requested_can_resubmit() {
        let mut s = Submission::new(&pack());
        s.submit("a").unwrap();
        s.start_review("b").unwrap();
        s.request_changes("b", "补充样例").unwrap();
        s.submit("a").unwrap();
        assert_eq!(s.state, SubmissionState::Submitted);
    }
}
