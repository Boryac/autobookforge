//! This capability review checks proposals, not bytecode, and does not grant platform access.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const EDITORIAL_SCOPE_SCHEMA: &str = "autobookforge.plugin-editorial-scope.v1";
const MAX_SCOPE: usize = 16 * 1024;
const MAX_PACKAGE: usize = 8 * 1024 * 1024;
const MAX_SOURCE: usize = 4 * 1024 * 1024;
const MAX_REVIEW_RANGE: usize = 16 * 1024;
const MAX_PROPOSAL: usize = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthorScope {
    schema: String,
    scope_id: String,
    plugin_id: String,
    source_blake3: String,
    package_blake3: String,
    regions: Vec<ReviewedRange>,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedRange {
    #[serde(rename(deserialize = "id"))]
    pub region_id: String,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    operation: String,
    scope_id: String,
    plugin_id: String,
    region_id: Option<String>,
    byte_start: Option<usize>,
    byte_end: Option<usize>,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorialDecision {
    EligibleForReadOnlyReview,
    DeniedInvalidProposal,
    DeniedStaleSnapshot,
    DeniedScope,
    DeniedOperation,
    DeniedRange,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct EditorialAudit {
    pub decision: EditorialDecision,
    pub range: Option<ReviewedRange>,
    pub executed: bool,
    pub source_disclosed: bool,
    pub files_read_or_written: bool,
}

impl EditorialAudit {
    fn denied(decision: EditorialDecision) -> Self {
        Self {
            decision,
            range: None,
            executed: false,
            source_disclosed: false,
            files_read_or_written: false,
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq, thiserror::Error)]
pub enum EditorialScopeError {
    #[error("editorial capability scope or snapshots are outside input limits")]
    InputLimit,
    #[error("editorial capability scope JSON does not match the strict author schema")]
    InvalidScope,
    #[error("editorial capability scope does not match the exact source and plugin package")]
    SnapshotMismatch,
    #[error(
        "editorial capability scope contains invalid, duplicate, or overlapping source regions"
    )]
    InvalidRegions,
}

/// Immutable byte snapshot plus independent author policy. The supplied package
/// is opaque: this type never parses, installs, dispatches or executes it.
pub struct EditorialGate<'a> {
    package: &'a [u8],
    source: &'a str,
    scope: AuthorScope,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && (s.as_bytes()[0].is_ascii_lowercase() || s.as_bytes()[0].is_ascii_digit())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || matches!(b, b'_' | b'-'))
}

impl<'a> EditorialGate<'a> {
    /// The caller, not the plugin, must supply the exact independently held author scope.
    pub fn from_author_scope(
        package: &'a [u8],
        source: &'a str,
        author_scope_json: &[u8],
    ) -> Result<Self, EditorialScopeError> {
        if package.is_empty()
            || package.len() > MAX_PACKAGE
            || source.is_empty()
            || source.len() > MAX_SOURCE
            || source.contains('\0')
            || author_scope_json.is_empty()
            || author_scope_json.len() > MAX_SCOPE
        {
            return Err(EditorialScopeError::InputLimit);
        }
        let mut scope: AuthorScope = serde_json::from_slice(author_scope_json)
            .map_err(|_| EditorialScopeError::InvalidScope)?;
        if scope.schema != EDITORIAL_SCOPE_SCHEMA
            || !valid_id(&scope.scope_id)
            || !valid_id(&scope.plugin_id)
        {
            return Err(EditorialScopeError::InvalidScope);
        }
        if blake3::hash(package).to_hex().as_str() != scope.package_blake3
            || blake3::hash(source.as_bytes()).to_hex().as_str() != scope.source_blake3
        {
            return Err(EditorialScopeError::SnapshotMismatch);
        }
        if scope.regions.is_empty() || scope.regions.len() > 16 {
            return Err(EditorialScopeError::InvalidRegions);
        }
        scope.regions.sort_by_key(|region| region.byte_start);
        let mut seen = BTreeSet::new();
        let mut prior_end = 0;
        for region in &scope.regions {
            if !valid_id(&region.region_id)
                || !seen.insert(region.region_id.as_str())
                || region.byte_start < prior_end
                || region.byte_start >= region.byte_end
                || !source.is_char_boundary(region.byte_start)
                || !source.is_char_boundary(region.byte_end)
            {
                return Err(EditorialScopeError::InvalidRegions);
            }
            prior_end = region.byte_end;
        }
        Ok(Self {
            package,
            source,
            scope,
        })
    }

    /// Review one proposal internally, returning coordinates only. Even a positive
    /// result is not a host permission, file access, or author approval to execute.
    pub fn review(
        &self,
        current_package: &[u8],
        current_source: &str,
        proposal_json: &[u8],
    ) -> EditorialAudit {
        use EditorialDecision::*;
        if self.package != current_package || self.source != current_source {
            return EditorialAudit::denied(DeniedStaleSnapshot);
        }
        if proposal_json.is_empty() || proposal_json.len() > MAX_PROPOSAL {
            return EditorialAudit::denied(DeniedInvalidProposal);
        }
        let Ok(proposal) = serde_json::from_slice::<Proposal>(proposal_json) else {
            return EditorialAudit::denied(DeniedInvalidProposal);
        };
        if proposal.scope_id != self.scope.scope_id || proposal.plugin_id != self.scope.plugin_id {
            return EditorialAudit::denied(DeniedScope);
        }
        if proposal.operation != "inspect_source_range" {
            return EditorialAudit::denied(DeniedOperation);
        }
        let (Some(region_id), Some(byte_start), Some(byte_end)) =
            (proposal.region_id, proposal.byte_start, proposal.byte_end)
        else {
            return EditorialAudit::denied(DeniedInvalidProposal);
        };
        let Some(region) = self
            .scope
            .regions
            .iter()
            .find(|region| region.region_id == region_id)
        else {
            return EditorialAudit::denied(DeniedRange);
        };
        if byte_start < region.byte_start
            || byte_end > region.byte_end
            || byte_start >= byte_end
            || byte_end - byte_start > MAX_REVIEW_RANGE
            || !self.source.is_char_boundary(byte_start)
            || !self.source.is_char_boundary(byte_end)
        {
            return EditorialAudit::denied(DeniedRange);
        }
        EditorialAudit {
            decision: EligibleForReadOnlyReview,
            range: Some(ReviewedRange {
                region_id,
                byte_start,
                byte_end,
            }),
            executed: false,
            source_disclosed: false,
            files_read_or_written: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = "\u{feff}第一章\r\n甲乙正文。\r\n不授权区。\r\n丙丁正文。";
    const PACKAGE: &[u8] = b"opaque already-reviewed local plugin fixture";

    fn scope() -> serde_json::Value {
        let first = SOURCE.find("甲乙正文。").unwrap();
        let last = SOURCE.find("丙丁正文。").unwrap();
        json!({
            "schema": EDITORIAL_SCOPE_SCHEMA,
            "scope_id": "book-a-revision-3",
            "plugin_id": "local-review",
            "source_blake3": blake3::hash(SOURCE.as_bytes()).to_hex().as_str(),
            "package_blake3": blake3::hash(PACKAGE).to_hex().as_str(),
            "regions": [
                {"id":"opening","byte_start":first,"byte_end":first + "甲乙正文。".len()},
                {"id":"ending","byte_start":last,"byte_end":last + "丙丁正文。".len()}
            ]
        })
    }

    fn gate() -> EditorialGate<'static> {
        EditorialGate::from_author_scope(PACKAGE, SOURCE, &serde_json::to_vec(&scope()).unwrap())
            .unwrap()
    }

    fn first(start: usize, end: usize) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "operation": "inspect_source_range",
            "scope_id":"book-a-revision-3", "plugin_id":"local-review", "region_id":"opening",
            "byte_start": start, "byte_end": end,
        }))
        .unwrap()
    }

    #[test]
    fn author_scope_allows_a_precise_read_only_review_without_returning_source() {
        let gate = gate();
        let pos = SOURCE.find("乙").unwrap();
        let audit = gate.review(PACKAGE, SOURCE, &first(pos, pos + "乙".len()));
        assert_eq!(audit.decision, EditorialDecision::EligibleForReadOnlyReview);
        assert_eq!(
            audit.range,
            Some(ReviewedRange {
                region_id: "opening".into(),
                byte_start: pos,
                byte_end: pos + 3
            })
        );
        assert!(!audit.executed && !audit.source_disclosed && !audit.files_read_or_written);
        let serialized = serde_json::to_string(&audit).unwrap();
        assert!(
            !serialized.contains("乙")
                && !serialized.contains("不授权区")
                && !serialized.contains("opaque")
        );
    }

    #[test]
    fn prohibits_every_external_or_mutating_capability_and_no_unknown_fallback() {
        let gate = gate();
        for kind in [
            "filesystem_read",
            "filesystem_write",
            "network",
            "process",
            "environment",
            "execute_skill",
            "write_source",
        ] {
            let proposal = serde_json::to_vec(&json!({"operation":kind, "scope_id":"book-a-revision-3", "plugin_id":"local-review"})).unwrap();
            let audit = gate.review(PACKAGE, SOURCE, &proposal);
            assert_eq!(audit.decision, EditorialDecision::DeniedOperation, "{kind}");
            assert!(
                audit.range.is_none()
                    && !audit.executed
                    && !audit.source_disclosed
                    && !audit.files_read_or_written
            );
        }
        for proposal in [
            br#"{"operation":"inspect_source_range","scope_id":"book-a-revision-3","scope_id":"x","plugin_id":"local-review"}"#.as_slice(),
            br#"{"operation":"inspect_source_range","scope_id":"book-a-revision-3","plugin_id":"local-review","path":"unapproved-label"}"#.as_slice(),
        ] {
            assert_eq!(gate.review(PACKAGE,SOURCE,proposal).decision, EditorialDecision::DeniedInvalidProposal);
        }
    }

    #[test]
    fn denies_stale_package_revision_wrong_scope_and_cross_region_requests() {
        let gate = gate();
        let pos = SOURCE.find("甲").unwrap();
        let end = pos + "甲".len();
        let valid = first(pos, end);
        assert_eq!(
            gate.review(b"changed package", SOURCE, &valid).decision,
            EditorialDecision::DeniedStaleSnapshot
        );
        assert_eq!(
            gate.review(PACKAGE, "changed manuscript", &valid).decision,
            EditorialDecision::DeniedStaleSnapshot
        );
        let wrong = std::str::from_utf8(&valid)
            .unwrap()
            .replace("book-a-revision-3", "book-a-revision-4");
        assert_eq!(
            gate.review(PACKAGE, SOURCE, wrong.as_bytes()).decision,
            EditorialDecision::DeniedScope
        );
        let cross = SOURCE.find("丙").unwrap() + "丙".len();
        for (start, end) in [
            (pos + 1, end),
            (pos, cross),
            (pos, pos),
            (0, end),
            (pos, usize::MAX),
        ] {
            assert_eq!(
                gate.review(PACKAGE, SOURCE, &first(start, end)).decision,
                EditorialDecision::DeniedRange
            );
        }
    }

    #[test]
    fn existing_packaged_plugin_is_opaque_and_still_cannot_request_execution() {
        let (_, packages) = crate::seed_market();
        let package = packages[0].build().unwrap();
        let mut author = scope();
        author["package_blake3"] = json!(blake3::hash(&package).to_hex().as_str());
        let gate = EditorialGate::from_author_scope(
            &package,
            SOURCE,
            &serde_json::to_vec(&author).unwrap(),
        )
        .unwrap();
        let start = SOURCE.find("甲").unwrap();
        assert_eq!(
            gate.review(&package, SOURCE, &first(start, start + 3))
                .decision,
            EditorialDecision::EligibleForReadOnlyReview
        );
        let operation =
            br#"{"operation":"process","scope_id":"book-a-revision-3","plugin_id":"local-review"}"#;
        assert_eq!(
            gate.review(&package, SOURCE, operation).decision,
            EditorialDecision::DeniedOperation
        );
    }

    #[test]
    fn refuses_invalid_author_scopes_instead_of_issuing_a_gate() {
        for key in ["source_blake3", "package_blake3"] {
            let mut bad = scope();
            bad[key] = json!("0".repeat(64));
            assert!(EditorialGate::from_author_scope(
                PACKAGE,
                SOURCE,
                &serde_json::to_vec(&bad).unwrap()
            )
            .is_err());
        }
        let mut bad = scope();
        bad["regions"][1]["byte_start"] = bad["regions"][0]["byte_start"].clone();
        assert!(EditorialGate::from_author_scope(
            PACKAGE,
            SOURCE,
            &serde_json::to_vec(&bad).unwrap()
        )
        .is_err());
        let mut bad = scope();
        bad["regions"][1]["id"] = bad["regions"][0]["id"].clone();
        assert!(EditorialGate::from_author_scope(
            PACKAGE,
            SOURCE,
            &serde_json::to_vec(&bad).unwrap()
        )
        .is_err());
        let mut bad = scope();
        bad["filesystem_write"] = json!(true);
        assert!(EditorialGate::from_author_scope(
            PACKAGE,
            SOURCE,
            &serde_json::to_vec(&bad).unwrap()
        )
        .is_err());
    }
}
