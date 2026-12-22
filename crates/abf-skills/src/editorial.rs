//! Deterministic, source-grounded publishing suggestions. No side effects.

use crate::skill::SkillError;
use serde_json::{json, Value};

macro_rules! skill {
    ($name:literal, $domain:literal, $rules:literal, $example:literal, $schema:literal) => {
        concat!(
            "---\nname: ",
            $name,
            "\ndomain: ",
            $domain,
            "\nrequires: []\noutput_schema: ",
            $name,
            "\n---\n# Rules\n",
            $rules,
            "\n# Few-shot\n",
            $example,
            "\n# Output Schema\n",
            $schema,
            "\n"
        )
    };
}

pub const EDITORIAL_SKILLS: &[&str] = &[
    skill!("dialogue-classifier", "structure", "Classify quoted speech and explicitly script-formatted lines. Preserve exact excerpts and zero-based line numbers. Do not infer a speaker without an explicit label.",
        r#"Input {"text":"ALICE: Hello"} => {"dialogues":[{"line":0,"excerpt":"ALICE: Hello","kind":"script"}]}"#,
        "dialogues: [{line: number, excerpt: string, kind: string}]"),
    skill!("system-panel", "structure", "Detect explicitly fenced system panels. Report the opening and closing line indices, without rewriting the panel.",
        "{\"text\":\":::system\\nHP: 10\\n:::\"} => {\"panels\":[{\"start_line\":0,\"end_line\":2,\"kind\":\"system\"}]}",
        "panels: [{start_line: number, end_line: number, kind: string}]"),
    skill!("poetry-detector", "structure", "Detect explicitly labeled poem or verse fences. Report source spans, not generated verses.",
        "{\"text\":\":::poem\\nwind\\n:::\"} => {\"poems\":[{\"start_line\":0,\"end_line\":2,\"kind\":\"poem\"}]}",
        "poems: [{start_line: number, end_line: number, kind: string}]"),
    skill!("historical-annotator", "editing", "Find explicit year references as research leads. Quote the year token and do not invent annotations or sources.",
        r#"{"text":"始于 1911 年"} => {"references":[{"line":0,"token":"1911","status":"needs-source"}]}"#,
        "references: [{line: number, token: string, status: string}]"),
    skill!("glossary-extractor", "editing", "Extract explicit glossary definitions in Term / Definition format using Markdown definition lists or term::definition. Preserve source wording.",
        "{\"text\":\"Proof\\n: A test impression.\"} => {\"terms\":[{\"line\":0,\"term\":\"Proof\",\"definition\":\"A test impression.\"}]}",
        "terms: [{line: number, term: string, definition: string}]"),
    skill!("anti-piracy-cleaner", "editing", "Flag candidate download-ad lines for manual review. Do not alter a manuscript or remove rights statements, watermarks, or attribution.",
        r#"{"text":"加入QQ群 123 下载"} => {"candidates":[{"line":0,"excerpt":"加入QQ群 123 下载","reason":"download-promotion"}]}"#,
        "candidates: [{line: number, excerpt: string, reason: string}]"),
    skill!("alt-text-writer", "accessibility", "Use only explicitly supplied image descriptions. Flag blank descriptions for human review and never infer image contents from paths.",
        r#"{"images":[{"id":"cover","description":"A blue circle"}]} => {"images":[{"id":"cover","alt":"A blue circle","status":"provided"}]}"#,
        "images: [{id: string, alt: string, status: string}]"),
    skill!("de-censorship", "editing", "Flag explicit redaction placeholders for review; do not reconstruct removed text or change the manuscript.",
        r#"{"text":"这里有[删节]"} => {"redactions":[{"line":0,"marker":"[删节]","status":"needs-review"}]}"#,
        "redactions: [{line: number, marker: string, status: string}]"),
];

pub fn run(name: &str, input: &Value) -> Result<Value, SkillError> {
    if name == "alt-text-writer" {
        let images = input
            .get("images")
            .and_then(Value::as_array)
            .ok_or_else(|| SkillError::Schema("$.images must be an array".into()))?;
        let rows = images.iter().enumerate().map(|(i, image)| {
            let id = image.get("id").and_then(Value::as_str).filter(|x| !x.trim().is_empty())
                .ok_or_else(|| SkillError::Schema(format!("$.images[{i}].id must be a non-empty string")))?;
            let desc = match image.get("description") {
                Some(value) => value.as_str().ok_or_else(|| SkillError::Schema(
                    format!("$.images[{i}].description must be a string")
                ))?.trim(),
                None => "",
            };
            Ok(json!({"id":id,"alt":desc,"status":if desc.is_empty() {"needs-review"} else {"provided"}}))
        }).collect::<Result<Vec<_>,SkillError>>()?;
        return Ok(json!({"images":rows}));
    }

    let text = input
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| SkillError::Schema("$.text must be a string".into()))?;
    let lines: Vec<_> = text.lines().collect();
    match name {
        "dialogue-classifier" => Ok(
            json!({"dialogues":lines.iter().enumerate().filter_map(|(line,s)| {
            let t = s.trim();
            let is_quoted = [("“","”"), ("「","」"), ("『","』"), ("\"","\"")].into_iter()
                .any(|(l,r)| t.strip_prefix(l).and_then(|v| v.strip_suffix(r)).is_some_and(|v| !v.trim().is_empty()));
            let script = t.split_once(':').or_else(|| t.split_once('：')).is_some_and(|(label, body)| {
                let label = label.trim();
                !body.trim().is_empty() && !label.is_empty() &&
                    (label.chars().all(|c| c.is_ascii_uppercase() || c == ' ') ||
                        (label.starts_with('【') && label.ends_with('】')))
            });
            (is_quoted || script).then(|| json!({"line":line,"excerpt":t,"kind":if is_quoted {"quoted"} else {"script"}}))
        }).collect::<Vec<_>>()}),
        ),
        "system-panel" => Ok(json!({"panels":fences(&lines,&["system","panel"])})),
        "poetry-detector" => Ok(json!({"poems":fences(&lines,&["poem","verse"])})),
        "historical-annotator" => Ok(
            json!({"references":lines.iter().enumerate().flat_map(|(line,s)| {
            s.split(|c:char| !c.is_ascii_digit()).filter_map(move |token| {
                (token.len() == 4 && token.parse::<u16>().is_ok_and(|year| (1000..=2099).contains(&year)))
                    .then(|| json!({"line":line,"token":token,"status":"needs-source"}))
            })
        }).collect::<Vec<_>>()}),
        ),
        "glossary-extractor" => Ok(
            json!({"terms":lines.iter().enumerate().filter_map(|(line,s)| {
            let (term, definition) = if let Some(pair) = s.split_once("::") { pair } else {
                (*s, lines.get(line+1)?.trim().strip_prefix(": ")?)
            };
            let (term,definition) = (term.trim(),definition.trim());
            (!term.is_empty() && !definition.is_empty() && !term.starts_with(':'))
                .then(|| json!({"line":line,"term":term,"definition":definition}))
        }).collect::<Vec<_>>()}),
        ),
        "anti-piracy-cleaner" => Ok(
            json!({"candidates":lines.iter().enumerate().filter_map(|(line,s)| {
            let t = s.trim();
            let is_rights = ["©","版权","授权","署名","copyright","license"].iter()
                .any(|marker| t.to_ascii_lowercase().contains(*marker));
            let promo = ["加入QQ群","加QQ群","关注公众号","扫描二维码"].iter().any(|marker| t.contains(*marker))
                && ["下载","领资源","提取码"].iter().any(|marker| t.contains(*marker));
            (promo && !is_rights).then(|| json!({"line":line,"excerpt":t,"reason":"download-promotion"}))
        }).collect::<Vec<_>>()}),
        ),
        "de-censorship" => Ok(
            json!({"redactions":lines.iter().enumerate().flat_map(|(line,s)| {
            ["[删节]","[已删节]","【删节】","[REDACTED]"].into_iter().filter_map(move |marker| {
                s.contains(marker).then(|| json!({"line":line,"marker":marker,"status":"needs-review"}))
            })
        }).collect::<Vec<_>>()}),
        ),
        _ => Err(SkillError::UnknownSkill(name.into())),
    }
}

fn fences(lines: &[&str], kinds: &[&str]) -> Vec<Value> {
    let mut active: Option<(usize, &str)> = None;
    let mut found = Vec::new();
    for (line, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed == ":::" {
            if let Some((start, kind)) = active.take() {
                if line > start + 1 {
                    found.push(json!({"start_line":start,"end_line":line,"kind":kind}));
                }
            }
        } else if active.is_none() {
            if let Some(kind) = trimmed.strip_prefix(":::").map(str::trim) {
                active = Some((line, kind));
            }
        }
    }
    found
        .into_iter()
        .filter(|panel| {
            panel["kind"]
                .as_str()
                .is_some_and(|kind| kinds.contains(&kind))
        })
        .collect()
}
