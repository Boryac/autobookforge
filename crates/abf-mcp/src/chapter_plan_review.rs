//! Source-bound, read-only access to the native authored chapter plan skill.
use std::path::Path;

use abf_skills::{AuthoredChapterPlan, ChapterHeadingAnchor, ChapterPlanPolicy, SkillEngine};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const TOOL: &str = "review_authored_chapter_plan";

pub(super) fn definition() -> Value {
    let mut schema = super::chapter_source_review::cleanup_definition()["inputSchema"].clone();
    schema["required"] = json!(["path", "source_blake3", "plan"]);
    schema["properties"]["plan"] = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "policy": {"type":"string","enum":["legacy_text","markdown_atx_hierarchy"]},
            "headings": {
                "type":"array","minItems":2,"maxItems":128,
                "items":{
                    "type":"object","additionalProperties":false,
                    "properties":{
                        "line":{"type":"integer","minimum":1,"maximum":12000},
                        "original":{"type":"string","minLength":1,"maxLength":320},
                        "expected_title":{"type":"string","minLength":1,"maxLength":320}
                    },
                    "required":["line","original","expected_title"]
                }
            }
        },
        "required":["policy","headings"]
    });
    json!({
        "name": TOOL,
        "description": "只读比对作者明确提供的完整章节计划和原稿；返回位置，不回显标题、不应用计划、不调用模型。解码后的 UTF-8 原稿限 512 KiB。",
        "inputSchema": schema,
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
    headings: Vec<Heading<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Heading<'a> {
    line: usize,
    original: &'a str,
    expected_title: &'a str,
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    const INVALID: &str =
        "需要明确的本地原稿、原始 BLAKE3 和 2–128 条完整章节计划；不接受未知字段。";
    if args.get("encoding").is_some_and(Value::is_null)
        || !matches!(args.pointer("/plan/headings").and_then(Value::as_array),Some(rows) if (2..=128).contains(&rows.len()))
    {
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
    let mut headings = Vec::with_capacity(request.plan.headings.len());
    for row in request.plan.headings {
        if !(1..=12000).contains(&row.line)
            || !(1..=320).contains(&row.original.len())
            || !(1..=320).contains(&row.expected_title.len())
        {
            return Err(INVALID.into());
        }
        headings.push(ChapterHeadingAnchor {
            line: row.line,
            original: row.original,
            expected_title: row.expected_title,
        });
    }
    let (source, guess, fingerprint) = super::chapter_source_review::decode_snapshot(
        request.path,
        request.source_blake3,
        request.encoding,
    )?;
    // The strict decoder already stripped any transport BOM. The legacy skill
    // would interpret another leading U+FEFF as transport and shift coordinates.
    if source.starts_with('\u{feff}') {
        return Err("解码后的首字符为 U+FEFF，不能安全定位章节计划。".into());
    }
    let plan = AuthoredChapterPlan {
        candidate_id: "local-author-plan",
        policy,
        headings: &headings,
    };
    let engine = SkillEngine::with_builtins();
    let review = engine
        .inspect_chapter_plan(&source, &plan)
        .map_err(|_| "章节计划未通过原稿锚点、保护范围或原生导入核对；未修改原稿。")?;
    Ok(json!({
        "state":"review_only",
        "source_blake3":fingerprint,
        "source_encoding":guess.label,
        "had_bom":guess.had_bom,
        "offset_unit":"decoded_utf8_bytes",
        "policy":policy,
        "chapters":review.chapters(),
        "plan_applied":false,
        "publication_approved":false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::content_fingerprint;
    use std::io::Write;
    use std::{fs, path::PathBuf};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    fn scratch(tag: &str, raw: &[u8]) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "abf_mcp_private_chapter_plan_{tag}_{}.md",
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
    fn registered_skill_rechecks_exact_typed_plan_and_returns_no_text() {
        let list = rpc("tools/list", json!({}));
        assert!(list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == TOOL));
        let decoded = "# 第一章 PRIVATE_A\r\n这是正文 SECRET。\r\n\r\n# 第二章 PRIVATE_B\r\n另一行 SECRET。\r\n";
        let bytes = format!("\u{feff}{decoded}").into_bytes();
        let file = scratch("main", &bytes);
        let digest = content_fingerprint(&bytes);
        let args = json!({"path":file.0,"source_blake3":digest,"plan":{
            "policy":"markdown_atx_hierarchy","headings":[
                {"line":1,"original":"# 第一章 PRIVATE_A","expected_title":"第一章 PRIVATE_A"},
                {"line":4,"original":"# 第二章 PRIVATE_B","expected_title":"第二章 PRIVATE_B"}
            ]
        }});
        let invoke = |arg| rpc("tools/call", json!({"name":TOOL,"arguments":arg}));
        let output = invoke(args.clone());
        assert_eq!(output["isError"], false, "{output}");
        let payload = output["content"][0]["text"].as_str().unwrap();
        assert!(
            !payload.contains("PRIVATE") && !payload.contains("SECRET") && !payload.contains(".md")
        );
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["state"], "review_only");
        assert_eq!(data["plan_applied"], false);
        assert_eq!(data["source_blake3"], digest);
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["chapters"][0]["heading_byte_start"], 0);
        assert_eq!(
            data["chapters"][1]["heading_byte_start"],
            decoded.find("# 第二章").unwrap()
        );
        assert_eq!(data["chapters"][1]["heading_line"], 4);
        let mut stale = args.clone();
        stale["source_blake3"] = json!("0".repeat(64));
        let mut forged = args.clone();
        forged["plan"]["headings"][0]["expected_title"] = json!("FORGED_SECRET");
        let mut unknown = args.clone();
        unknown["plan"]["headings"][0]["output"] = json!("FORGED_SECRET");
        for arg in [stale, forged, unknown] {
            let denied = invoke(arg);
            assert_eq!(denied["isError"], true);
            assert!(!denied.to_string().contains("FORGED_SECRET"));
        }
        assert_eq!(fs::read(&file.0).unwrap(), bytes);
        let signed_with_authored_feff = format!("\u{feff}\u{feff}{decoded}").into_bytes();
        let second = scratch("second_feff", &signed_with_authored_feff);
        let mut double_bom = args;
        double_bom["path"] = json!(second.0);
        double_bom["source_blake3"] = json!(content_fingerprint(&signed_with_authored_feff));
        let denied = invoke(double_bom);
        assert_eq!(denied["isError"], true);
        assert!(denied["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("U+FEFF"));
        assert_eq!(fs::read(&second.0).unwrap(), signed_with_authored_feff);
    }
}
