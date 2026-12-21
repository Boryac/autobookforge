//! Local authored quiz, glossary and branch links for a static Web book.

use std::fs;
use std::path::{Path, PathBuf};

use abf_export::{export_interactive_book, ChapterInteraction};
use abf_layout::LayoutSettings;
use serde_json::{json, Value};

use crate::authoring_io::{self as io, Result};

#[derive(clap::Subcommand)]
pub(crate) enum Action {
    /// 只读列出书稿章节 ID，供互动清单引用。
    Map { input: PathBuf },
    /// 从显式本地书稿和互动清单构建单文件 HTML。
    Build {
        input: PathBuf,
        #[arg(long)]
        interactions: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        language: Option<String>,
    },
}

pub(crate) fn run(args: Action) -> Result<()> {
    let path = match &args {
        Action::Map { input } | Action::Build { input, .. } => input,
    };
    let path = io::input(path)?;
    if fs::metadata(&path)?.len() > 32 * 1024 * 1024 {
        return Err("manuscript exceeds 32 MiB".into());
    }
    let book = abf_ingest::ingest(&path)?.book;
    match args {
        Action::Map { .. } => {
            let chapters: Vec<_> = book
                .chapters
                .iter()
                .map(|chapter| json!({"id":chapter.id,"title":chapter.title}))
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"schema_version":1,"chapters":chapters}))?
            );
        }
        Action::Build {
            interactions,
            out,
            language,
            ..
        } => {
            let out = io::out(&out, "html")?;
            let supplements = parse_supplements(&interactions)?;
            let lang = language
                .as_deref()
                .or(book.meta.language.as_deref())
                .unwrap_or("zh-CN");
            if lang.is_empty()
                || lang.len() > 64
                || !lang
                    .split('-')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
            {
                return Err("invalid language tag".into());
            }
            let result = export_interactive_book(
                &book,
                &supplements,
                &LayoutSettings::default(),
                lang,
                &out,
            )?;
            println!(
                "{}",
                json!({"schema_version":1,"html":result.path,"bytes":result.bytes,"interactions":supplements.len()})
            );
        }
    }
    Ok(())
}

fn parse_supplements(path: &Path) -> Result<Vec<ChapterInteraction>> {
    let path = io::input(path)?;
    let value: Value = serde_json::from_slice(&io::bounded(&path, 256 * 1024)?)?;
    io::object(&value, &["schema_version", "interactions"])?;
    if value["schema_version"].as_u64() != Some(1) {
        return Err("expected schema_version 1".into());
    }
    let items = value["interactions"]
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= 256)
        .ok_or("provide 1–256 chapter interactions")?;
    items
        .iter()
        .map(|item| {
            io::object(item, &["chapter_id", "interaction"])?;
            let content = &item["interaction"];
            match content["type"].as_str() {
                Some("quiz") => io::object(
                    content,
                    &["type", "prompt", "choices", "answer", "explanation"],
                )?,
                Some("glossary") => io::object(content, &["type", "term", "definition"])?,
                Some("branch") => {
                    io::object(content, &["type", "prompt", "choices"])?;
                    let choices = content["choices"]
                        .as_array()
                        .ok_or("branch choices must be an array")?;
                    for choice in choices {
                        io::object(choice, &["label", "target_chapter_id"])?;
                    }
                }
                _ => return Err("unknown interaction type".into()),
            }
            Ok(serde_json::from_value(item.clone())?)
        })
        .collect()
}
