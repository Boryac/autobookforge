//! Exact, bounded projection of prior batch controls. Non-control metadata is ignored.
use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub const MAX_RETRY_REPORT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct RetryReportControls {
    pub schema_version: u64,
    pub dry_run: bool,
    pub content_gate: bool,
    pub publication_approved: bool,
    pub retry_root_blake3: String,
    pub retry_projects: Vec<String>,
    pub jobs: Vec<RetryJobControls>,
    #[serde(default, deserialize_with = "present_operation")]
    pub operation: Option<String>,
    pub prior_report_blake3: Option<Value>,
    pub build_review_required: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct RetryJobControls {
    // Explicit null is valid in initial discovery; an omitted key is not.
    pub project_id: Value,
    pub outcome: String,
}

fn present_operation<'de, D: Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    String::deserialize(input).map(Some)
}

/// Reject any duplicate declared control, including duplicated row fields.
/// Unknown metadata, like input/output paths, is never interpreted or opened.
pub fn parse_retry_controls(bytes: &[u8]) -> Result<RetryReportControls, serde_json::Error> {
    if bytes.is_empty() || bytes.len() > MAX_RETRY_REPORT_BYTES as usize {
        return Err(serde::de::Error::custom(
            "retry report is outside its byte limit",
        ));
    }
    serde_json::from_slice(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &[u8] = br#"{
      "schema_version":1,"content_gate":true,"publication_approved":false,"dry_run":true,
      "retry_root_blake3":"root","retry_projects":["B"],
      "jobs":[{"project_id":"B","outcome":"failed","input":"synthetic-unread.txt"},
              {"project_id":null,"outcome":"failed"}],
      "unknown_metadata":{"label":"ignored","label":"also ignored"}
    }"#;

    #[test]
    fn strict_controls_keep_initial_nullable_ids_and_ignore_unconsumed_metadata() {
        let report = parse_retry_controls(VALID).unwrap();
        assert_eq!(report.retry_projects, ["B"]);
        assert_eq!(report.jobs[0].project_id.as_str(), Some("B"));
        assert!(report.jobs[1].project_id.is_null());
        assert!(report.operation.is_none());
    }

    #[test]
    fn contradictory_control_fields_cannot_collapse_to_a_valid_prior_report() {
        let valid = std::str::from_utf8(VALID).unwrap();
        for (field, ambiguous) in [
            (
                r#""publication_approved":false"#,
                r#""publication_approved":true,"publication_approved":false"#,
            ),
            (
                r#""retry_projects":["B"]"#,
                r#""retry_projects":["A"],"retry_projects":["B"]"#,
            ),
            (r#""jobs":["#, r#""jobs":[],"jobs":["#),
            (
                r#""project_id":"B""#,
                r#""project_id":"A","project_id":"B""#,
            ),
            (
                r#""outcome":"failed""#,
                r#""outcome":"built","outcome":"failed""#,
            ),
            (r#""dry_run":true"#, r#""dry_run":false,"dry_run":true"#),
            (
                r#""content_gate":true"#,
                r#""build_review_required":false,"build_review_required":true,"content_gate":true"#,
            ),
            (
                r#""content_gate":true"#,
                r#""prior_report_blake3":"other","prior_report_blake3":"digest","content_gate":true"#,
            ),
            (
                r#""content_gate":true"#,
                r#""operation":null,"content_gate":true"#,
            ),
            (
                r#""content_gate":true"#,
                r#""operation":"anything","operation":"failed_batch_replay","content_gate":true"#,
            ),
        ] {
            let report = valid.replacen(field, ambiguous, 1);
            assert!(
                parse_retry_controls(report.as_bytes()).is_err(),
                "{ambiguous}"
            );
        }
        let missing = valid.replace(r#""project_id":"B","#, "");
        assert!(parse_retry_controls(missing.as_bytes()).is_err());
        let oversized = vec![b' '; (MAX_RETRY_REPORT_BYTES + 1) as usize];
        assert!(parse_retry_controls(&oversized).is_err());
    }
}
