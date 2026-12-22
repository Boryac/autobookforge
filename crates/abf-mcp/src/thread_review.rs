//! Read-only exact story-thread reconciliation through the MCP stdio boundary.
use std::path::Path;

use abf_ingest::structure::reconstruct;
use abf_ir::{content_fingerprint, AuthorSource};
use abf_proofread::review_authored_threads;
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const TOOL: &str = "review_authored_story_threads";
const SOURCE_MAX: usize = 4 * 1024 * 1024;
const SIDECAR_MAX: usize = 32 * 1024;
const MAX_LF: usize = 20_000;

pub(super) fn definition() -> Value {
    json!({
        "name": TOOL,
        "description": "只读核对作者标定的伏笔与回收定位，不返回正文、猜测剧情、写文件或调用模型。限定已固定原始 BLAKE3 的本地 UTF-8 TXT 与旁车。",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "required": ["path","source_blake3","sidecar_path","sidecar_blake3"],
            "properties": {
                "path": { "type":"string", "maxLength":2048, "description":"本地普通 UTF-8 TXT 绝对路径，最多 4 MiB。" },
                "source_blake3": { "type":"string", "pattern":"^[0-9a-f]{64}$" },
                "sidecar_path": { "type":"string", "maxLength":2048, "description":"本地作者旁车 JSON 绝对路径，最多 32 KiB。" },
                "sidecar_blake3": { "type":"string", "pattern":"^[0-9a-f]{64}$" }
            }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    path: String,
    source_blake3: String,
    sidecar_path: String,
    sidecar_blake3: String,
}

fn pinned_input(
    path: &str,
    digest: &str,
    extension: &str,
    byte_limit: usize,
) -> Result<Vec<u8>, String> {
    if path.len() > 2048
        || path.chars().any(char::is_control)
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("原稿或旁车路径与摘要声明无效。".into());
    }
    let path = Path::new(path);
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err("只支持明确的 UTF-8 TXT 原稿和 JSON 旁车。".into());
    }
    let bytes = super::chapter_source_review::bounded_local_snapshot(path, byte_limit)?;
    if content_fingerprint(&bytes) != digest {
        return Err("当前精确字节与声明的 BLAKE3 不匹配。".into());
    }
    Ok(bytes)
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    let request = Request::deserialize(args)
        .map_err(|_| "需要明确的本地 TXT、JSON 及两份原始字节 BLAKE3，不能有未知字段。")?;
    let original = pinned_input(&request.path, &request.source_blake3, "txt", SOURCE_MAX)?;
    let sidecar = pinned_input(
        &request.sidecar_path,
        &request.sidecar_blake3,
        "json",
        SIDECAR_MAX,
    )?;
    let raw = String::from_utf8(original).map_err(|_| "结构审阅只支持有效 UTF-8 原稿。")?;
    if raw.contains('\0')
        || raw.ends_with('\r')
        || raw
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'\r' && pair[1] != b'\n')
        || raw
            .bytes()
            .filter(|&byte| byte == b'\n')
            .take(MAX_LF)
            .count()
            == MAX_LF
    {
        return Err("原稿包含不支持的换行或超过物理行预算。".into());
    }
    let body = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let bom_bytes = raw.len() - body.len();
    let (mut book, _) = reconstruct(body, "");
    if bom_bytes != 0 {
        // Native ingest uses the decoded body. Translate all chapter/block locations back
        // to the exact directly supplied UTF-8 bytes without rewriting the source.
        for chapter in &mut book.chapters {
            for span in chapter.span.iter_mut().chain(
                chapter
                    .blocks
                    .iter_mut()
                    .filter_map(|block| block.span.as_mut()),
            ) {
                span.start += bom_bytes;
                span.end += bom_bytes;
            }
        }
    }
    let report = review_authored_threads(&book, &AuthorSource::new(raw), &sidecar, &[])
        .map_err(|error| error.to_string())?;
    Ok(json!({
        "state": "review_only",
        "offset_unit": "original_utf8_bytes",
        "had_utf8_bom": bom_bytes != 0,
        "review": report,
    }))
}
