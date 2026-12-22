//! Metadata-only native verse audit of one explicit, pinned author selection.
use std::path::Path;

use abf_skills::{AuthoredVersePlan, ChapterPlanPolicy, SkillEngine};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const TOOL: &str = "review_authored_verse_integrity";

pub(super) fn definition() -> Value {
    let mut schema = super::chapter_source_review::cleanup_definition()["inputSchema"].clone();
    schema["required"] = json!(["path", "source_blake3", "plan"]);
    schema["properties"]["plan"] = json!({
        "type":"object","additionalProperties":false,
        "properties":{
            "policy":{"type":"string","enum":["legacy_text","markdown_atx_hierarchy"]},
            "chapter_ordinal":{"type":"integer","minimum":1,"maximum":12000},
            "first_line":{"type":"integer","minimum":1,"maximum":12000},
            "stanzas":{"type":"array","minItems":1,"maxItems":8,
            "items":{"type":"array","minItems":1,"maxItems":8,
                "items":{"type":"string","minLength":1,"maxLength":1024}}}
        },
        "required":["policy","chapter_ordinal","first_line","stanzas"]
    });
    json!({
        "name":TOOL,
        "description":"只读核对作者明确选中的诗行与分节在原生导入中的保真；完整返回这段选区（2–64 行），不自动识别诗歌，不返回原文，不执行修复或模型。解码后的原稿限 128 KiB。",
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
    chapter_ordinal: usize,
    first_line: usize,
    #[serde(borrow)]
    stanzas: Vec<Vec<&'a str>>,
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    const INVALID: &str =
        "需要明确的本地原稿和原始 BLAKE3，以及作者指定的章节、起始行及 2–64 条诗行。";
    let shape = args
        .pointer("/plan/stanzas")
        .and_then(Value::as_array)
        .filter(|stanzas| (1..=8).contains(&stanzas.len()))
        .ok_or(INVALID)?;
    let mut lines = 0;
    for stanza in shape {
        let stanza = stanza
            .as_array()
            .filter(|lines| (1..=8).contains(&lines.len()))
            .ok_or(INVALID)?;
        lines += stanza.len();
        if stanza.iter().any(|line| {
            line.as_str()
                .is_none_or(|text| text.is_empty() || text.len() > 4096)
        }) {
            return Err(INVALID.into());
        }
    }
    if lines < 2 || args.get("encoding").is_some_and(Value::is_null) {
        return Err(INVALID.into());
    }
    let request = Request::deserialize(args).map_err(|_| INVALID)?;
    if !(1..=12000).contains(&request.plan.chapter_ordinal)
        || !(1..=12000).contains(&request.plan.first_line)
    {
        return Err(INVALID.into());
    }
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
    let (source, guess, fingerprint) = super::chapter_source_review::decode_snapshot(
        request.path,
        request.source_blake3,
        request.encoding,
    )?;
    // Strict decode just removed the transport signature. The native skill
    // would strip any leading FEFF again, so this authored character must hold.
    if source.starts_with('\u{feff}') {
        return Err("解码后的首字符为 U+FEFF，不能安全定位作者选区。".into());
    }
    let stanzas: Vec<_> = request.plan.stanzas.iter().map(Vec::as_slice).collect();
    let plan = AuthoredVersePlan {
        candidate_id: "local-author-verse",
        policy,
        chapter_ordinal: request.plan.chapter_ordinal,
        first_line: request.plan.first_line,
        stanzas: &stanzas,
    };
    let engine = SkillEngine::with_builtins();
    let review = engine
        .inspect_verse(&source, &plan)
        .map_err(|_| "原稿锚点、分节或原生范围未通过核对；未编辑原稿。")?;
    Ok(json!({
        "state":"review_only","review_scope":"declared_verse_selection",
        "source_blake3":fingerprint,"source_encoding":guess.label,"had_bom":guess.had_bom,
        "offset_unit":"decoded_utf8_bytes",
        "selected_line_count":lines,"truncated":false,
        "rendering_verified":false,"repair_applied":false,
        "publication_approved":false,"audit":review.audit(),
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
            "abf_mcp_private_verse_{}_{tag}.txt",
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
    fn actual_verse_rpc_reports_exact_signed_crlf_native_folding_without_text_or_repair() {
        let listed = rpc("tools/list", json!({}));
        assert!(listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == TOOL));
        let text = concat!(
            "第一章 PRIVATE\r\n这是前记。\r\n\r\n江天一色秋\r\n残月映远舟\r\n\r\n",
            "归舟贴岸。\r\n　白鸟照波。\r\n\r\n第二章 水门\r\n作者的原文。"
        );
        let signed = format!("\u{feff}{text}");
        let file = scratch("signed", signed.as_bytes());
        let args = json!({"path":file.0,"source_blake3":content_fingerprint(signed.as_bytes()),"plan":{
            "policy":"legacy_text","chapter_ordinal":1,"first_line":4,
            "stanzas":[["江天一色秋","残月映远舟"],["归舟贴岸。","　白鸟照波。"]]
        }});
        let invoke = |arguments| rpc("tools/call", json!({"name":TOOL,"arguments":arguments}));
        let result = invoke(args.clone());
        assert_eq!(result["isError"], false, "{result}");
        let payload = result["content"][0]["text"].as_str().unwrap();
        assert!(
            !payload.contains("PRIVATE")
                && !payload.contains("江天一色秋")
                && !payload.contains(".txt")
        );
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["selected_line_count"], 4);
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["truncated"], false);
        assert_eq!(data["repair_applied"], false);
        assert_eq!(data["audit"]["merged_native_lines"], 2);
        assert_eq!(data["audit"]["normalized_native_lines"], 1);
        assert_eq!(data["audit"]["exact_native_lines"], 1);
        let rows = data["audit"]["stanzas"][0]["lines"].as_array().unwrap();
        assert_eq!(rows[0]["state"], "merged_across_source_lines");
        assert_eq!(rows[1]["state"], "merged_across_source_lines");
        assert_eq!(rows[0]["byte_start"], text.find("江天").unwrap());
        assert_eq!(rows[1]["byte_start"], text.find("残月").unwrap());
        assert_eq!(
            rows[0]["native_block_byte_start"],
            rows[1]["native_block_byte_start"]
        );
        assert_eq!(
            rows[0]["native_block_byte_end"],
            rows[1]["native_block_byte_end"]
        );

        let mut changed = args.clone();
        changed["plan"]["stanzas"][0][0] = json!("FORGED_VERSE");
        let mut omitted = args.clone();
        omitted["plan"]["stanzas"][0] = json!(["江天一色秋"]);
        let mut over = args.clone();
        over["plan"]["stanzas"] = json!(vec![vec!["FORGED_VERSE"; 8]; 9]);
        let mut stale = args.clone();
        stale["source_blake3"] = json!("0".repeat(64));
        for invalid in [changed, omitted, over, stale] {
            let error = invoke(invalid);
            assert_eq!(error["isError"], true);
            assert!(!error.to_string().contains("FORGED_VERSE"));
        }

        let signed_with_authored_feff = format!("\u{feff}\u{feff}{text}");
        let second = scratch("second_feff", signed_with_authored_feff.as_bytes());
        let mut hold = args;
        hold["path"] = json!(second.0);
        hold["source_blake3"] = json!(content_fingerprint(signed_with_authored_feff.as_bytes()));
        let refusal = invoke(hold);
        assert_eq!(refusal["isError"], true);
        assert!(refusal.to_string().contains("U+FEFF"));
        assert_eq!(fs::read(&file.0).unwrap(), signed.as_bytes());
        assert_eq!(
            fs::read(&second.0).unwrap(),
            signed_with_authored_feff.as_bytes()
        );
    }
}
