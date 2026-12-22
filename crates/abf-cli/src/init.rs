//! Create-only project scaffolding command.

use std::path::PathBuf;

use abf_project::scaffold::{create_starter, StarterCategory, StarterError, StarterRequest};

#[derive(Clone, Copy, clap::ValueEnum)]
enum CategoryArg {
    Novel,
    Textbook,
    Academic,
    Children,
    Poetry,
    Script,
}

#[derive(clap::Args)]
pub(crate) struct Args {
    /// 新工程目录（必须尚不存在，父目录必须已存在）。
    directory: PathBuf,
    /// 出版品类。
    #[arg(long, value_enum)]
    category: CategoryArg,
    #[arg(long)]
    title: String,
    #[arg(long)]
    author: Option<String>,
    #[arg(long)]
    language: Option<String>,
}

pub(crate) fn run(args: Args) -> Result<(), StarterError> {
    let category = match args.category {
        CategoryArg::Novel => StarterCategory::Novel,
        CategoryArg::Textbook => StarterCategory::Textbook,
        CategoryArg::Academic => StarterCategory::Academic,
        CategoryArg::Children => StarterCategory::Children,
        CategoryArg::Poetry => StarterCategory::Poetry,
        CategoryArg::Script => StarterCategory::Script,
    };
    let result = create_starter(
        &args.directory,
        &StarterRequest {
            title: args.title,
            author: args.author,
            language: args.language,
            category,
        },
    )?;
    println!(
        "已创建 {}；含 {} 个起始章节。",
        result.bookfile_path.display(),
        result.chapter_paths.len()
    );
    Ok(())
}
