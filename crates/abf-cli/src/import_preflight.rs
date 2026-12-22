//! Read-only report on the normalized local input, with an optional no-clobber
//! JSON handoff. The report is not a Studio draft or full EPUB round trip.

use abf_ingest::SourceKind;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use crate::authoring_io::{self as io, Result};

const MAX_SOURCE: u64 = 32 * 1024 * 1024;
const MAX_REPORT: usize = 16 * 1024 * 1024;
const MAX_CANONICAL_CHAPTERS: usize = 64;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Add bounded read-only numeric note checks matching the canonical EPUB renderer.
    #[arg(long)]
    canonical_note_review: bool,
    /// 已有的本地 EPUB、Markdown 或 TXT。
    input: PathBuf,
    /// 可选的全新 JSON 审阅计划；不生成或改写书稿。
    #[arg(long)]
    out: Option<PathBuf>,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let source = io::input(&args.input)?;
    let target = args
        .out
        .as_deref()
        .map(|path| io::out(path, "json"))
        .transpose()?;
    let bytes = io::bounded(&source, MAX_SOURCE)?;
    let fingerprint = abf_ir::content_fingerprint(&bytes);
    let length = bytes.len();
    drop(bytes);
    let imported = abf_ingest::ingest(&source)?;
    let check = io::bounded(&source, MAX_SOURCE)?;
    if abf_ir::content_fingerprint(&check) != fingerprint {
        return Err("source changed during preflight; retry without editing it".into());
    }
    let kind = match imported.source {
        SourceKind::Epub => "epub",
        SourceKind::Markdown => "markdown",
        SourceKind::Txt => "txt",
    };
    let mut chapters = Vec::new();
    for (index, chapter) in imported.book.chapters.iter().enumerate() {
        let notes = notes(chapter);
        let mut row = json!({
            "id":chapter.id,"title":chapter.title,"content_blocks":chapter.blocks.len(),
            "normalized_note_markers":notes,
        });
        if args.canonical_note_review {
            row["canonical_note_review"] = if index < MAX_CANONICAL_CHAPTERS {
                serde_json::to_value(abf_export::inspect_chapter_note_links(
                    chapter, &abf_layout::LayoutSettings::default(),
                ))?
            } else {
                json!({"coverage_limited":true,"status":"chapter_review_limit"})
            };
        }
        chapters.push(row);
    }
    let issues: Vec<Value> = if imported.source == SourceKind::Epub {
        vec![
            json!({"code":"epub_not_full_fidelity","severity":"review","detail":
            "Review normalized metadata, text, and linked notes. Original images, layout, styles, and unsupported note structures are not preserved by this handoff."}),
        ]
    } else {
        Vec::new()
    };
    let report = json!({
        "schema_version":1,"kind":"import_preflight","status":"review_required",
        "source":{"path":source,"kind":kind,"bytes":length,"fingerprint_blake3":fingerprint},
        "encoding":imported.encoding.map(|g|json!({"label":g.label,"confidence":g.confidence,"had_bom":g.had_bom})),
        "metadata":imported.book.meta,"chapters":chapters,"issues":issues,
        "handoff":{"open_original_in_studio":true,"report_is_studio_draft":false,"manuscript_modified":false},
    });
    let json = serde_json::to_string_pretty(&report)?;
    if json.len() > MAX_REPORT {
        return Err("import report exceeds size limit".into());
    }
    if let Some(out) = target {
        let mut file = File::create_new(out)?;
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
    }
    println!("{json}");
    Ok(())
}

fn notes(chapter: &abf_ir::Chapter) -> Value {
    let mut definitions = BTreeSet::new();
    let mut referenced = BTreeSet::new();
    let mut reference_count = 0usize;
    for block in &chapter.blocks {
        let text = block.text.trim();
        for (start, _) in text.match_indices("[^") {
            let tail = &text[start + 2..];
            let count = tail
                .bytes()
                .take(11)
                .take_while(|b| b.is_ascii_digit())
                .count();
            if count == 0 || count > 10 {
                continue;
            }
            let Some(rest) = tail[count..].strip_prefix(']') else {
                continue;
            };
            let Some(number) = tail[..count].parse::<u32>().ok().filter(|n| *n > 0) else {
                continue;
            };
            if start == 0 && rest.starts_with([':', '：']) {
                definitions.insert(number);
            } else {
                reference_count += 1;
                referenced.insert(number);
            }
        }
    }
    json!({
        "definition_ids":definitions,
        "reference_count":reference_count,
        "unresolved_reference_ids":referenced.difference(&definitions).collect::<Vec<_>>(),
        "orphan_definition_ids":definitions.difference(&referenced).collect::<Vec<_>>()
    })
}
