//! Explicit local Typst PDF with one book-endnotes section.
use std::fs;
use std::path::{Path, PathBuf};

use abf_export::{AnnotationPlacement, PdfExporter};
use abf_layout::{DesignTokens, LayoutSettings};
use serde_json::json;

use crate::authoring_io::{self as io, Result};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Existing local Markdown or plain-text manuscript.
    input: PathBuf,
    /// New PDF file; book endnotes mode requires Typst.
    #[arg(long)]
    out: PathBuf,
}

pub(crate) fn run(args: Args) -> Result<()> {
    let source = io::input(&args.input)?;
    if !source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["md", "markdown", "txt", "text"]
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
    {
        return Err("pdf-endnotes expects a local Markdown or TXT manuscript".into());
    }
    let out = io::out(&args.out, "pdf")?;
    let bytes = io::bounded(&source, 8 * 1024 * 1024)?;
    let (text, _) = abf_ingest::decode(&bytes);
    if text.trim().is_empty() {
        return Err("the manuscript is empty".into());
    }
    let title = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("invalid title filename")?;
    let (book, _) = abf_ingest::structure::reconstruct(&text, title);
    let exporter = PdfExporter::new(
        DesignTokens::default_simple(),
        "",
        "abf",
        LayoutSettings::default(),
        "zh-CN",
    );
    let scratch = Stage::new(out.parent().ok_or("missing PDF parent")?)?;
    let pdf = scratch.artifact();
    let receipt =
        exporter.export_with_annotations(&book, &pdf, AnnotationPlacement::BookEndnotes)?;
    fs::hard_link(&pdf, &out)?;
    println!(
        "{}",
        json!({
            "schema_version":1, "pdf":out, "engine":receipt.engine,
            "placement":"book_endnotes", "bytes":receipt.bytes
        })
    );
    Ok(())
}

struct Stage(PathBuf);

impl Stage {
    fn new(parent: &Path) -> Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let folder = parent.join(format!(
                ".abf-endnotes-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err("cannot reserve the scratch directory".into())
    }

    fn artifact(&self) -> PathBuf {
        self.0.join("proof.pdf")
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.artifact());
        let _ = fs::remove_dir(&self.0);
    }
}
