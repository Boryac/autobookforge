//! Offline source-pinned native glossary review, with metadata-only results.
use std::path::Path;

use abf_proofread::ProofreadConfig;
use abf_skills::{
    AuthoredGlossaryPlan, ChapterPlanPolicy, GlossaryAnchor, GlossaryEntryPlan, SkillEngine,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const TOOL: &str = "review_authored_glossary";

pub(super) fn definition() -> Value {
    let mut schema = super::chapter_source_review::cleanup_definition()["inputSchema"].clone();
    schema["required"] = json!(["path", "source_blake3", "plan"]);
    schema["properties"]["plan"] = json!({
        "type":"object","additionalProperties":false,
        "properties":{
            "policy":{"type":"string","enum":["legacy_text","markdown_atx_hierarchy"]},
            "entries":{"type":"array","minItems":1,"maxItems":6,"items":{
                "type":"object","additionalProperties":false,
                "properties":{
                    "term":{"type":"string","minLength":2,"maxLength":16},
                    "definition":{"type":"string","minLength":1,"maxLength":800},
                    "references":{"type":"array","minItems":1,"maxItems":3,"items":{
                        "type":"object","additionalProperties":false,
                        "properties":{
                            "chapter_ordinal":{"type":"integer","minimum":1,"maximum":12000},
                            "line":{"type":"integer","minimum":1,"maximum":12000},
                            "exact_paragraph":{"type":"string","minLength":1,"maxLength":1800}
                        },
                        "required":["chapter_ordinal","line","exact_paragraph"]
                    }}
                },
                "required":["term","definition","references"]
            }}
        },
        "required":["policy","entries"]
    });
    json!({
        "name":TOOL,
        "description":"只读核对作者提供的术语及原稿引用，另列唯一匹配的近形拼写建议。只返回定位元数据，不回显术语或原文，不替换、不调用模型。解码后的原稿限 128 KiB。",
        "inputSchema":schema,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    path: &'a str,
    source_blake3: &'a str,
    encoding: Option<&'a str>,
    #[serde(borrow)]
    plan: Plan<'a>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan<'a> {
    policy: &'a str,
    #[serde(borrow)]
    entries: Vec<Entry<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry<'a> {
    term: &'a str,
    definition: &'a str,
    #[serde(borrow)]
    references: Vec<Reference<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference<'a> {
    chapter_ordinal: usize,
    line: usize,
    exact_paragraph: &'a str,
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    const INVALID: &str = "需要明确的本地原稿、原始 BLAKE3 及有界的作者术语和准确引用。";
    let shape = args
        .pointer("/plan/entries")
        .and_then(Value::as_array)
        .filter(|entries| (1..=6).contains(&entries.len()))
        .ok_or(INVALID)?;
    if args.get("encoding").is_some_and(Value::is_null)
        || shape.iter().any(|entry|!matches!(entry.get("references").and_then(Value::as_array), Some(rows) if (1..=3).contains(&rows.len()))) {
        return Err(INVALID.into());
    }
    let request = Request::deserialize(args).map_err(|_| INVALID)?;
    let policy = match request.plan.policy {
        "legacy_text" => ChapterPlanPolicy::LegacyText,
        "markdown_atx_hierarchy"
            if Path::new(request.path)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
                }) =>
        {
            ChapterPlanPolicy::MarkdownAtxHierarchy
        }
        _ => return Err("无效的章节策略；ATX 仅用于 Markdown。".into()),
    };
    let mut anchors = Vec::with_capacity(request.plan.entries.len());
    for entry in &request.plan.entries {
        if !(1..=80).contains(&entry.term.len()) || !(1..=800).contains(&entry.definition.len()) {
            return Err(INVALID.into());
        }
        let mut group = Vec::with_capacity(entry.references.len());
        for reference in &entry.references {
            if !(1..=12000).contains(&reference.chapter_ordinal)
                || !(1..=12000).contains(&reference.line)
                || !(1..=1800).contains(&reference.exact_paragraph.len())
            {
                return Err(INVALID.into());
            }
            group.push(GlossaryAnchor {
                chapter_ordinal: reference.chapter_ordinal,
                line: reference.line,
                exact_paragraph: reference.exact_paragraph,
            });
        }
        anchors.push(group);
    }
    let (source, guess, digest) = super::chapter_source_review::decode_snapshot(
        request.path,
        request.source_blake3,
        request.encoding,
    )?;
    if source.starts_with('\u{feff}') {
        // The skill's transport BOM handling must not remove an authored FEFF.
        return Err("解码后的首字符为 U+FEFF，不能安全定位术语引用。".into());
    }
    let entries: Vec<_> = request
        .plan
        .entries
        .iter()
        .zip(&anchors)
        .map(|(entry, references)| GlossaryEntryPlan {
            term: entry.term,
            definition: entry.definition,
            references,
        })
        .collect();
    let plan = AuthoredGlossaryPlan {
        candidate_id: "local-author-glossary",
        policy,
        entries: &entries,
    };
    let engine = SkillEngine::with_builtins();
    let review = engine
        .inspect_glossary(&source, &plan, &ProofreadConfig::default())
        .map_err(|_| "术语引用未通过原稿锚点、保护范围或原生段落核对；未编辑原稿。")?;
    Ok(json!({
        "state":"review_only","source_blake3":digest,"source_encoding":guess.label,
        "had_bom":guess.had_bom,"offset_unit":"decoded_utf8_bytes",
        "declared_entry_count":entries.len(),
        "verified_reference_count":review.references().len(),
        "verified_references":review.references(),
        "displayed_advice_count":review.terminology_advice().len(),
        "terminology_advice":review.terminology_advice(),
        "advice_truncated":review.advice_truncated(),
        "advice_scope":"unique_near_spelling_matches_only",
        "source_edited":false,"glossary_published":false,"publication_approved":false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::content_fingerprint;
    use std::{fs, io::Write, path::PathBuf};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn scratch(tag: &str, raw: &[u8]) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "abf_mcp_private_glossary_{}_{tag}.txt",
            std::process::id()
        ));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap()
            .write_all(raw)
            .unwrap();
        Scratch(path)
    }

    fn rpc(method: &str, params: Value) -> Value {
        let line = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
        serde_json::from_str::<Value>(&crate::handle_line(&line).unwrap()).unwrap()["result"]
            .clone()
    }

    #[test]
    fn actual_rpc_returns_exact_canonical_anchors_and_only_unique_proofread_advice() {
        let tools = rpc("tools/list", json!({}));
        assert!(tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == TOOL));
        let decoded=concat!(
            "第一章 PRIVATE\r\n出来便到了河西塔。\r\n\r\n稿中另作河西台。\r\n\r\n",
            "到了白石巷。\r\n\r\n又到了白石港。\r\n\r\n青石桥上看水。\r\n\r\n青石庙外看水。\r\n\r\n",
            "青石亭有长椅。\r\n\r\n~~~text\r\n河西台不是正文。\r\n~~~\r\n第二章 水门\r\n原文保留。"
        );
        let source = format!("\u{feff}{decoded}");
        let file = scratch("source", source.as_bytes());
        let entries=[
            ("河西塔",2,"出来便到了河西塔。"),("白石巷",6,"到了白石巷。"),
            ("白石港",8,"又到了白石港。"),("青石桥",10,"青石桥上看水。"),("青石庙",12,"青石庙外看水。"),
        ].map(|(term,line,exact_paragraph)|json!({"term":term,"definition":"作者定义 SECRET","references":[{"chapter_ordinal":1,"line":line,"exact_paragraph":exact_paragraph}]}));
        let args = json!({"path":file.0,"source_blake3":content_fingerprint(source.as_bytes()),
            "plan":{"policy":"legacy_text","entries":entries}});
        let invoke = |arguments| rpc("tools/call", json!({"name":TOOL,"arguments":arguments}));
        let result = invoke(args.clone());
        assert_eq!(result["isError"], false, "{result}");
        let payload = result["content"][0]["text"].as_str().unwrap();
        for hidden in ["PRIVATE", "SECRET", "河西塔", "河西台", "青石亭", ".txt"] {
            assert!(!payload.contains(hidden));
        }
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["verified_reference_count"], 5);
        assert_eq!(data["displayed_advice_count"], 1);
        assert_eq!(
            data["verified_references"][0]["byte_start"],
            decoded.find("河西塔").unwrap()
        );
        assert_eq!(
            data["terminology_advice"][0]["byte_start"],
            decoded.find("河西台").unwrap()
        );
        assert_eq!(data["terminology_advice"][0]["line"], 4);
        assert_eq!(data["advice_truncated"], false);
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["source_edited"], false);
        let mut changed = args.clone();
        changed["plan"]["entries"][0]["references"][0]["exact_paragraph"] = json!("FORGED");
        let mut stale = args.clone();
        stale["source_blake3"] = json!("1".repeat(64));
        for invalid in [changed, stale] {
            let denied = invoke(invalid);
            assert_eq!(denied["isError"], true);
            assert!(!denied.to_string().contains("FORGED"));
        }
        let double = format!("\u{feff}\u{feff}{decoded}");
        let second = scratch("second_feff", double.as_bytes());
        let mut hold = args;
        hold["path"] = json!(second.0);
        hold["source_blake3"] = json!(content_fingerprint(double.as_bytes()));
        assert!(invoke(hold).to_string().contains("U+FEFF"));
        assert_eq!(fs::read(&file.0).unwrap(), source.as_bytes());
        assert_eq!(fs::read(&second.0).unwrap(), double.as_bytes());
    }
}
