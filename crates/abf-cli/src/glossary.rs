//! Explicit author-supplied glossary lookup. No manuscript edit or excerpt output.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use abf_bi::{build_entity_index, EntityDefinition, EntityIndexOptions, EntityKind};
use serde_json::{json, Value};

use crate::authoring_io as io;

const MAX_SOURCE: u64 = 2 * 1024 * 1024;
const MAX_DICTIONARY: u64 = 128 * 1024;
const MAX_MENTIONS: usize = 1000;
const MAX_WORK: usize = 24 * 1024 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Explicit local UTF-8 .md or .txt source.
    source: PathBuf,
    /// Explicit JSON dictionary. Omit to list stable chapter IDs only.
    #[arg(long)]
    dictionary: Option<PathBuf>,
}

fn read(path: &Path, cap: u64, role: &'static str) -> io::Result<(PathBuf, Vec<u8>)> {
    let selected = abf_pipeline::batch_release::check_local_selection(path)
        .map_err(|_| format!("{role} must be on a fixed local Windows drive"))?;
    let resolved =
        io::input(&selected).map_err(|_| format!("{role} must be an ordinary local file"))?;
    let bytes = io::bounded(&resolved, cap)
        .map_err(|_| format!("{role} unreadable or above the size limit"))?;
    Ok((resolved, bytes))
}

fn dictionary(bytes: &[u8], chapters: &BTreeSet<&str>) -> io::Result<Vec<EntityDefinition>> {
    let data: Value = serde_json::from_slice(bytes).map_err(|_| "invalid dictionary JSON")?;
    io::object(&data, &["schema_version", "terms"]).map_err(|_| "invalid dictionary fields")?;
    if data["schema_version"].as_u64() != Some(1) {
        return Err("expected glossary schema version 1".into());
    }
    let rows = data["terms"]
        .as_array()
        .filter(|rows| (1..=128).contains(&rows.len()))
        .ok_or("expected 1-128 glossary terms")?;
    let mut all = Vec::new();
    for row in rows {
        io::object(row, &["id", "preferred", "aliases", "chapter_ids"])
            .map_err(|_| "invalid glossary term fields")?;
        let id = text(&row["id"], 64)?;
        let preferred = text(&row["preferred"], 256)?;
        let aliases = list(&row["aliases"], 8, 256)?;
        let scope = list(&row["chapter_ids"], 128, 64)?;
        if aliases.iter().any(|a| a == preferred)
            || scope.iter().any(|id| !chapters.contains(id.as_str()))
        {
            return Err(
                "glossary entry contains a duplicate preferred form or unknown chapter".into(),
            );
        }
        all.push(EntityDefinition {
            id: id.into(),
            kind: EntityKind::Term,
            label: preferred.into(),
            aliases,
            chapter_ids: scope,
        });
    }
    Ok(all)
}
fn text(value: &Value, cap: usize) -> io::Result<&str> {
    value
        .as_str()
        .filter(|t| {
            !t.is_empty() && t.len() <= cap && *t == t.trim() && !t.chars().any(char::is_control)
        })
        .ok_or_else(|| "invalid bounded glossary string".into())
}
fn list(value: &Value, cap: usize, len: usize) -> io::Result<Vec<String>> {
    let all = value
        .as_array()
        .filter(|a| a.len() <= cap)
        .ok_or("invalid glossary list length")?;
    let mut used = BTreeSet::new();
    for v in all {
        if !used.insert(text(v, len)?) {
            return Err("duplicate entry in glossary list".into());
        }
    }
    Ok(used.into_iter().map(str::to_owned).collect())
}

pub(crate) fn run(args: Args) -> io::Result<()> {
    let (path, source) = read(&args.source, MAX_SOURCE, "source")?;
    if !path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["md", "txt"].iter().any(|ext| e.eq_ignore_ascii_case(ext)))
    {
        return Err("glossary expects a local UTF-8 Markdown or TXT source".into());
    }
    let text = std::str::from_utf8(&source).map_err(|_| "source is not UTF-8")?;
    if text.trim().is_empty() || text.contains('\0') || text.starts_with('\u{feff}') {
        return Err("source must be nonempty UTF-8 without BOM or NUL".into());
    }
    let (book, _) = abf_ingest::structure::reconstruct(text, "Glossary source");
    let ids: BTreeSet<_> = book.chapters.iter().map(|c| c.id.as_str()).collect();
    if ids.len() != book.chapters.len() || !(1..=4096).contains(&ids.len()) {
        return Err(
            "manuscript chapter identities are missing, ambiguous or above the limit".into(),
        );
    }
    let digest = abf_ir::content_fingerprint(&source);
    let chapters: Vec<_> = book
        .chapters
        .iter()
        .enumerate()
        .map(|(i, c)| json!({"chapter_id":c.id,"chapter_index":i}))
        .collect();
    let Some(d) = args.dictionary else {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"schema_version":1,"source_blake3":digest,"chapters":chapters})
            )?
        );
        return Ok(());
    };
    let (dp, raw) = read(&d, MAX_DICTIONARY, "dictionary")?;
    if path == dp {
        return Err("source and dictionary must be separate".into());
    }
    let definitions = dictionary(&raw, &ids)?;
    let forms: usize = definitions.iter().map(|d| 1 + d.aliases.len()).sum();
    if source.len().saturating_mul(forms) > MAX_WORK {
        return Err("glossary scan budget exceeded; narrow the source or dictionary".into());
    }
    let index = build_entity_index(
        &book,
        &EntityIndexOptions {
            definitions,
            max_mentions: MAX_MENTIONS,
        },
    )
    .map_err(|_| "invalid glossary IDs, preferred forms, aliases or chapter scopes")?;
    let lookups: BTreeMap<_, _> = index
        .entries
        .iter()
        .map(|e| (e.id.as_str(), e.label.as_str()))
        .collect();
    let matches:Vec<_>=index.mentions.iter().map(|r|{
        let form=if r.candidate_ids.len()!=1{"unresolved"}else if lookups[r.candidate_ids[0].as_str()]==r.surface{"preferred"}else{"alias"};
        json!({"form":form,"matched_dictionary_form":r.surface,"candidate_ids":r.candidate_ids,"anchor":r.anchor,
            "block_utf8":[r.start_byte,r.end_byte],"block_utf16":[r.start_utf16,r.end_utf16]})
    }).collect();
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"schema_version":1,"source_blake3":digest,"chapters":chapters,
        "coordinate_scope":"parsed_block_utf8_and_utf16; source_span_if_known_is_whole_block",
        "truncated":index.truncated,"matches":matches})
        )?
    );
    Ok(())
}
