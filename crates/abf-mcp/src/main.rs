//! # abf-mcp —— stdio JSON-RPC 2.0 MCP Server
//!
//! 让外部 AI Agent 以标准 MCP 协议调用 autobookforge 的能力（精校 / 体检 / 技能 /
//! diff / 摄取信息 / 构建）。传输采用 MCP stdio：每行一个 JSON-RPC 2.0 消息。
//!
//! 暴露的每个工具都只调用底层确定性管线；技能类工具（`run_skill`）仍受 Schema +
//! 幻觉防火墙约束，只回传结构化指令。

use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{json, Value};

mod chapter_plan_review;
mod chapter_source_review;
mod glossary_review;
mod source_preflight;
mod thread_review;
mod verse_review;
mod version_review;

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle_line(&line) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
}

struct RpcError {
    code: i64,
    message: String,
}

fn handle_line(line: &str) -> Option<String> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(err_response(Value::Null, -32700, "JSON 解析失败")),
    };
    let is_notification = msg.get("id").is_none();
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");

    let result = dispatch(method, msg.get("params"));
    if is_notification {
        return None;
    }
    Some(match result {
        Ok(v) => ok_response(id, v),
        Err(e) => err_response(id, e.code, &e.message),
    })
}

fn dispatch(method: &str, params: Option<&Value>) -> Result<Value, RpcError> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "abf-mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "notifications/initialized" => Ok(Value::Null),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_defs() })),
        "tools/call" => call_tool(params.unwrap_or(&Value::Null)),
        other => Err(RpcError {
            code: -32601,
            message: format!("未知方法：{other}"),
        }),
    }
}

fn tool_defs() -> Value {
    json!([
        chapter_source_review::definition(),
        chapter_plan_review::definition(),
        glossary_review::definition(),
        source_preflight::definition(),
        thread_review::definition(),
        version_review::definition(),
        verse_review::definition(),
        chapter_source_review::cleanup_definition(),
        {
            "name": "proofread",
            "description": "四层漏斗精校（默认 L1+L2），返回补丁、统计与统一 diff。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文本文件路径"},
                    "text": {"type": "string", "description": "直接传入的原文（优先于 path）"},
                    "levels": {"type": "array", "items": {"type": "string"}, "description": "精校层级，默认 [L1,L2]"},
                    "review_filter": {"type":"object","description":"Optional view-only category, level, and status filters.","properties":{
                        "categories":{"type":"array","items":{"enum":["spelling","punctuation","terminology","consistency","format","other"]}},
                        "levels":{"type":"array","items":{"enum":["L1","L2","L3","L4"]}},
                        "statuses":{"type":"array","items":{"enum":["Proposed","Accepted","Rejected"]}},
                        "include_allowlisted":{"type":"boolean"}
                    },"additionalProperties":false},
                    "review_allowlist": {"type":"array","maxItems":128,"description":"Exact proposed patch exceptions only; original report remains unchanged.","items":{
                        "type":"object","required":["rule","original"],"additionalProperties":false,"properties":{
                            "rule":{"enum":["idiom_typo","repeated_character","repeated_word","repeated_punctuation","canonical_term"]},
                            "original":{"type":"string"},"replacement":{"type":["string","null"]}
                        }
                    }}
                }
            }
        },
        {
            "name": "editorial_preview",
            "description": "Read-only offline editorial proposals for supplied text. Requires human review; cannot apply, open files or publish. Coordinates are UTF-8 bytes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": {"type":"string"},
                    "start_byte": {"type":"integer","minimum":0},
                    "end_byte": {"type":"integer","minimum":0}
                },
                "required": ["text"],
                "additionalProperties": false
            }
        },
        {
            "name": "preflight",
            "description": "出版前体检，返回 Diagnostic 列表与签发门结论（绿灯才 ready）。",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }
        },
        {
            "name": "run_skill",
            "description": "执行 Editorial Skill：对 LLM 返回的 JSON 做 Schema 校验 + 幻觉防火墙，只回结构化指令。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "json": {"type": "string", "description": "LLM 返回的 JSON 字符串"}
                },
                "required": ["name", "json"]
            }
        },
        {
            "name": "list_skills",
            "description": "列出内置 Editorial Skills 清单。",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "diff_review",
            "description": "生成原文与修订文本的 Git 风格统一 diff。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "original": {"type": "string"},
                    "revised": {"type": "string"}
                },
                "required": ["original", "revised"]
            }
        },
        {
            "name": "info",
            "description": "摄取并返回书稿摘要信息（标题 / 章节 / 字数 / 源类型）。",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }
        },
        {
            "name": "build",
            "description": "按 Bookfile 构建（EPUB/PDF + 视觉外壳）。",
            "inputSchema": {
                "type": "object",
                "properties": {"bookfile": {"type": "string"}},
                "required": ["bookfile"]
            }
        }
    ])
}

fn call_tool(params: &Value) -> Result<Value, RpcError> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| RpcError {
            code: -32602,
            message: "缺少工具名 name".into(),
        })?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let result = match name {
        "proofread" => tool_proofread(&args),
        chapter_source_review::TOOL => chapter_source_review::call(&args),
        chapter_plan_review::TOOL => chapter_plan_review::call(&args),
        glossary_review::TOOL => glossary_review::call(&args),
        source_preflight::TOOL => source_preflight::call(&args),
        thread_review::TOOL => thread_review::call(&args),
        version_review::TOOL => version_review::call(&args),
        verse_review::TOOL => verse_review::call(&args),
        chapter_source_review::CLEANUP_TOOL => chapter_source_review::cleanup_call(&args),
        "preflight" => tool_preflight(&args),
        "editorial_preview" => tool_editorial_preview(&args),
        "run_skill" => tool_run_skill(&args),
        "list_skills" => tool_list_skills(),
        "diff_review" => tool_diff_review(&args),
        "info" => tool_info(&args),
        "build" => tool_build(&args),
        other => Err(format!("未知工具：{other}")),
    };

    Ok(match result {
        Ok(v) => json!({
            "content": [{ "type": "text", "text": v.to_string() }],
            "isError": false
        }),
        Err(msg) => json!({
            "content": [{ "type": "text", "text": msg }],
            "isError": true
        }),
    })
}

fn sarg(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn require_sarg(args: &Value, key: &str) -> Result<String, String> {
    sarg(args, key).ok_or_else(|| format!("缺少参数 `{key}`"))
}

fn tool_proofread(args: &Value) -> Result<Value, String> {
    let text = match sarg(args, "text") {
        Some(t) => t,
        None => {
            let path = require_sarg(args, "path")?;
            std::fs::read_to_string(&path).map_err(|e| format!("读取文件失败：{e}"))?
        }
    };
    let levels: Vec<String> = args
        .get("levels")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_else(|| vec!["L1".into(), "L2".into()]);

    let cfg = abf_proofread::ProofreadConfig {
        levels: abf_proofread::ProofreadConfig::parse_levels(&levels.join(",")),
        ..Default::default()
    };
    let src = abf_ir::AuthorSource::new(text.clone());
    let report = abf_proofread::ProofreadEngine::run(&src, &cfg, None, None);
    let revised = report.apply(&src).map_err(|e| format!("合成失败：{e}"))?;
    let diff = abf_proofread::unified_diff(&text, &revised, 3);
    let review = if args.get("review_filter").is_some() || args.get("review_allowlist").is_some() {
        let filter = args
            .get("review_filter")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| format!("review_filter: {error}"))?
            .unwrap_or_default();
        let allowlist = args
            .get("review_allowlist")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| format!("review_allowlist: {error}"))?
            .unwrap_or_default();
        Some(abf_proofread::review_queue(
            &report.patches,
            &filter,
            &allowlist,
        ))
    } else {
        None
    };
    let mut response = json!({
        "stats": report.stats,
        "patches": report.patches,
        "diff": diff
    });
    if let Some(review) = review {
        response["review"] = json!(review);
    }
    Ok(response)
}

fn tool_editorial_preview(args: &Value) -> Result<Value, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Input {
        text: String,
        start_byte: Option<usize>,
        end_byte: Option<usize>,
    }
    let input: Input = serde_json::from_value(args.clone()).map_err(|error| error.to_string())?;
    let source = abf_ir::AuthorSource::new(input.text);
    let scope = abf_ir::Span::new(
        input.start_byte.unwrap_or(0),
        input.end_byte.unwrap_or(source.len()),
    );
    let mut session =
        abf_proofread::EditorialSession::new(source, scope).map_err(|error| error.to_string())?;
    let preview = session.preview(scope).map_err(|error| error.to_string())?;
    Ok(json!({
        "requires_human_review": true,
        "scope": preview.scope,
        "patches": preview.patches,
        "truncated": preview.truncated
    }))
}

fn tool_preflight(args: &Value) -> Result<Value, String> {
    let path = require_sarg(args, "path")?;
    let ingested = abf_ingest::ingest(Path::new(&path)).map_err(|e| format!("摄取失败：{e}"))?;
    let opts = abf_preflight::PreflightOptions::default();
    let report = abf_preflight::PreflightCenter::run(&ingested.book, &opts);
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

fn tool_run_skill(args: &Value) -> Result<Value, String> {
    let name = require_sarg(args, "name")?;
    let payload = require_sarg(args, "json")?;
    let engine = abf_skills::SkillEngine::with_builtins();
    let out = engine.apply(&name, &payload).map_err(|e| e.to_string())?;
    serde_json::to_value(&out).map_err(|e| e.to_string())
}

fn tool_list_skills() -> Result<Value, String> {
    let engine = abf_skills::SkillEngine::with_builtins();
    let list: Vec<Value> = engine
        .skills()
        .iter()
        .map(|s| serde_json::to_value(&s.manifest).unwrap_or(Value::Null))
        .collect();
    Ok(json!({ "skills": list }))
}

fn tool_diff_review(args: &Value) -> Result<Value, String> {
    let original = require_sarg(args, "original")?;
    let revised = require_sarg(args, "revised")?;
    Ok(json!({ "diff": abf_proofread::unified_diff(&original, &revised, 3) }))
}

fn tool_info(args: &Value) -> Result<Value, String> {
    let path = require_sarg(args, "path")?;
    let ingested = abf_ingest::ingest(Path::new(&path)).map_err(|e| format!("摄取失败：{e}"))?;
    let book = &ingested.book;
    let encoding = ingested
        .encoding
        .as_ref()
        .map(|e| format!("{e:?}"))
        .unwrap_or_default();
    Ok(json!({
        "title": book.meta.title,
        "author": book.meta.author,
        "chapters": book.chapters.len(),
        "blocks": book.total_blocks(),
        "words": book.word_count(),
        "source": format!("{:?}", ingested.source),
        "encoding": encoding
    }))
}

fn tool_build(args: &Value) -> Result<Value, String> {
    let bookfile = require_sarg(args, "bookfile")?;
    let report = abf_pipeline::build_from_bookfile(Path::new(&bookfile))
        .map_err(|e| format!("构建失败：{e}"))?;
    Ok(json!({
        "title": report.book_title,
        "chapters": report.chapters,
        "blocks": report.blocks,
        "epub": report.epub.map(|p| p.to_string_lossy().to_string()),
        "pdf": report.pdf.map(|p| p.to_string_lossy().to_string()),
        "elapsed_ms": report.elapsed_ms
    }))
}

fn ok_response(id: Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn err_response(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proofread_review_filter_is_additive_and_cannot_change_report() {
        let text = "这是是迫不急待。。";
        let before = tool_proofread(&json!({"text":text})).unwrap();
        let filtered = tool_proofread(&json!({
            "text":text,"review_filter":{"categories":["punctuation"]},
            "review_allowlist":[{"rule":"repeated_punctuation","original":"。","replacement":null}]
        }))
        .unwrap();
        assert_eq!(filtered["patches"], before["patches"]);
        assert_eq!(filtered["stats"], before["stats"]);
        assert_eq!(filtered["diff"], before["diff"]);
        assert_eq!(filtered["review"], json!([]));
        let included = tool_proofread(&json!({
            "text":text,"review_filter":{"categories":["punctuation"],"include_allowlisted":true},
            "review_allowlist":[{"rule":"repeated_punctuation","original":"。","replacement":null}]
        }))
        .unwrap();
        assert_eq!(included["review"][0]["allowlisted"], true);
        assert_eq!(included["review"][0]["patch"]["status"], "Proposed");
    }

    #[test]
    fn editorial_preview_tools_cannot_read_a_path_or_approve() {
        let result = call_tool(
            &json!({"name":"editorial_preview","arguments":{"text":"甲迫不急待","start_byte":3}}),
        )
        .ok()
        .unwrap();
        assert_eq!(result["isError"], false);
        let value: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["requires_human_review"], true);
        assert_eq!(value["patches"][0]["span"]["start"], 3);
        assert_eq!(value["patches"][0]["status"], "Proposed");

        for args in [
            json!({"path":"secret.txt"}),
            json!({"text":"甲迫不急待","start_byte":1}),
            json!({"text":"甲","approve":true}),
        ] {
            let error = call_tool(&json!({"name":"editorial_preview","arguments":args}))
                .ok()
                .unwrap();
            assert_eq!(error["isError"], true);
        }

        let error = call_tool(&json!({"name":"editorial_approve","arguments":{}}))
            .ok()
            .unwrap();
        assert_eq!(error["isError"], true);
    }
}
