//! Local workspace/series catalog, effective book configuration, and explicit build.

use std::path::PathBuf;

use abf_project::Workspace;
use serde_json::json;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 本地 Workspace.toml 路径。
    catalog: PathBuf,
    /// 指定单书 ID，输出继承解析后的有效配置；不写入原 Bookfile。
    #[arg(long)]
    book: Option<String>,
    /// 显式构建继承配置，写到与单书构建隔离的目录。
    #[arg(long, requires = "book")]
    build: bool,
    /// Preflight only the exact series membership using effective configurations.
    #[arg(long, conflicts_with_all = ["book", "build"])]
    series: Option<String>,
    /// Build the selected series to a new local directory outside the workspace.
    #[arg(long, requires = "series", value_name = "NEW_DIRECTORY")]
    series_out: Option<PathBuf>,
    /// Inspect effective configuration and its origins without opening any manuscripts.
    #[arg(long, requires = "series", conflicts_with = "series_out")]
    show_origins: bool,
}

pub(crate) fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(id) = args.series.as_deref() {
        if args.show_origins {
            let report = abf_pipeline::batch_release::inspect_workspace_series(&args.catalog, id)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        let prepared = abf_pipeline::batch_release::prepare_workspace_series(&args.catalog, id)?;
        let plan = serde_json::to_value(prepared.members().collect::<Vec<_>>())?;
        let ready = prepared.ready();
        let name = prepared.name().to_owned();
        let value = if let Some(destination) = args.series_out.as_deref() {
            let artifacts = prepared.build(destination)?;
            json!({
                "schema_version": 1, "operation": "series_build",
                "series": id, "series_name": name, "publication_approved": false,
                "members": plan, "artifacts": artifacts,
            })
        } else {
            json!({
                "schema_version": 1, "operation": "series_preflight",
                "series": id, "series_name": name,
                "ready": ready, "read_only": true, "publication_approved": false,
                "members": plan,
            })
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        if !ready {
            return Err("one or more selected members failed content preflight".into());
        }
        return Ok(());
    }
    if args.build {
        let id = args.book.as_deref().ok_or("--build requires --book")?;
        let built = abf_pipeline::build_from_workspace(&args.catalog, id)?;
        let report = json!({
            "schema_version": 1,
            "id": id,
            "title": built.book_title,
            "chapters": built.chapters,
            "epub": built.epub,
            "pdf": built.pdf,
            "cache_hit": built.cache_hit,
        });
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    let workspace = Workspace::load(&args.catalog)?;
    let value = match args.book {
        Some(id) => {
            let effective = workspace.resolve_book(&id)?;
            json!({
                "schema_version": 1,
                "id": id,
                "bookfile_path": effective.bookfile_path,
                "effective_bookfile": effective.bookfile,
            })
        }
        None => {
            // The catalog view intentionally does not open member Bookfiles.
            let books: Vec<_> = workspace
                .books()
                .iter()
                .map(|book| {
                    json!({
                        "id": book.id, "bookfile": book.bookfile, "series": book.series,
                    })
                })
                .collect();
            let series: Vec<_> = workspace
                .series()
                .iter()
                .map(|(id, series)| {
                    json!({
                        "id": id, "name": series.name,
                    })
                })
                .collect();
            json!({"schema_version": 1, "books": books, "series": series})
        }
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}
