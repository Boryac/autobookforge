//! Source-pinned, offline Book diagnostics exposed through the existing stdio MCP.
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Component, Path};

use abf_ingest::encoding::{decode_strict, EncodingGuess};
use abf_ingest::{HeadingPolicy, StrictEncoding};
use abf_ir::{content_fingerprint, AuthorSource, BookMeta};
use abf_proofread::{PatchKind, ProofLevel, ProofreadConfig, ProofreadEngine};
use serde::Deserialize;
use serde_json::{json, Value};

const SOURCE_MAX: usize = 4 * 1024 * 1024;
pub(super) const TOOL: &str = "review_duplicate_chapters";
pub(super) const CLEANUP_TOOL: &str = "review_text_cleanup";
const CLEANUP_RESULTS_MAX: usize = 64;

pub(super) fn definition() -> Value {
    json!({
        "name": TOOL,
        "description": "只读检查明确指定的本地 TXT/Markdown 原稿中可精确核实的重复章节。不返回正文，不修改原稿，不调用模型。",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": {
                    "type": "string", "maxLength": 2048,
                    "description": "原稿的普通本地绝对路径，TXT 或 Markdown，最大 4 MiB。不接受网络路径或链接。"
                },
                "source_blake3": {
                    "type": "string", "pattern": "^[0-9a-f]{64}$",
                    "description": "独立取得的原始文件字节 BLAKE3；与当前快照不同则拒绝。"
                },
                "encoding": {
                    "type": "string", "enum": ["utf-8","utf-16le","utf-16be","utf-32le","utf-32be","gb18030","big5"],
                    "description": "可选显式编码。不指定时只接受有签名的 Unicode 或有效 UTF-8。"
                },
                "heading_policy": {
                    "type": "string", "enum": ["legacy","markdown-atx"],
                    "description": "默认 legacy；Markdown 可明示使用 ATX 层级。"
                }
            },
            "required": ["path", "source_blake3"]
        }
    })
}

pub(super) fn cleanup_definition() -> Value {
    let mut schema = definition()["inputSchema"].clone();
    schema["properties"]
        .as_object_mut()
        .unwrap()
        .remove("heading_policy");
    json!({
        "name": CLEANUP_TOOL,
        "description": "只读复核指定本地原稿的确定性 L1 清洗建议；最多 64 个定位，不返回原文和替换内容，不写入、不调用模型。",
        "inputSchema": schema,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CleanupRequest {
    path: String,
    source_blake3: String,
    encoding: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    path: String,
    source_blake3: String,
    encoding: Option<String>,
    heading_policy: Option<String>,
}

fn codec(value: Option<&str>) -> Result<Option<StrictEncoding>, &'static str> {
    use StrictEncoding::*;
    Ok(match value {
        None => None,
        Some("utf-8") => Some(Utf8),
        Some("utf-16le") => Some(Utf16Le),
        Some("utf-16be") => Some(Utf16Be),
        Some("utf-32le") => Some(Utf32Le),
        Some("utf-32be") => Some(Utf32Be),
        Some("gb18030") => Some(Gb18030),
        Some("big5") => Some(Big5),
        _ => return Err("不支持所选编码。"),
    })
}

#[cfg(windows)]
fn local_root(path: &Path) -> bool {
    use std::path::Prefix;
    matches!(path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
}

#[cfg(not(windows))]
fn local_root(path: &Path) -> bool {
    !path.as_os_str().to_string_lossy().starts_with("//")
}

#[cfg(windows)]
fn plain_segment(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.contains(':')
        && !name.ends_with([' ', '.'])
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|&prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
}

#[cfg(not(windows))]
fn plain_segment(_name: &std::ffi::OsStr) -> bool {
    true
}

fn is_redirected(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

fn local_snapshot(path: &Path) -> Result<Vec<u8>, &'static str> {
    bounded_local_snapshot(path, SOURCE_MAX)
        .map_err(|_| "只能核对普通本地绝对路径下不超过 4 MiB 的文本原稿。")
}

pub(super) fn bounded_local_snapshot(
    path: &Path,
    max_bytes: usize,
) -> Result<Vec<u8>, &'static str> {
    const DENIED: &str = "只能核对指定大小范围内的普通本地绝对路径文件。";
    if !path.is_absolute()
        || !local_root(path)
        || path.components().any(|component| match component {
            Component::Normal(name) => !plain_segment(name),
            Component::ParentDir | Component::CurDir => true,
            _ => false,
        })
    {
        return Err(DENIED);
    }
    // Refuse redirections in any known ancestor as well as the final file.
    for ancestor in path.ancestors().take_while(|entry| entry.is_absolute()) {
        let meta = fs::symlink_metadata(ancestor).map_err(|_| DENIED)?;
        if is_redirected(&meta)
            || (ancestor != path && !meta.is_dir())
            || (ancestor == path && !meta.is_file())
        {
            return Err(DENIED);
        }
    }
    let file = File::open(path).map_err(|_| DENIED)?;
    let meta = file.metadata().map_err(|_| DENIED)?;
    if !meta.is_file() || is_redirected(&meta) || meta.len() == 0 || meta.len() > max_bytes as u64 {
        return Err(DENIED);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DENIED)?;
    if bytes.len() != meta.len() as usize {
        return Err(DENIED);
    }
    Ok(bytes)
}

pub(super) fn decode_snapshot(
    path: &str,
    expected: &str,
    encoding: Option<&str>,
) -> Result<(String, EncodingGuess, String), String> {
    if path.len() > 2048
        || path.chars().any(char::is_control)
        || expected.len() != 64
        || !expected
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("原稿路径或 BLAKE3 声明无效。".into());
    }
    let path = Path::new(path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "txt" | "text" | "md" | "markdown") {
        return Err("仅支持 TXT 或 Markdown 原稿。".into());
    }
    let encoding = codec(encoding)?;
    let bytes = local_snapshot(path)?;
    let raw_fingerprint = content_fingerprint(&bytes);
    if raw_fingerprint != expected {
        return Err("当前原稿字节与声明的 BLAKE3 不匹配。".into());
    }

    let (decoded, guess) = decode_strict(&bytes, encoding).map_err(|error| error.to_string())?;
    Ok((decoded, guess, raw_fingerprint))
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    if ["encoding", "heading_policy"]
        .iter()
        .any(|name| args.get(*name).is_some_and(Value::is_null))
    {
        return Err("可选字段如提供，须为有效字符串。".into());
    }
    let request: Request = serde_json::from_value(args.clone())
        .map_err(|_| "需要明确的原稿路径和 BLAKE3，并且不能有未知字段。")?;
    let extension = Path::new(&request.path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let heading_policy = match request.heading_policy.as_deref() {
        None | Some("legacy") => HeadingPolicy::Legacy,
        Some("markdown-atx") if matches!(extension.as_str(), "md" | "markdown") => {
            HeadingPolicy::MarkdownAtxHierarchy
        }
        _ => return Err("标题策略无效，或 ATX 未用于 Markdown。".into()),
    };
    let (decoded, guess, raw_fingerprint) = decode_snapshot(
        &request.path,
        &request.source_blake3,
        request.encoding.as_deref(),
    )?;
    let source = AuthorSource::new(decoded);
    let (book, _) = abf_ingest::structure::reconstruct_with_heading_policy(
        source.as_str(),
        BookMeta::default(),
        heading_policy,
    )
    .map_err(|error| error.to_string())?;
    let review = abf_proofread::chapter_review::review_duplicate_chapters(&book, &source)
        .map_err(|error| error.to_string())?;
    Ok(json!({
        "state": "review_only",
        "source_blake3": raw_fingerprint,
        "source_encoding": guess.label,
        "had_bom": guess.had_bom,
        "offset_unit": "decoded_utf8_bytes",
        "review": review,
    }))
}

pub(super) fn cleanup_call(args: &Value) -> Result<Value, String> {
    if args.get("encoding").is_some_and(Value::is_null) {
        return Err("可选编码字段如提供，须为有效字符串。".into());
    }
    let request: CleanupRequest = serde_json::from_value(args.clone())
        .map_err(|_| "需要明确的原稿路径和 BLAKE3，且不允许未知字段。")?;
    let (decoded, guess, raw_fingerprint) = decode_snapshot(
        &request.path,
        &request.source_blake3,
        request.encoding.as_deref(),
    )?;
    let source = AuthorSource::new(decoded);
    let config = ProofreadConfig {
        levels: vec![ProofLevel::L1],
        ..ProofreadConfig::default()
    };
    let report = ProofreadEngine::run(&source, &config, None, None);
    let total = report.patches.len();
    let mut selected: Vec<_> = report.patches.iter().take(CLEANUP_RESULTS_MAX).collect();
    selected.sort_by_key(|patch| patch.span.start);
    let bytes = source.as_str().as_bytes();
    let (mut offset, mut line) = (0usize, 1usize);
    let findings: Vec<_> = selected
        .into_iter()
        .map(|patch| {
            let start = patch.span.start as usize;
            let end = patch.span.end as usize;
            line += bytes[offset..start]
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count();
            offset = start;
            let line_end = line
                + bytes[start..end]
                    .iter()
                    .filter(|&&byte| byte == b'\n')
                    .count();
            let category = match patch.reason.as_str() {
                "疑似导入网页的整行导航，建议人工核对后删除" => {
                    "website_navigation"
                }
                "疑似导入网页的独立推广行，建议人工核对后删除" => {
                    "website_promotion"
                }
                "Unicode NFC 归一化" => "unicode_nfc",
                "Mojibake 反向修复（UTF-8 误按 Latin-1/Windows-1252 解码）" => "mojibake",
                _ if patch.kind == PatchKind::Strip => "invisible_control",
                _ => "other_l1",
            };
            json!({"category": category,"span": patch.span,"line_start": line,"line_end": line_end})
        })
        .collect();
    Ok(json!({
        "state": "review_only",
        "source_blake3": raw_fingerprint,
        "source_encoding": guess.label,
        "had_bom": guess.had_bom,
        "offset_unit": "decoded_utf8_bytes",
        "findings_total": total,
        "truncated": total > findings.len(),
        "findings": findings,
    }))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str, raw: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!(
                "abf_mcp_chapters_{}_{}",
                std::process::id(),
                name
            ));
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap();
            file.write_all(raw).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn rpc(method: &str, params: Value) -> Value {
        let line = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
        serde_json::from_str(&crate::handle_line(&line).unwrap()).unwrap()
    }

    fn call_tool(arguments: Value) -> Value {
        rpc("tools/call", json!({"name":TOOL,"arguments":arguments}))["result"].clone()
    }

    #[test]
    fn cleanup_rpc_is_source_pinned_metadata_only_bounded_and_fence_aware() {
        const CLEANUP: &str = "review_text_cleanup";
        let list = rpc("tools/list", json!({}));
        let def = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == CLEANUP)
            .unwrap();
        assert_eq!(
            def["inputSchema"]["required"],
            json!(["path", "source_blake3"])
        );
        assert!(def["inputSchema"]["properties"]
            .get("heading_policy")
            .is_none());

        let nav = "上一章 | 目录 | 下一章";
        let public_fixture_line = format!("{nav}\r\n\r\n");
        let header = format!("# PRIVATE_TITLE\r\n\r\n~~~text\r\n{nav}\r\n~~~\r\n\r\n");
        let decoded = format!("{header}{}", public_fixture_line.repeat(68));
        let raw = format!("\u{FEFF}{decoded}").into_bytes();
        let input = Scratch::new("private-cleanup.md", &raw);
        let pin = content_fingerprint(&raw);
        let args = json!({"path":input.0, "source_blake3":pin});
        let invoke = |args: Value| {
            rpc("tools/call", json!({"name":CLEANUP,"arguments":args}))["result"].clone()
        };
        let result = invoke(args.clone());
        assert_eq!(result["isError"], false);
        let payload = result["content"][0]["text"].as_str().unwrap();
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["state"], "review_only");
        assert_eq!(data["source_blake3"], pin);
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["offset_unit"], "decoded_utf8_bytes");
        assert_eq!(data["findings_total"], 68);
        assert_eq!(data["truncated"], true);
        let rows = data["findings"].as_array().unwrap();
        assert_eq!(rows.len(), 64);
        for (i, row) in rows.iter().enumerate() {
            let start = header.len() + i * public_fixture_line.len();
            assert_eq!(
                *row,
                json!({
                    "category": "website_navigation",
                    "span": {"start": start, "end": start + nav.len()},
                    "line_start": 7 + i * 2, "line_end": 7 + i * 2,
                })
            );
        }
        assert!(
            !payload.contains("PRIVATE")
                && !payload.contains(nav)
                && !payload.contains("private-cleanup.md")
        );
        let mut stale = args.clone();
        stale["source_blake3"] = json!("0".repeat(64));
        let mut unknown = args;
        unknown["heading_policy"] = json!("legacy");
        for refusal in [invoke(stale), invoke(unknown)] {
            assert_eq!(refusal["isError"], true);
            assert!(!refusal["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("private-cleanup.md"));
        }
        assert_eq!(fs::read(&input.0).unwrap(), raw);
    }

    #[test]
    fn registered_exact_source_review_reports_locations_without_prose_or_mutation() {
        let registered = rpc("tools/list", json!({}));
        let found = registered["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == TOOL)
            .unwrap();
        assert_eq!(
            found["inputSchema"]["required"],
            json!(["path", "source_blake3"])
        );
        assert_eq!(found["inputSchema"]["additionalProperties"], false);

        let body = format!(
            "PRIVATE_BODY{}。\r\n\r\n{}。",
            "甲𠮷".repeat(42),
            "乙".repeat(70)
        );
        let decoded = format!(
            "# PRIVATE_TITLE_one\r\n\r\n{body}\r\n\r\n# PRIVATE_TITLE_two\r\n\r\n{body}\r\n"
        );
        let raw = format!("\u{FEFF}{decoded}").into_bytes();
        let input = Scratch::new("proof.md", &raw);
        let pin = content_fingerprint(&raw);
        let args = json!({"path": input.0, "source_blake3":pin,"heading_policy":"markdown-atx"});
        let output = call_tool(args.clone());
        assert_eq!(output["isError"], false);
        let payload = output["content"][0]["text"].as_str().unwrap();
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["state"], "review_only");
        assert_eq!(data["source_blake3"], pin);
        assert_eq!(data["source_encoding"], "utf-8");
        assert_eq!(data["had_bom"], true);
        assert_eq!(data["offset_unit"], "decoded_utf8_bytes");
        assert_eq!(data["review"]["checked_chapters"], 2);
        assert_eq!(data["review"]["findings_total"], 1);
        let location = &data["review"]["findings"][0];
        for (ordinal, key, id) in [(0usize, "first", "ch000"), (1, "repeated", "ch001")] {
            assert_eq!(location[key]["chapter_id"], id);
            let span = &location[key]["body_span"];
            let start = span["start"].as_u64().unwrap() as usize;
            let end = span["end"].as_u64().unwrap() as usize;
            assert_eq!(decoded.match_indices(&body).nth(ordinal).unwrap().0, start);
            assert_eq!(&decoded[start..end], body);
        }
        assert!(!payload.contains("PRIVATE") && !payload.contains("proof.md"));
        assert_eq!(fs::read(&input.0).unwrap(), raw);

        let mut stale = args;
        stale["source_blake3"] = json!("0".repeat(64));
        let refusal = call_tool(stale);
        assert_eq!(refusal["isError"], true);
        assert!(!refusal["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("proof.md"));
    }

    #[test]
    fn actual_rpc_refuses_unapproved_or_unbounded_reads_and_never_falls_back() {
        let signed_invalid = [0xEF, 0xBB, 0xBF, 0xFF];
        let input = Scratch::new("invalid.txt", &signed_invalid);
        let pin = content_fingerprint(&signed_invalid);
        for args in [
            json!({"path":input.0,"source_blake3":pin}),
            json!({"path":input.0,"source_blake3":pin,"encoding":"big5"}),
            json!({"path":input.0,"source_blake3":pin,"encoding":null}),
            json!({"path":input.0,"source_blake3":pin,"heading_policy":"markdown-atx"}),
            json!({"path":input.0,"source_blake3":pin,"output":"unexpected.txt"}),
            json!({"path":"relative.txt","source_blake3":pin}),
            json!({"path":input.0.parent().unwrap().join("..").join("outside.txt"),"source_blake3":pin}),
        ] {
            let response = call_tool(args);
            assert_eq!(response["isError"], true);
            assert!(!response["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("invalid.txt"));
        }
        let oversized = Scratch::new("oversized.txt", b"x");
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&oversized.0)
            .unwrap();
        file.set_len(SOURCE_MAX as u64 + 1).unwrap();
        let result = call_tool(json!({"path":oversized.0,"source_blake3":pin}));
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["content"][0]["text"],
            "只能核对普通本地绝对路径下不超过 4 MiB 的文本原稿。"
        );
        assert_eq!(fs::read(&input.0).unwrap(), signed_invalid);
    }
}
