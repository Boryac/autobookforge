//! Structure-only source preflight: no produced artifact is opened or certified.
use std::path::Path;

use abf_ingest::HeadingPolicy;
use abf_ir::{BlockKind, BookMeta};
use abf_preflight::{PreflightCenter, PreflightOptions, Severity};
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const TOOL: &str = "review_manuscript_preflight";
const MAX_SOURCE_BYTES: usize = 512 * 1024;
const MAX_CHAPTERS: usize = 256;
const MAX_BLOCKS: usize = 4096;
const MAX_FINDINGS: usize = 64;

pub(super) fn definition() -> Value {
    let mut schema = super::chapter_source_review::cleanup_definition()["inputSchema"].clone();
    schema["required"] = json!([
        "path",
        "source_blake3",
        "declared_book_title",
        "heading_policy"
    ]);
    schema["properties"]["declared_book_title"] = json!({
        "type":"string", "maxLength":320,
        "description":"明确输入拟出版书名；为空时报告缺书名。不从文件名或章名推断。"
    });
    schema["properties"]["heading_policy"] = json!({
        "type":"string","enum":["legacy","markdown-atx"],
    });
    json!({
        "name":TOOL,
        "description":"对固定本地原稿执行原生出版前结构检查，只返回诊断代码、级别和定位。不构建 EPUB，不执行修复，不核发认证。解码后原稿限 512 KiB。",
        "inputSchema":schema,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    path: &'a str,
    source_blake3: &'a str,
    encoding: Option<&'a str>,
    declared_book_title: &'a str,
    heading_policy: &'a str,
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    const INVALID: &str = "需要明确的本地原稿、原始 BLAKE3、拟出版书名和章节策略。";
    if args.get("encoding").is_some_and(Value::is_null) {
        return Err(INVALID.into());
    }
    let request = Request::deserialize(args).map_err(|_| INVALID)?;
    if request.declared_book_title.len() > 320
        || request
            .declared_book_title
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{FEFF}'))
    {
        return Err("拟出版书名只能是有界单行文本。".into());
    }
    let policy = match request.heading_policy {
        "legacy" => HeadingPolicy::Legacy,
        "markdown-atx"
            if Path::new(request.path)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
                }) =>
        {
            HeadingPolicy::MarkdownAtxHierarchy
        }
        _ => return Err("章节策略无效；ATX 仅用于 Markdown。".into()),
    };
    let (source, guess, digest) = super::chapter_source_review::decode_snapshot(
        request.path,
        request.source_blake3,
        request.encoding,
    )?;
    if source.len() > MAX_SOURCE_BYTES {
        return Err("解码后的原稿超过 512 KiB 结构检查范围。".into());
    }
    let (book, _) = abf_ingest::structure::reconstruct_with_heading_policy(
        &source,
        BookMeta {
            title: request.declared_book_title.into(),
            ..BookMeta::default()
        },
        policy,
    )
    .map_err(|_| "原稿未通过所声明的原生章节策略。")?;
    if book.chapters.len() > MAX_CHAPTERS || book.total_blocks() > MAX_BLOCKS {
        return Err("原生书稿超过章节或内容块数量限制。".into());
    }
    let body_blocks = book
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .filter(|block| {
            matches!(block.kind, BlockKind::Paragraph | BlockKind::Quote)
                && !block.text.trim().is_empty()
        })
        .count();
    let report = PreflightCenter::run(
        &book,
        &PreflightOptions {
            // The residual proofread check uses reconstructed concatenated text,
            // not original source spans. The separate exact L1 route handles it.
            run_proofread: false,
            ..PreflightOptions::default()
        },
    );

    let known_code = |code: &str| match code {
        "EmptyBook" => "EmptyBook",
        "MissingTitle" => "MissingTitle",
        "EmptyChapter" => "EmptyChapter",
        "HeadingSkip" => "HeadingSkip",
        "EncodingReplacement" => "EncodingReplacement",
        "HalfwidthPunct" => "HalfwidthPunct",
        "LongParagraph" => "LongParagraph",
        _ => "OtherNativeDiagnostic",
    };
    let mut rows = Vec::with_capacity(MAX_FINDINGS);
    if body_blocks == 0 {
        rows.push(json!({"code":"NoNativeBodyBlocks","severity":"error","source_span":null}));
    }
    for priority in [Severity::Error, Severity::Warning, Severity::Info] {
        rows.extend(
            report
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == priority)
                .take(MAX_FINDINGS - rows.len())
                .map(|diagnostic| {
                    json!({
                        "code":known_code(&diagnostic.code),
                        "severity":diagnostic.severity,
                        "source_span":diagnostic.location.span.filter(|span| span.start<span.end
                            && source.get(span.start..span.end).is_some()),
                    })
                }),
        );
    }
    let count = report.diagnostics.len() + usize::from(body_blocks == 0);
    Ok(json!({
        "state":if report.ready && body_blocks>0 {"no_blocking_source_findings"}else{"held_for_source_review"},
        "review_scope":"native_manuscript_structure_only",
        "source_blake3":digest,"source_encoding":guess.label,"had_bom":guess.had_bom,
        "offset_unit":"decoded_utf8_bytes",
        "title_supplied":!request.declared_book_title.trim().is_empty(),
        "native_chapter_count":book.chapters.len(),"native_body_block_count":body_blocks,
        "native_summary": {"errors":report.summary.errors,"warnings":report.summary.warnings,"infos":report.summary.infos},
        "findings_total":count,"truncated":count>rows.len(),"findings":rows,
        "epub_verified":false,"publication_approved":false,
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
            "abf_mcp_private_preflight_{}_{tag}.md",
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
    fn actual_rpc_checks_source_title_heading_and_body_without_certifying_epub() {
        let tools = rpc("tools/list", json!({}));
        assert!(tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == TOOL));
        let invoke = |arguments| rpc("tools/call", json!({"name":TOOL,"arguments":arguments}));
        let decoded = "# PRIVATE_HEADING\r\n\r\n正文\u{fffd}不可忽略。\r\n";
        let signed = format!("\u{feff}{decoded}");
        let file = scratch("signed", signed.as_bytes());
        let args = json!({"path":file.0,"source_blake3":content_fingerprint(signed.as_bytes()),
        "heading_policy":"markdown-atx","declared_book_title":""});
        let result = invoke(args.clone());
        assert_eq!(result["isError"], false, "{result}");
        let payload = result["content"][0]["text"].as_str().unwrap();
        assert!(
            !payload.contains("PRIVATE")
                && !payload.contains("不可忽略")
                && !payload.contains(".md")
        );
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["state"], "held_for_source_review");
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["native_summary"]["errors"], 2);
        assert_eq!(data["findings"][0]["code"], "MissingTitle");
        assert_eq!(data["findings"][1]["code"], "EncodingReplacement");
        assert_eq!(
            data["findings"][1]["source_span"]["start"],
            decoded.find("正文").unwrap()
        );
        assert_eq!(data["publication_approved"], false);
        let mut stale = args.clone();
        stale["source_blake3"] = json!("0".repeat(64));
        assert_eq!(invoke(stale)["isError"], true);

        for (tag, raw, expected) in [
            (
                "body",
                "# 第章\r\n\r\n没有问题的正文。\r\n",
                "no_blocking_source_findings",
            ),
            ("no_body", "# 第章\r\n", "held_for_source_review"),
        ] {
            let book = scratch(tag, raw.as_bytes());
            let result = invoke(
                json!({"path":book.0,"source_blake3":content_fingerprint(raw.as_bytes()),
                "heading_policy":"markdown-atx","declared_book_title":"PRIVATE_BOOK"}),
            );
            assert_eq!(result["isError"], false, "{result}");
            let payload = result["content"][0]["text"].as_str().unwrap();
            assert!(!payload.contains("PRIVATE_BOOK"));
            let data: Value = serde_json::from_str(payload).unwrap();
            assert_eq!(data["state"], expected);
            assert_eq!(data["epub_verified"], false);
            if tag == "no_body" {
                assert_eq!(data["findings"][0]["code"], "NoNativeBodyBlocks");
            }
            assert_eq!(fs::read(&book.0).unwrap(), raw.as_bytes());
        }
        assert_eq!(fs::read(&file.0).unwrap(), signed.as_bytes());
    }
}
