//! AutoBookForge Headless CLI（CI/CD 批量构建）。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use abf_export::ExportFormat;
use abf_pipeline::{build_from_bookfile, build_from_input, BuildReport};

#[derive(Parser)]
#[command(name = "abf", version, about = "AutoBookForge 无头构建 CLI（确定性、零 AI）")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 从 Bookfile.toml 构建
    Build {
        #[arg(short, long)]
        bookfile: PathBuf,
    },
    /// 单文件转换（TXT / MD / EPUB）
    Convert {
        input: PathBuf,
        #[arg(short, long, default_value = "output")]
        out: PathBuf,
        #[arg(short, long, default_value = "simple")]
        preset: String,
        /// 逗号分隔：epub,pdf
        #[arg(short, long, default_value = "epub")]
        formats: String,
    },
    /// 查看摄取信息
    Info { input: PathBuf },
    /// 清理产物与缓存
    Clean {
        #[arg(short, long, default_value = "output")]
        out: PathBuf,
    },
}

fn parse_formats(s: &str) -> Vec<ExportFormat> {
    s.split(',')
        .map(|x| {
            if x.trim().eq_ignore_ascii_case("pdf") {
                ExportFormat::Pdf
            } else {
                ExportFormat::Epub
            }
        })
        .collect()
}

fn print_report(r: &BuildReport) {
    println!("书名      : {}", r.book_title);
    println!("章节/块数 : {} 章 / {} 块", r.chapters, r.blocks);
    println!("摄取来源  : {} 个", r.chapters_ingested);
    if let Some(enc) = &r.source_encoding {
        println!("源编码    : {enc}");
    }
    println!(
        "缓存      : {}",
        if r.cache_hit {
            "命中（跳过重编）".to_string()
        } else {
            format!("未命中（变更 {} 章）", r.changed_chapters)
        }
    );
    if let Some(p) = &r.cover {
        println!("封面      : {}", p.display());
    }
    if let Some(p) = &r.epub {
        println!("EPUB      : {}", p.display());
    }
    if let Some(p) = &r.pdf {
        println!("PDF       : {}", p.display());
    }
    println!("耗时      : {} ms", r.elapsed_ms);
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Build { bookfile } => {
            let r = build_from_bookfile(&bookfile)?;
            print_report(&r);
        }
        Cmd::Convert {
            input,
            out,
            preset,
            formats,
        } => {
            let r = build_from_input(&input, &out, parse_formats(&formats), &preset)?;
            print_report(&r);
        }
        Cmd::Info { input } => {
            let o = abf_ingest::ingest(&input)?;
            println!("文件      : {}", input.display());
            println!("类型      : {:?}", o.source);
            if let Some(enc) = &o.encoding {
                println!("编码      : {}（置信 {:.2}）", enc.label, enc.confidence);
            }
            println!("书名      : {}", o.book.meta.title);
            println!("章节      : {}", o.book.chapters.len());
            println!("块数      : {}", o.book.total_blocks());
            println!("字数(字符): {}", o.book.word_count());
        }
        Cmd::Clean { out } => {
            if out.exists() {
                std::fs::remove_dir_all(&out)?;
                println!("已清理 {}", out.display());
            } else {
                println!("目录不存在：{}", out.display());
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("错误: {e}");
            ExitCode::FAILURE
        }
    }
}
