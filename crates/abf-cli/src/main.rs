//! AutoBookForge Headless CLI（CI/CD 批量构建）。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use abf_export::ExportFormat;
use abf_pipeline::{build_from_bookfile, build_from_input, BuildReport};

use abf_assets::museum::{CuratedIndex, MuseumProvider, StaticMuseumProvider};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use abf_assets::sources::{GenreCatalog, LicensePolicy};
use abf_visual::{render_book_artwork, style_sheet, ArtBrief};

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
    /// 生成全套视觉外壳资产（封面之外：卷首 / 章头 / 分隔 / 尾花）
    Visual {
        /// 从 Bookfile.toml 读取书名 / 题材 / 章节数
        #[arg(short, long)]
        bookfile: Option<PathBuf>,
        /// 书名（无 Bookfile 时使用）
        #[arg(long)]
        title: Option<String>,
        #[arg(short, long, default_value = "output")]
        out: PathBuf,
        /// 成本档位：L0 / L1 / L2
        #[arg(long, default_value = "L0")]
        tier: String,
        /// 题材提示：仙侠 / 言情 / 悬疑 / 诗词 / 商务
        #[arg(long)]
        genre: Option<String>,
        /// 配色索引（0..=5）
        #[arg(long, default_value_t = 0)]
        palette: usize,
        /// 章节数（无 Bookfile 时用于规划章头图数量）
        #[arg(long, default_value_t = 1)]
        chapters: usize,
    },
    /// 检视资产源与三级成本路由
    Assets {
        #[arg(long, default_value = "L0")]
        tier: String,
        #[arg(long, default_value_t = 1)]
        chapters: usize,
        #[arg(long)]
        commercial: bool,
    },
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
    if !r.artworks.is_empty() {
        let dir = r.artworks[0]
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        println!("视觉资产  : {} 个 -> {dir}", r.artworks.len());
    }
    println!(
        "成本档位  : {}（估算 {} 微单位）",
        r.cost_tier, r.estimated_cost_micros
    );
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
        Cmd::Visual {
            bookfile,
            title,
            out,
            tier,
            genre,
            palette,
            chapters,
        } => {
            let mut book_title = title.unwrap_or_else(|| "未命名".into());
            let mut chapter_count = chapters.max(1);
            let mut genre_hint = genre;
            if let Some(bf_path) = bookfile {
                let bf = abf_project::Bookfile::load(&bf_path)?;
                book_title = bf.book.title.clone();
                chapter_count = bf.chapters.len().max(1);
                if genre_hint.is_none() {
                    genre_hint = bf.visual.art_direction.clone();
                }
            }
            let brief = ArtBrief {
                title: book_title.clone(),
                author: None,
                genre: genre_hint.clone(),
                palette_index: palette,
            };
            let sheet = style_sheet(&brief);
            let titles: Vec<String> = (1..=chapter_count).map(|i| format!("第{i}章")).collect();
            let art = render_book_artwork(&sheet, None, None, &titles);
            std::fs::create_dir_all(&out)?;
            let vo = out.join("volume-opening.svg");
            std::fs::write(&vo, &art.volume_opening)?;
            println!("书名      : {book_title}");
            println!("美术指导  : {} / 母题 {:?}", sheet.name, sheet.motif);
            println!("卷首      : {}", vo.display());
            for (i, svg) in art.banners.iter().enumerate() {
                let p = out.join(format!("banner-{i:03}.svg"));
                std::fs::write(&p, svg)?;
                println!("章头 {i:<3} : {}", p.display());
            }
            for (i, svg) in art.dividers.iter().enumerate() {
                let p = out.join(format!("divider-{i}.svg"));
                std::fs::write(&p, svg)?;
                println!("分隔 {i:<3} : {}", p.display());
            }
            for (i, svg) in art.endpieces.iter().enumerate() {
                let p = out.join(format!("endpiece-{i}.svg"));
                std::fs::write(&p, svg)?;
                println!("尾花 {i:<3} : {}", p.display());
            }
            let tier_v = CostTier::parse(&tier).unwrap_or(CostTier::L0);
            let route = route_plan(&RouteRequest::new(tier_v, chapter_count));
            println!(
                "成本档位  : {}（估算 {} 微单位）",
                route.tier.as_str(),
                route.total_cost_micros
            );
        }
        Cmd::Assets {
            tier,
            chapters,
            commercial,
        } => {
            let tier_v = CostTier::parse(&tier).unwrap_or(CostTier::L0);
            let req = RouteRequest {
                tier: tier_v,
                chapter_count: chapters.max(1),
                commercial,
                allow_noncommercial: false,
            };
            let route = route_plan(&req);
            println!("路由说明  : {}", route.notes);
            println!(
                "槽位规划  : {} 个（总成本 {} 微单位）",
                route.len(),
                route.total_cost_micros
            );
            for p in &route.plans {
                println!(
                    "  - {:<14} {:?} ({} µ)",
                    p.slot.label(),
                    p.mode,
                    p.est_cost_micros
                );
            }
            let cat = GenreCatalog::curated();
            let policy = LicensePolicy {
                allow_noncommercial: !commercial,
                require_attribution: true,
            };
            let (ok, nc) = policy.partition(cat.all());
            println!("开源资产  : {} 可用 / {} 被隔离（CC BY-NC 红线）", ok.len(), nc.len());
            let prov = StaticMuseumProvider::new();
            println!(
                "博物馆CC0 : {} 条精选（provider={}）",
                prov.search("", 100).len(),
                prov.name()
            );
            let idx = CuratedIndex::curated();
            println!("精选索引  : {} 条全部 CC0", idx.all().len());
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
