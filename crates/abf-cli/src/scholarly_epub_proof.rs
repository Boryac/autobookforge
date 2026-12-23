use std::{fs, path::PathBuf};

use abf_export::EpubExporter;
use abf_ingest::{
    encoding::decode_strict, structure::reconstruct_with_heading_policy, HeadingPolicy,
};
use abf_ir::{content_fingerprint, BookMeta};
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};
use serde_json::json;

use crate::authoring_io::{self as io, Result};

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    input: PathBuf,
    /// 原始稿件文件的 BLAKE3 摘要，包含 BOM 和换行符。
    #[arg(long)]
    source_blake3: String,
    /// 新建的 EPUB 校样路径。
    #[arg(long)]
    out: PathBuf,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let out = io::out(&args.out, "epub")?;
    let source = io::input(&args.input)?;
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let policy = match ext.to_ascii_lowercase().as_str() {
        "md" | "markdown" => HeadingPolicy::MarkdownAtxHierarchy,
        "txt" | "text" => HeadingPolicy::Legacy,
        _ => return Err("expected a Markdown or TXT manuscript".into()),
    };
    let bytes = io::bounded(&source, 8 * 1024 * 1024)?;
    let digest = content_fingerprint(&bytes);
    if !digest.eq_ignore_ascii_case(&args.source_blake3) {
        return Err("manuscript BLAKE3 mismatch".into());
    }
    let (text, _) = decode_strict(&bytes, None)?;
    if text.trim().is_empty() {
        return Err("the manuscript is empty".into());
    }
    let title = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid manuscript filename")?;
    let meta = BookMeta {
        title: title.into(),
        ..Default::default()
    };
    let (book, _) = reconstruct_with_heading_policy(&text, meta, policy)?;
    let settings = LayoutSettings::default();
    let style = StyleCompiler
        .compile(&DesignTokens::default_simple(), &settings)
        .map_err(|errors| format!("cannot compile default styles: {errors:?}"))?;
    let exporter = EpubExporter::new(style.css, style.body_class, settings, "zh-CN");
    let stage = io::EpubStage::new(out.parent().ok_or("missing EPUB parent")?)?;
    let report = exporter.export_scholarly(&book, None, &stage.path())?;
    fs::hard_link(stage.path(), out)?;
    println!(
        "{}",
        json!({
            "source_fingerprint_blake3": digest,
            "chapters": book.chapters.len(),
            "bytes": report.bytes,
        })
    );
    Ok(())
}
