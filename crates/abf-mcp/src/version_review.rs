//! Compare only exact, uniquely attributable source bytes across two independent snapshots.
use std::{collections::HashMap, path::Path};

use abf_ingest::HeadingPolicy;
use abf_ir::{BlockKind, BookMeta, Span};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(super) const TOOL: &str = "compare_manuscript_versions";
const MAX_DECODED: usize = 512 * 1024;
const MAX_CHAPTERS: usize = 256;
const MAX_PARAGRAPHS: usize = 4096;
const MAX_ROWS_PER_SECTION: usize = 32;

pub(super) fn definition() -> Value {
    let snapshot = super::chapter_source_review::cleanup_definition()["inputSchema"].clone();
    json!({
        "name": TOOL,
        "description": "对照两份独立固定的本地原稿，仅报告原生章节和段落的精确字节匹配及未匹配位置；不推断改写、移动或删增。每份解码上限 512 KiB。",
        "inputSchema": {
            "type":"object","additionalProperties":false,
            "properties":{
                "before":snapshot,"after":snapshot,
                "heading_policy":{"type":"string","enum":["legacy","markdown-atx"]}
            },
            "required":["before","after","heading_policy"]
        },
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot<'a> {
    path: &'a str,
    source_blake3: &'a str,
    encoding: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    #[serde(borrow)]
    before: Snapshot<'a>,
    #[serde(borrow)]
    after: Snapshot<'a>,
    heading_policy: &'a str,
}

#[derive(Clone, Copy, Serialize)]
struct Location {
    chapter_ordinal: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    paragraph_ordinal: Option<usize>,
    span: Span,
}

#[derive(Default)]
struct Inventory<'a> {
    literal: HashMap<&'a str, Vec<Location>>,
    unverified: usize,
}

struct Scan<'a> {
    chapters: Inventory<'a>,
    paragraphs: Inventory<'a>,
}

impl<'a> Inventory<'a> {
    fn record(&mut self, literal: Option<&'a str>, location: Location) {
        if let Some(text) = literal.filter(|text| !text.trim().is_empty()) {
            self.literal.entry(text).or_default().push(location);
        } else {
            self.unverified += 1;
        }
    }
}

fn scan(text: &str, policy: HeadingPolicy) -> Result<Scan<'_>, &'static str> {
    if text.len() > MAX_DECODED {
        return Err("解码后的原稿超过 512 KiB 对照范围。");
    }
    let (book, _) =
        abf_ingest::structure::reconstruct_with_heading_policy(text, BookMeta::default(), policy)
            .map_err(|_| "原稿未通过所声明的原生章节策略。")?;
    if book.chapters.len() > MAX_CHAPTERS {
        return Err("原生章节数超过 256 章对照范围。");
    }
    let mut result = Scan {
        chapters: Inventory::default(),
        paragraphs: Inventory::default(),
    };
    let (mut previous_chapter_end, mut total_paragraphs) = (0, 0);
    for (index, chapter) in book.chapters.iter().enumerate() {
        let chapter_ordinal = index + 1;
        let chapter_span = chapter.span.filter(|span| {
            span.start >= previous_chapter_end
                && span.start < span.end
                && text.get(span.start..span.end).is_some()
        });
        if let Some(span) = chapter_span {
            previous_chapter_end = span.end;
            result.chapters.record(
                text.get(span.start..span.end),
                Location {
                    chapter_ordinal,
                    paragraph_ordinal: None,
                    span,
                },
            );
        } else {
            result.chapters.unverified += 1;
        }
        let mut paragraph_ordinal = 0;
        let mut previous_block_end = chapter_span.map_or(0, |span| span.start);
        for block in &chapter.blocks {
            if block.kind == BlockKind::Paragraph {
                paragraph_ordinal += 1;
                total_paragraphs += 1;
                if total_paragraphs > MAX_PARAGRAPHS {
                    return Err("原生段落数超过 4096 段对照范围。");
                }
            }
            let span = block.span.filter(|span| {
                chapter_span
                    .is_some_and(|chapter| span.start >= chapter.start && span.end <= chapter.end)
                    && span.start >= previous_block_end
                    && span.start < span.end
                    && text.get(span.start..span.end).is_some()
            });
            if let Some(span) = span {
                previous_block_end = span.end;
            }
            if block.kind == BlockKind::Paragraph {
                if let Some(span) = span {
                    let literal = text
                        .get(span.start..span.end)
                        .filter(|value| *value == block.text);
                    result.paragraphs.record(
                        literal,
                        Location {
                            chapter_ordinal,
                            paragraph_ordinal: Some(paragraph_ordinal),
                            span,
                        },
                    );
                } else {
                    result.paragraphs.unverified += 1;
                }
            }
        }
    }
    Ok(result)
}

#[derive(Serialize)]
struct Row {
    match_kind: &'static str,
    before: Option<Location>,
    after: Option<Location>,
}

fn compare(before: Inventory<'_>, after: Inventory<'_>) -> Value {
    let mut rows = Vec::new();
    let (mut same, mut different, mut before_only, mut after_only) = (0, 0, 0, 0);
    let (mut ambiguous_before, mut ambiguous_after) = (0, 0);
    for (literal, old) in before.literal.iter() {
        let new = after
            .literal
            .get(literal)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if old.len() > 1 || new.len() > 1 {
            ambiguous_before += old.len();
            ambiguous_after += new.len();
        } else if let Some(&next) = new.first() {
            let prev = old[0];
            let equal = prev.chapter_ordinal == next.chapter_ordinal
                && prev.paragraph_ordinal == next.paragraph_ordinal;
            let kind = if equal {
                same += 1;
                "same_ordinal"
            } else {
                different += 1;
                "different_ordinal"
            };
            rows.push(Row {
                match_kind: kind,
                before: Some(prev),
                after: Some(next),
            });
        } else {
            before_only += 1;
            rows.push(Row {
                match_kind: "before_only",
                before: Some(old[0]),
                after: None,
            });
        }
    }
    for (literal, new) in after.literal.iter() {
        if before.literal.contains_key(literal) {
            continue;
        }
        if new.len() > 1 {
            ambiguous_after += new.len();
        } else {
            after_only += 1;
            rows.push(Row {
                match_kind: "after_only",
                before: None,
                after: Some(new[0]),
            });
        }
    }
    // Non-identical ordinals/unmatched positions precede exact same ordinal rows.
    rows.sort_unstable_by_key(|row| {
        let at = row
            .before
            .or(row.after)
            .expect("comparison row has location");
        (
            row.match_kind == "same_ordinal",
            row.before.is_none(),
            at.chapter_ordinal,
            at.paragraph_ordinal,
        )
    });
    let count = rows.len();
    rows.truncate(MAX_ROWS_PER_SECTION);
    json!({
        "counts":{"same_ordinal":same,"different_ordinal":different,"before_only":before_only,"after_only":after_only,
        "ambiguous_before":ambiguous_before,"ambiguous_after":ambiguous_after,
        "unverified_before":before.unverified,"unverified_after":after.unverified},
        "displayed_truncated":count>rows.len(),"positions":rows
    })
}

pub(super) fn call(args: &Value) -> Result<Value, String> {
    if ["/before/encoding", "/after/encoding"]
        .iter()
        .any(|pointer| args.pointer(pointer).is_some_and(Value::is_null))
    {
        return Err("可选编码字段如提供，须为有效字符串。".into());
    }
    let request = Request::deserialize(args)
        .map_err(|_| "需明确指定两份原稿和它们独立的原始 BLAKE3，以及统一章节策略。")?;
    let markdown = |path: &str| {
        Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
            })
    };
    let policy = match request.heading_policy {
        "legacy" => HeadingPolicy::Legacy,
        "markdown-atx" if markdown(request.before.path) && markdown(request.after.path) => {
            HeadingPolicy::MarkdownAtxHierarchy
        }
        _ => return Err("章节策略无效；ATX 要求前后两份均为 Markdown。".into()),
    };
    let admit = |side: Snapshot<'_>| {
        super::chapter_source_review::decode_snapshot(side.path, side.source_blake3, side.encoding)
    };
    let (before, before_format, before_hash) = admit(request.before)?;
    let before_scan = scan(&before, policy)?;
    let (after, after_format, after_hash) = admit(request.after)?;
    let after_scan = scan(&after, policy)?;
    Ok(json!({
        "state":"review_only","comparison_basis":"exact_decoded_utf8_not_inferred_identity",
        "offset_unit":"decoded_utf8_bytes",
        "before":{"source_blake3":before_hash,"encoding":before_format.label,"had_bom":before_format.had_bom},
        "after":{"source_blake3":after_hash,"encoding":after_format.label,"had_bom":after_format.had_bom},
        "chapters":compare(before_scan.chapters,after_scan.chapters),
        "paragraphs":compare(before_scan.paragraphs,after_scan.paragraphs),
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

    fn scratch(tag: &str, contents: &[u8]) -> Scratch {
        let path =
            std::env::temp_dir().join(format!("abf_mcp_version_{}_{tag}.md", std::process::id()));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap()
            .write_all(contents)
            .unwrap();
        Scratch(path)
    }

    fn rpc(method: &str, params: Value) -> Value {
        let line = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
        serde_json::from_str::<Value>(&crate::handle_line(&line).unwrap()).unwrap()["result"]
            .clone()
    }

    #[test]
    fn manuscript_version_rpc_exposes_exact_positions_not_inferred_identity() {
        let registered = rpc("tools/list", json!({}));
        assert!(registered["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == TOOL));
        let first = "# 第一章 PRIVATE\r\n\r\n独有正文甲。\r\n\r\n重复正文。\r\n\r\n";
        let second = "# 第二章 PRIVATE\r\n\r\n独有正文乙。\r\n\r\n重复正文。\r\n\r\n";
        let old_end = "# 第三章 PRIVATE\r\n\r\n旧文本。\r\n";
        let new_end = "# 第三章 PRIVATE\r\n\r\n新文本。\r\n";
        let before_decoded = format!("{first}{second}{old_end}");
        let before_raw = format!("\u{feff}{before_decoded}");
        let after_decoded = format!("{second}{first}{new_end}");
        let before = scratch("before", before_raw.as_bytes());
        let after = scratch("after", after_decoded.as_bytes());
        let args = json!({
            "before":{"path":before.0,"source_blake3":content_fingerprint(before_raw.as_bytes())},
            "after":{"path":after.0,"source_blake3":content_fingerprint(after_decoded.as_bytes())},
            "heading_policy":"markdown-atx"
        });
        let invoke = |arguments| rpc("tools/call", json!({"name":TOOL,"arguments":arguments}));
        let result = invoke(args.clone());
        assert_eq!(result["isError"], false, "{result}");
        let payload = result["content"][0]["text"].as_str().unwrap();
        assert!(
            !payload.contains("PRIVATE")
                && !payload.contains("独有正文")
                && !payload.contains(".md")
        );
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["before"]["had_bom"], true);
        assert_eq!(data["after"]["had_bom"], false);
        for group in ["chapters", "paragraphs"] {
            assert_eq!(data[group]["counts"]["different_ordinal"], 2);
            assert_eq!(data[group]["counts"]["before_only"], 1);
            assert_eq!(data[group]["counts"]["after_only"], 1);
        }
        assert_eq!(data["paragraphs"]["counts"]["ambiguous_before"], 2);
        assert_eq!(data["paragraphs"]["counts"]["ambiguous_after"], 2);
        let row = &data["paragraphs"]["positions"][0];
        assert_eq!(row["match_kind"], "different_ordinal");
        assert_eq!(
            row["before"]["span"]["start"],
            before_decoded.find("独有正文甲").unwrap()
        );
        assert_eq!(
            row["after"]["span"]["start"],
            after_decoded.find("独有正文甲").unwrap()
        );
        for side in ["before", "after"] {
            let mut stale = args.clone();
            stale[side]["source_blake3"] = json!("0".repeat(64));
            let denied = invoke(stale);
            assert_eq!(denied["isError"], true);
            assert!(!denied.to_string().contains(".md"));
        }
        assert_eq!(fs::read(&before.0).unwrap(), before_raw.as_bytes());
        assert_eq!(fs::read(&after.0).unwrap(), after_decoded.as_bytes());
    }

    #[test]
    fn exact_inventory_counts_all_and_reserves_visible_space_for_differences() {
        let old = (1..=50).map(|n| format!("段落{n:02}")).collect::<Vec<_>>();
        let mut left = Inventory::default();
        let mut right = Inventory::default();
        for (i, value) in old.iter().enumerate() {
            let at = Location {
                chapter_ordinal: 1,
                paragraph_ordinal: Some(i + 1),
                span: Span::new(i, i + 1),
            };
            left.record(Some(value), at);
            right.record(Some(if i == 49 { "不同" } else { value.as_str() }), at);
        }
        let result = compare(left, right);
        assert_eq!(result["counts"]["same_ordinal"], 49);
        assert_eq!(result["counts"]["before_only"], 1);
        assert_eq!(result["counts"]["after_only"], 1);
        assert_eq!(result["displayed_truncated"], true);
        let rows = result["positions"].as_array().unwrap();
        assert_eq!(rows.len(), MAX_ROWS_PER_SECTION);
        assert_eq!(rows[0]["match_kind"], "before_only");
        assert_eq!(rows[1]["match_kind"], "after_only");
    }
}
