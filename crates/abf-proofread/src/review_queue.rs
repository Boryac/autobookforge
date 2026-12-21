//! Presentation-only review filters and exact-match reusable allowlist.
//! Never modifies patches, approval status, author source or overlay.

use crate::{PatchStatus, ProofLevel, ProofPatch};
use serde::{Deserialize, Serialize};

const MAX_ENTRIES: usize = 128;
const MAX_FINGERPRINT_BYTES: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewCategory {
    Spelling,
    Punctuation,
    Terminology,
    Consistency,
    Format,
    Other,
}

/// Stable review identifiers for rules recognized from the current engine.
/// Free-form suggestions are never assigned a deterministic rule identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRule {
    IdiomTypo,
    RepeatedCharacter,
    RepeatedWord,
    RepeatedPunctuation,
    CanonicalTerm,
    MojibakeRepair,
    UnicodeNfc,
    InvisibleControl,
    Other,
}

impl ReviewRule {
    pub fn of(patch: &ProofPatch) -> Self {
        use ReviewRule::*;
        match (patch.level, patch.reason.as_str()) {
            (ProofLevel::L2, "成语/固定搭配错字") => IdiomTypo,
            (ProofLevel::L2, "叠字笔误") => RepeatedCharacter,
            (ProofLevel::L2, "叠词笔误（ABAB）") => RepeatedWord,
            (ProofLevel::L2, "重复标点") => RepeatedPunctuation,
            (ProofLevel::L2, "专有名词一致性（疑似笔误）") => CanonicalTerm,
            (ProofLevel::L1, "Mojibake 反向修复（UTF-8 误按 Latin-1/Windows-1252 解码）") => {
                MojibakeRepair
            }
            (ProofLevel::L1, "Unicode NFC 归一化") => UnicodeNfc,
            (ProofLevel::L1, reason) if reason.starts_with("剥离隐形/零宽控制字符 U+") => {
                InvisibleControl
            }
            _ => Other,
        }
    }

    pub fn categories(self) -> &'static [ReviewCategory] {
        use ReviewCategory as Category;
        match self {
            Self::IdiomTypo | Self::RepeatedCharacter | Self::RepeatedWord => &[Category::Spelling],
            Self::RepeatedPunctuation => &[Category::Punctuation],
            Self::CanonicalTerm => &[Category::Terminology, Category::Consistency],
            Self::MojibakeRepair | Self::UnicodeNfc | Self::InvisibleControl => &[Category::Format],
            Self::Other => &[Category::Other],
        }
    }
}

/// Opt-in keyed exception; never supports substrings, regexes or unrestricted exclusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewAllowlistEntry {
    pub rule: ReviewRule,
    pub original: String,
    pub replacement: Option<String>,
}

impl ReviewAllowlistEntry {
    pub fn from_patch(patch: &ProofPatch) -> Result<Self, ReviewAllowlistError> {
        let entry = Self {
            rule: ReviewRule::of(patch),
            original: patch.original.clone(),
            replacement: patch.replacement.clone(),
        };
        entry.validate()?;
        Ok(entry)
    }

    fn validate(&self) -> Result<(), ReviewAllowlistError> {
        // Do not allowlist formatting corrections such as invisible controls;
        // exceptions are only for the four known classes of editorial suggestions.
        if !matches!(
            self.rule,
            ReviewRule::IdiomTypo
                | ReviewRule::RepeatedCharacter
                | ReviewRule::RepeatedWord
                | ReviewRule::RepeatedPunctuation
                | ReviewRule::CanonicalTerm
        ) || self.original.is_empty()
            || self.original.len() > MAX_FINGERPRINT_BYTES
            || self
                .replacement
                .as_ref()
                .is_some_and(|s| s.len() > MAX_FINGERPRINT_BYTES)
        {
            return Err(ReviewAllowlistError::InvalidEntry);
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ReviewAllowlistError {
    #[error("allowlist only accepts known editorial suggestions with bounded exact text")]
    InvalidEntry,
    #[error("allowlist is at capacity (128 entries)")]
    Capacity,
}

/// Serialized as an array of exact matches. IO and persistence belong to the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    try_from = "Vec<ReviewAllowlistEntry>",
    into = "Vec<ReviewAllowlistEntry>"
)]
pub struct ReviewAllowlist(Vec<ReviewAllowlistEntry>);

impl ReviewAllowlist {
    pub fn insert(&mut self, entry: ReviewAllowlistEntry) -> Result<bool, ReviewAllowlistError> {
        entry.validate()?;
        if self.0.contains(&entry) {
            return Ok(false);
        }
        if self.0.len() >= MAX_ENTRIES {
            return Err(ReviewAllowlistError::Capacity);
        }
        self.0.push(entry);
        Ok(true)
    }

    pub fn remove(&mut self, entry: &ReviewAllowlistEntry) -> bool {
        let Some(index) = self.0.iter().position(|item| item == entry) else {
            return false;
        };
        self.0.remove(index);
        true
    }

    pub fn matches(&self, patch: &ProofPatch) -> bool {
        let rule = ReviewRule::of(patch);
        self.0.iter().any(|entry| {
            entry.rule == rule
                && entry.original == patch.original
                && entry.replacement == patch.replacement
        })
    }
}

impl TryFrom<Vec<ReviewAllowlistEntry>> for ReviewAllowlist {
    type Error = ReviewAllowlistError;

    fn try_from(entries: Vec<ReviewAllowlistEntry>) -> Result<Self, Self::Error> {
        if entries.len() > MAX_ENTRIES {
            return Err(ReviewAllowlistError::Capacity);
        }
        let mut allowlist = Self::default();
        for entry in entries {
            allowlist.insert(entry)?;
        }
        Ok(allowlist)
    }
}

impl From<ReviewAllowlist> for Vec<ReviewAllowlistEntry> {
    fn from(value: ReviewAllowlist) -> Self {
        value.0
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReviewFilter {
    /// Multiple selected categories are ORed; with levels and status they are ANDed.
    pub categories: Vec<ReviewCategory>,
    pub levels: Vec<ProofLevel>,
    pub statuses: Vec<PatchStatus>,
    /// Only unapplied pending suggestions may be hidden. Decisions remain visible.
    pub include_allowlisted: bool,
}

#[derive(Debug, Serialize)]
pub struct ReviewEntry<'a> {
    pub patch: &'a ProofPatch,
    pub rule: ReviewRule,
    pub categories: &'static [ReviewCategory],
    pub allowlisted: bool,
}

/// Returns source-ordered review rows; the original report/overlay is unchanged.
pub fn review_queue<'a>(
    patches: &'a [ProofPatch],
    filter: &ReviewFilter,
    allowlist: &ReviewAllowlist,
) -> Vec<ReviewEntry<'a>> {
    let mut rows: Vec<_> = patches
        .iter()
        .filter_map(|patch| {
            let rule = ReviewRule::of(patch);
            let categories = rule.categories();
            if (!filter.categories.is_empty()
                && !filter.categories.iter().any(|c| categories.contains(c)))
                || (!filter.levels.is_empty() && !filter.levels.contains(&patch.level))
                || (!filter.statuses.is_empty() && !filter.statuses.contains(&patch.status))
            {
                return None;
            }
            let allowlisted = allowlist.matches(patch);
            if patch.status == PatchStatus::Proposed && allowlisted && !filter.include_allowlisted {
                return None;
            }
            Some(ReviewEntry {
                patch,
                rule,
                categories,
                allowlisted,
            })
        })
        .collect();
    rows.sort_by_key(|row| (row.patch.span.start, row.patch.span.end, row.patch.id));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::Span;

    fn pending_punctuation(id: u32, at: usize) -> ProofPatch {
        ProofPatch::strip(id, Span::new(at, at + 3), "。", ProofLevel::L2, "重复标点")
    }

    #[test]
    fn filters_preserve_decisions_and_source_order_across_rescans() {
        let p = pending_punctuation(7, 100);
        let mut q = pending_punctuation(8, 4);
        q.status = PatchStatus::Accepted;
        let r = ProofPatch::review(
            9,
            Span::new(40, 43),
            "晓",
            "曉",
            ProofLevel::L2,
            "专有名词一致性（疑似笔误）",
            0.8,
        );
        let sources = [p.clone(), q.clone(), r];
        let entry = ReviewAllowlistEntry::from_patch(&p).unwrap();
        let mut allowlist = ReviewAllowlist::default();
        assert!(allowlist.insert(entry.clone()).unwrap());
        assert!(!allowlist.insert(entry.clone()).unwrap());

        let persisted = serde_json::to_string(&allowlist).unwrap();
        let mut restored: ReviewAllowlist = serde_json::from_str(&persisted).unwrap();
        let rows = review_queue(&sources, &ReviewFilter::default(), &restored);
        assert_eq!(
            rows.iter().map(|row| row.patch.id).collect::<Vec<_>>(),
            [8, 9]
        );
        assert!(rows[0].allowlisted);
        let filter = ReviewFilter {
            categories: vec![ReviewCategory::Consistency],
            ..Default::default()
        };
        let rows = review_queue(&sources, &filter, &restored);
        assert_eq!(
            rows[0].categories,
            &[ReviewCategory::Terminology, ReviewCategory::Consistency]
        );
        assert_eq!(sources[0].status, PatchStatus::Proposed);
        assert_eq!(sources[1], q);
        assert!(restored.remove(&entry));
        assert_eq!(
            review_queue(&sources, &ReviewFilter::default(), &restored).len(),
            3
        );
    }

    #[test]
    fn exact_override_does_not_apply_to_different_correction_or_model_suggestion() {
        let first = ProofPatch::review(
            1,
            Span::new(0, 3),
            "晓",
            "曉",
            ProofLevel::L2,
            "专有名词一致性（疑似笔误）",
            0.8,
        );
        let mut allowlist = ReviewAllowlist::default();
        allowlist
            .insert(ReviewAllowlistEntry::from_patch(&first).unwrap())
            .unwrap();
        let mut next = first.clone();
        next.replacement = Some("小".into());
        assert!(!allowlist.matches(&next));
        next = first.clone();
        next.original = "晓。".into();
        assert!(!allowlist.matches(&next));
        next = first.clone();
        next.level = ProofLevel::L4;
        assert_eq!(ReviewRule::of(&next), ReviewRule::Other);
        assert!(!allowlist.matches(&next));
        assert_eq!(
            ReviewAllowlistEntry::from_patch(&next),
            Err(ReviewAllowlistError::InvalidEntry)
        );

        for payload in [
            r#"[{"rule":"other","original":"任意","replacement":null}]"#,
            r#"[{"rule":"invisible_control","original":"a","replacement":null}]"#,
            r#"[{"rule":"canonical_term","originalness":"晓","replacement":null}]"#,
        ] {
            assert!(serde_json::from_str::<ReviewAllowlist>(payload).is_err());
        }
    }
}
