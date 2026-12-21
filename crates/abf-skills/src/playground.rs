//! Side-effect-free single-step inspection for Studio or headless callers.

use crate::{SkillEngine, SkillError, SkillOutput};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const MAX_CONTEXT_CHARS: usize = 50_000;
const MAX_DIFFERENCES: usize = 500;
const MAX_RESPONSE_BYTES: usize = 1_000_000;

/// Indices are zero-based Unicode scalar offsets (not bytes or UTF-16).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaygroundRequest {
    pub skill: String,
    pub manuscript: String,
    #[serde(default)]
    pub context_start: usize,
    pub context_length: usize,
    pub structured_input: Option<serde_json::Map<String, Value>>,
    pub response_a: Option<String>,
    pub response_b: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaygroundStage {
    Json,
    Firewall,
    Schema,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaygroundDiagnostic {
    pub stage: PlaygroundStage,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaygroundTrial {
    pub output: Option<SkillOutput>,
    pub diagnostic: Option<PlaygroundDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaygroundReport {
    pub context_start: usize,
    pub context_end: usize,
    pub context: String,
    pub prompt: String,
    pub response_a: Option<PlaygroundTrial>,
    pub response_b: Option<PlaygroundTrial>,
    /// JSON Pointers into the validated output ("" denotes the root).
    pub changed_paths: Option<Vec<String>>,
    pub differences_truncated: bool,
}

impl SkillEngine {
    /// Show a bounded manuscript slice, the composed prompt and validation of
    /// optional, caller-supplied A/B responses. No model is called.
    pub fn playground(&self, request: &PlaygroundRequest) -> Result<PlaygroundReport, SkillError> {
        let skill = self
            .find(&request.skill)
            .ok_or_else(|| SkillError::UnknownSkill(request.skill.clone()))?;
        if request.context_length > MAX_CONTEXT_CHARS {
            return Err(SkillError::Schema(format!(
                "Context length exceeds {MAX_CONTEXT_CHARS} characters"
            )));
        }
        let mut input = request.manuscript.chars();
        if request.context_start > 0 && input.nth(request.context_start - 1).is_none() {
            return Err(SkillError::Schema(
                "Context start is past the manuscript end".into(),
            ));
        }
        let context: String = input.take(request.context_length).collect();
        let context_end = request
            .context_start
            .saturating_add(context.chars().count());
        let a = request
            .response_a
            .as_deref()
            .map(|json| run_trial(self, &request.skill, json));
        let b = request
            .response_b
            .as_deref()
            .map(|json| run_trial(self, &request.skill, json));
        let mut truncated = false;
        let changed_paths = a
            .as_ref()
            .and_then(|trial| trial.output.as_ref())
            .zip(b.as_ref().and_then(|trial| trial.output.as_ref()))
            .map(|(left, right)| {
                let mut differences = Vec::new();
                find_differences(
                    Some(&left.output),
                    Some(&right.output),
                    "",
                    &mut differences,
                );
                truncated = differences.len() > MAX_DIFFERENCES;
                differences.truncate(MAX_DIFFERENCES);
                differences
            });
        let mut prompt_input = request.structured_input.clone().unwrap_or_default();
        prompt_input.insert("text".into(), json!(&context));
        Ok(PlaygroundReport {
            context_start: request.context_start,
            context_end,
            prompt: skill.prompt_for(&Value::Object(prompt_input)),
            context,
            response_a: a,
            response_b: b,
            changed_paths,
            differences_truncated: truncated,
        })
    }
}

fn run_trial(engine: &SkillEngine, skill: &str, json: &str) -> PlaygroundTrial {
    if json.len() > MAX_RESPONSE_BYTES {
        return PlaygroundTrial {
            output: None,
            diagnostic: Some(PlaygroundDiagnostic {
                stage: PlaygroundStage::Json,
                message: format!("Response exceeds {MAX_RESPONSE_BYTES} bytes"),
            }),
        };
    }
    match engine.apply(skill, json) {
        Ok(output) => PlaygroundTrial {
            output: Some(output),
            diagnostic: None,
        },
        Err(e) => {
            let stage = match e {
                SkillError::Json(_) => PlaygroundStage::Json,
                SkillError::Firewall(_) => PlaygroundStage::Firewall,
                _ => PlaygroundStage::Schema,
            };
            PlaygroundTrial {
                output: None,
                diagnostic: Some(PlaygroundDiagnostic {
                    stage,
                    message: e.to_string(),
                }),
            }
        }
    }
}

fn find_differences(a: Option<&Value>, b: Option<&Value>, path: &str, out: &mut Vec<String>) {
    if a == b || out.len() > MAX_DIFFERENCES {
        return;
    }
    match (a, b) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let keys: BTreeSet<_> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let segment = key.replace('~', "~0").replace('/', "~1");
                find_differences(a.get(key), b.get(key), &format!("{path}/{segment}"), out);
                if out.len() > MAX_DIFFERENCES {
                    break;
                }
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for i in 0..a.len().max(b.len()) {
                find_differences(a.get(i), b.get(i), &format!("{path}/{i}"), out);
                if out.len() > MAX_DIFFERENCES {
                    break;
                }
            }
        }
        _ => out.push(path.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> PlaygroundRequest {
        PlaygroundRequest {
            skill: "dialogue-classifier".into(),
            manuscript: "甲🙂乙丙".into(),
            context_start: 1,
            context_length: 2,
            structured_input: None,
            response_a: Some(r#"{"dialogues":[{"line":1,"excerpt":"A","kind":"script"}]}"#.into()),
            response_b: Some(r#"{"dialogues":[{"line":1,"excerpt":"B","kind":"script"}]}"#.into()),
        }
    }

    #[test]
    fn slice_matches_unicode_context_and_validated_outputs_diff() {
        let engine = SkillEngine::with_builtins();
        let result = engine.playground(&request()).unwrap();
        assert_eq!(result.context, "🙂乙");
        assert_eq!(result.context_end, 3);
        assert!(result.prompt.contains("🙂乙"));
        assert!(!result.prompt.contains("甲🙂乙丙"));
        assert_eq!(result.changed_paths.unwrap(), vec!["/dialogues/0/excerpt"]);
    }

    #[test]
    fn separate_diagnostics_keep_rejected_output_out_of_ab_comparison() {
        let engine = SkillEngine::with_builtins();
        let mut request = request();
        request.response_a = Some("not JSON".into());
        request.response_b = Some(r#"{"dialogues":[],"final_html":"no"}"#.into());
        let report = engine.playground(&request).unwrap();
        assert_eq!(
            report.response_a.unwrap().diagnostic.unwrap().stage,
            PlaygroundStage::Json
        );
        assert_eq!(
            report.response_b.unwrap().diagnostic.unwrap().stage,
            PlaygroundStage::Firewall
        );
        assert_eq!(report.changed_paths, None);
        request.response_a = Some("{}".into());
        assert_eq!(
            engine
                .playground(&request)
                .unwrap()
                .response_a
                .unwrap()
                .diagnostic
                .unwrap()
                .stage,
            PlaygroundStage::Schema
        );
        request.context_start = 5;
        assert!(engine.playground(&request).is_err());
        request.context_start = 4;
        assert_eq!(engine.playground(&request).unwrap().context, "");
    }
}
