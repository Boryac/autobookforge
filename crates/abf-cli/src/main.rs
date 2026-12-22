//! AutoBookForge Headless CLI（CI/CD 批量构建）。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use abf_export::ExportFormat;
use abf_pipeline::{build_from_bookfile, build_from_input_with_heading_options, BuildReport};
use abf_ingest::HeadingPolicy;

use abf_assets::museum::{CuratedIndex, MuseumProvider, StaticMuseumProvider};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use abf_assets::sources::{GenreCatalog, LicensePolicy};
use abf_visual::{render_book_artwork, style_sheet, ArtBrief};

use abf_a11y::{A11yInput, A11yReport, ConformanceLevel, EpubProbe};
use abf_plugins::{
    install, seed_market, PluginIndex, PluginLicensePolicy, PluginPackage, SandboxPolicy,
    ThirdPartyNotices, VersionReq,
};
use abf_skillreg::{validate_pack, CommunityIndex, ReviewChecklist, SkillPack, Submission};

#[derive(Parser)]
#[command(
    name = "abf",
    version,
    about = "AutoBookForge 无头构建 CLI（确定性、零 AI）"
)]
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
        /// Preserve Markdown ##/### inside # chapters; writes under out/markdown-atx-hierarchy.
        #[arg(long, value_enum, default_value = "legacy")]
        heading_policy: ConvertHeadingPolicy,
        /// Add linked ##/### entries to the EPUB contents; requires explicit Markdown ATX hierarchy.
        #[arg(long)]
        section_navigation: bool,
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
    /// 四层漏斗精校（默认 L1+L2），输出补丁与统一 diff
    Proofread {
        input: PathBuf,
        /// 逗号分隔层级：L1,L2,L3,L4
        #[arg(short, long, default_value = "L1,L2")]
        levels: String,
        /// 逗号分隔专有名词表
        #[arg(long)]
        terms: Option<String>,
        /// 将统一 diff 写入文件（缺省打印到标准输出）
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// 启用 L4 云端分级路由（需外部 LLM Provider）
        #[arg(long)]
        l4: bool,
    },
    /// 出版前体检（Diagnostic & Fix Bus），绿灯才签发
    Preflight {
        input: PathBuf,
        /// 商用语境（额外提示许可红线）
        #[arg(long)]
        commercial: bool,
    },
    /// 列出内置 Editorial Skills
    Skills,
    /// 执行技能：读取 LLM 返回的 JSON 并做 Schema + 幻觉防火墙校验
    RunSkill {
        name: String,
        /// 含 LLM 输出的 JSON 文件
        #[arg(short, long)]
        json: PathBuf,
    },
    /// 生成两段文本的统一 diff（审校台）
    Diff { original: PathBuf, revised: PathBuf },
    /// 插件市场：列出 / 检视 / 校验 / 种子市场
    Plugin {
        #[command(subcommand)]
        action: PluginCmd,
    },
    /// 社区 Editorial Skills 仓库：校验 / 索引 / 审核
    SkillsRepo {
        #[command(subcommand)]
        action: SkillsRepoCmd,
    },
    /// 无障碍合规报告（EPUB Accessibility 1.1 / EAA / WCAG 2.1）
    A11y {
        input: PathBuf,
        /// 样式预设（对比度取样）
        #[arg(short, long, default_value = "simple")]
        preset: String,
        /// 目标等级：A / AA / AAA
        #[arg(long, default_value = "AA")]
        level: String,
        /// 输出 Markdown 报告（缺省打印到标准输出）
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// CI 一键：Preflight 红门 + 构建 + 无障碍报告 + 出上架包
    Ci {
        #[arg(short, long)]
        bookfile: PathBuf,
        #[arg(short, long, default_value = "dist")]
        out: PathBuf,
    },
}

/// 插件市场子命令。
#[derive(Subcommand)]
enum PluginCmd {
    /// 打印种子市场索引（演示）
    Market,
    /// 列出索引中的插件
    List {
        #[arg(short, long)]
        index: Option<PathBuf>,
    },
    /// 检视一个插件包（.abfp）并输出审计报告
    Inspect { package: PathBuf },
    /// 校验一个插件包是否通过完整性 / 许可 / 沙箱闸门
    Verify { package: PathBuf },
    /// 从种子市场安装一个插件（演示三重闸门）
    Install { id: String },
}

/// 社区技能仓库子命令。
#[derive(Subcommand)]
enum SkillsRepoCmd {
    /// 校验一个技能包目录
    Validate { dir: PathBuf },
    /// 为技能包生成社区索引条目（打印 JSON）
    Index { dir: PathBuf },
    /// 走一遍提交 / 审核流程并打印清单
    Review { dir: PathBuf },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ConvertHeadingPolicy {
    Legacy,
    MarkdownAtxHierarchy,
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
            heading_policy,
            section_navigation,
        } => {
            let policy = match heading_policy {
                ConvertHeadingPolicy::Legacy => HeadingPolicy::Legacy,
                ConvertHeadingPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
            };
            if section_navigation && !formats.trim().eq_ignore_ascii_case("epub") {
                return Err("Section navigation requires --formats epub".into());
            }
            let r = build_from_input_with_heading_options(&input, &out, parse_formats(&formats), &preset, policy, section_navigation)?;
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
            println!(
                "开源资产  : {} 可用 / {} 被隔离（CC BY-NC 红线）",
                ok.len(),
                nc.len()
            );
            let prov = StaticMuseumProvider::new();
            println!(
                "博物馆CC0 : {} 条精选（provider={}）",
                prov.search("", 100).len(),
                prov.name()
            );
            let idx = CuratedIndex::curated();
            println!("精选索引  : {} 条全部 CC0", idx.all().len());
        }
        Cmd::Proofread {
            input,
            levels,
            terms,
            out,
            l4,
        } => {
            let text = std::fs::read_to_string(&input)?;
            let cfg = abf_proofread::ProofreadConfig {
                levels: abf_proofread::ProofreadConfig::parse_levels(&levels),
                terms: terms
                    .map(|t| {
                        t.split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                enable_l4: l4,
                ..Default::default()
            };
            let src = abf_ir::AuthorSource::new(text.clone());
            let mut report = abf_proofread::ProofreadEngine::run(&src, &cfg, None, None);
            println!("文件      : {}", input.display());
            println!("扫描字节  : {}", report.stats.scanned_bytes);
            println!("保护区字节: {}", report.stats.protected_bytes);
            println!("补丁总数  : {}", report.stats.total);
            let names = ["L1", "L2", "L3", "L4"];
            for (i, n) in names.iter().enumerate() {
                println!("  {n}        : {}", report.stats.by_level[i]);
            }
            for p in &report.patches {
                let preview: String = p.original.chars().take(16).collect();
                println!(
                    "  #{} [{}] {}{} :: {:?}",
                    p.id,
                    p.level.as_str(),
                    p.kind.as_str(),
                    if p.replacement.is_some() { "→" } else { "" },
                    p.reason
                );
                println!("      原文: {preview:?}");
            }
            // CLI 预览：全部采纳后展示最终 diff（交互式逐条审校在 Studio 审校台）。
            for p in report.patches.iter_mut() {
                p.status = abf_proofread::PatchStatus::Accepted;
            }
            let revised = report.apply(&src)?;
            let diff = abf_proofread::unified_diff(&text, &revised, 3);
            if let Some(path) = out {
                std::fs::write(&path, &diff)?;
                println!("diff 已写入: {}", path.display());
            } else if !diff.is_empty() {
                print!("{diff}");
            } else {
                println!("无差异（未产生改动）");
            }
        }
        Cmd::Preflight { input, commercial } => {
            let o = abf_ingest::ingest(&input)?;
            let opts = abf_preflight::PreflightOptions {
                commercial,
                ..Default::default()
            };
            let gate = abf_preflight::PreflightCenter::run(&o.book, &opts);
            println!("文件      : {}", input.display());
            for d in &gate.diagnostics {
                println!("[{}] {:<18} {}", d.severity.as_str(), d.code, d.message);
            }
            println!(
                "错误/警告/提示: {}/{}/{}",
                gate.summary.errors, gate.summary.warnings, gate.summary.infos
            );
            println!("可自动修复: {}", gate.summary.auto_fixable);
            for f in abf_preflight::FixBus::auto_applicable(&gate.diagnostics) {
                println!("  fix: {}（风险 {}）", f.action, f.risk);
            }
            if gate.ready {
                println!("签发门    : 绿灯（可签发）");
            } else {
                return Err("体检未通过：存在 error 级诊断，禁止签发".into());
            }
        }
        Cmd::Skills => {
            let engine = abf_skills::SkillEngine::with_builtins();
            println!("内置 Editorial Skills: {}", engine.skills().len());
            for s in engine.skills() {
                println!(
                    "- {:<22} domain={:<10} schema={:<18} requires={:?}",
                    s.manifest.name,
                    s.manifest.domain,
                    s.manifest.output_schema,
                    s.manifest.requires
                );
            }
        }
        Cmd::RunSkill { name, json } => {
            let payload = std::fs::read_to_string(&json)?;
            let engine = abf_skills::SkillEngine::with_builtins();
            match engine.apply(&name, &payload) {
                Ok(out) => println!("{}", serde_json::to_string_pretty(&out)?),
                Err(e) => return Err(format!("技能执行失败: {e}").into()),
            }
        }
        Cmd::Diff { original, revised } => {
            let a = std::fs::read_to_string(&original)?;
            let b = std::fs::read_to_string(&revised)?;
            let d = abf_proofread::unified_diff(&a, &b, 3);
            if d.is_empty() {
                println!("两文件无差异");
            } else {
                print!("{d}");
            }
        }
        Cmd::Plugin { action } => run_plugin(action)?,
        Cmd::SkillsRepo { action } => run_skills_repo(action)?,
        Cmd::A11y {
            input,
            preset,
            level,
            out,
        } => run_a11y(&input, &preset, &level, out)?,
        Cmd::Ci { bookfile, out } => run_ci(&bookfile, &out)?,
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

fn run_plugin(action: PluginCmd) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        PluginCmd::Market => {
            let (index, _pkgs) = seed_market();
            println!("{}", index.to_json()?);
        }
        PluginCmd::List { index } => {
            let idx = match index {
                Some(p) => PluginIndex::from_json(&std::fs::read_to_string(p)?)?,
                None => seed_market().0,
            };
            println!("插件数: {}", idx.plugins.len());
            for e in &idx.plugins {
                println!(
                    "- {} {} [{}] {} 权限: {}",
                    e.id,
                    e.version,
                    e.kind.as_str(),
                    e.license_spdx,
                    e.permissions.summary()
                );
            }
        }
        PluginCmd::Inspect { package } => {
            let pkg = PluginPackage::from_path(&package)?;
            let report = pkg.verify(&SandboxPolicy::marketplace());
            println!("{}", serde_json::to_string_pretty(&report)?);
            if !report.ok {
                return Err("插件包未通过审计".into());
            }
        }
        PluginCmd::Verify { package } => {
            let pkg = PluginPackage::from_path(&package)?;
            let report = pkg.verify(&SandboxPolicy::marketplace());
            if report.ok {
                println!(
                    "✔ 校验通过: {} {} (blake3 {})",
                    report.id, report.version, report.package_checksum
                );
            } else {
                println!("✘ 校验失败: {:?}", report.issues);
                return Err("插件包校验失败".into());
            }
        }
        PluginCmd::Install { id } => {
            let (index, packages) = seed_market();
            let pkg = packages
                .iter()
                .find(|p| p.manifest.id == id)
                .ok_or_else(|| format!("种子市场无插件: {id}"))?;
            let bytes = pkg.build()?;
            let installed = install(
                &index,
                &id,
                &VersionReq::Any,
                &bytes,
                &SandboxPolicy::marketplace(),
                &PluginLicensePolicy::commercial(),
            )?;
            println!(
                "✔ 已安装 {} {}（许可 {}，校验和 {}）",
                installed.manifest.id,
                installed.manifest.version,
                installed.license_spdx,
                installed.package_checksum
            );
        }
    }
    Ok(())
}

fn run_skills_repo(action: SkillsRepoCmd) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        SkillsRepoCmd::Validate { dir } => {
            let pack = SkillPack::from_dir(&dir)?;
            let v = validate_pack(&pack);
            println!("{}", serde_json::to_string_pretty(&v)?);
            if !v.ok {
                return Err("技能包校验失败".into());
            }
        }
        SkillsRepoCmd::Index { dir } => {
            let pack = SkillPack::from_dir(&dir)?;
            let v = validate_pack(&pack);
            if !v.ok {
                return Err(format!("技能包校验失败: {:?}", v.issues).into());
            }
            let mut idx = CommunityIndex::new();
            idx.add(CommunityIndex::entry_from_pack(&pack));
            println!("{}", idx.to_json()?);
        }
        SkillsRepoCmd::Review { dir } => {
            let pack = SkillPack::from_dir(&dir)?;
            let v = validate_pack(&pack);
            let checklist = ReviewChecklist::evaluate(&pack, &v);
            println!("审核清单: {:?}", checklist);
            if !checklist.all_pass() {
                return Err(format!("审核未通过，缺失: {:?}", checklist.failures()).into());
            }
            let mut sub = Submission::new(&pack);
            sub.submit("author")?;
            sub.start_review("reviewer")?;
            sub.approve("reviewer")?;
            sub.publish("publisher")?;
            println!(
                "提交 {} {} 已发布，状态={}，事件 {} 条",
                sub.pack_name,
                sub.version,
                sub.state.as_str(),
                sub.history.len()
            );
        }
    }
    Ok(())
}

fn run_a11y(
    input: &std::path::Path,
    preset: &str,
    level: &str,
    out: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    let o = abf_ingest::ingest(input)?;
    let title = o.book.meta.title.clone();
    let mut ai = A11yInput::new(o.book, preset).with_target(ConformanceLevel::parse(level));
    if input.extension().and_then(|e| e.to_str()) == Some("epub") {
        if let Ok(p) = EpubProbe::inspect(input) {
            ai = ai.with_epub(p);
        }
    }
    let report = A11yReport::build(&ai);
    let md = report.to_markdown(&title);
    match out {
        Some(p) => {
            std::fs::write(&p, &md)?;
            let json_path = p.with_extension("json");
            std::fs::write(&json_path, report.to_json()?)?;
            println!("无障碍报告: {} / {}", p.display(), json_path.display());
        }
        None => print!("{md}"),
    }
    println!(
        "符合性: {}（通过率 {}%，fail {}）",
        if report.conformant() { "符合" } else { "不符合" },
        report.score,
        report.summary.fail
    );
    if !report.conformant() {
        return Err("无障碍合规未通过（存在阻断项）".into());
    }
    Ok(())
}

fn preset_str(p: abf_project::StylePreset) -> &'static str {
    match p {
        abf_project::StylePreset::Simple => "simple",
        abf_project::StylePreset::Literary => "literary",
        abf_project::StylePreset::Business => "business",
        abf_project::StylePreset::Classic => "classic",
    }
}

fn release_member_name(path: &std::path::Path) -> std::io::Result<&str> {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| {
            !name.is_empty()
                && *name != "."
                && *name != ".."
                && !name.chars().any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
        })
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid release member filename: {}", path.display()),
            )
        })
}

fn write_release_zip(
    zip_path: &std::path::Path,
    bundle: &[(&str, &std::path::Path)],
) -> Result<(), Box<dyn std::error::Error>> {
    // Open every claimed input before creating the ZIP. A missing or unreadable
    // artifact must not silently produce a reduced package.
    let mut files = Vec::with_capacity(bundle.len());
    for &(name, path) in bundle {
        if !path.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("missing release member {name}: {}", path.display()),
            )
            .into());
        }
        files.push((name, std::fs::File::open(path)?));
    }

    let mut zw = zip::ZipWriter::new(std::fs::File::create(zip_path)?);
    let zopt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, mut file) in files {
        zw.start_file(name, zopt)?;
        std::io::copy(&mut file, &mut zw)?;
    }
    zw.finish()?;
    Ok(())
}

fn run_ci(bookfile: &std::path::Path, out: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let bf = abf_project::Bookfile::load(bookfile)?;
    let base_dir = bookfile.parent().unwrap_or_else(|| std::path::Path::new("."));

    // 组装 Book 以跑 Preflight 红门。
    let mut book = abf_ir::Book::new(abf_ir::BookMeta {
        title: bf.book.title.clone(),
        author: bf.book.author.clone(),
        language: bf.book.language.clone(),
    });
    for ch in &bf.chapters {
        let o = abf_ingest::ingest(base_dir.join(&ch.source))?;
        for c in o.book.chapters {
            book.push(c);
        }
    }

    let opts = abf_preflight::PreflightOptions {
        commercial: bf.visual.commercial,
        ..Default::default()
    };
    let gate = abf_preflight::PreflightCenter::run(&book, &opts);
    println!(
        "Preflight  : 错误/警告/提示 {}/{}/{}，签发门 {}",
        gate.summary.errors,
        gate.summary.warnings,
        gate.summary.infos,
        if gate.ready { "绿灯" } else { "红灯" }
    );
    if !gate.ready {
        return Err("Preflight 红门：存在 error 级诊断，禁止出包".into());
    }

    let report = abf_pipeline::build_from_bookfile(bookfile)?;
    print_report(&report);

    std::fs::create_dir_all(out)?;

    // 无障碍报告（若产出 EPUB 则探针核验）。
    let mut ai = A11yInput::new(book, preset_str(bf.style.preset));
    if let Some(epub) = &report.epub {
        if let Ok(p) = EpubProbe::inspect(epub) {
            ai = ai.with_epub(p);
        }
    }
    let a11y = A11yReport::build(&ai);
    let a11y_md = out.join("a11y-report.md");
    let a11y_json = out.join("a11y-report.json");
    std::fs::write(&a11y_md, a11y.to_markdown(&report.book_title))?;
    std::fs::write(&a11y_json, a11y.to_json()?)?;

    // NOTICE（第三方许可自动汇总）。
    let notices = ThirdPartyNotices::new();
    let notice = format!(
        "# Third-Party Notices\n\n本电子书由 AutoBookForge 生成（MIT License）。\n\n{}",
        notices.render()
    );
    let notice_path = out.join("NOTICE");
    std::fs::write(&notice_path, notice)?;

    // 清单。
    let epub_name = report.epub.as_deref().map(release_member_name).transpose()?;
    let pdf_name = report.pdf.as_deref().map(release_member_name).transpose()?;
    let manifest = serde_json::json!({
        "title": report.book_title.clone(),
        "chapters": report.chapters,
        "blocks": report.blocks,
        "fingerprint": a11y.fingerprint,
        "a11y_conformant": a11y.conformant(),
        "a11y_score": a11y.score,
        "preflight": {
            "errors": gate.summary.errors,
            "warnings": gate.summary.warnings,
            "infos": gate.summary.infos,
        },
        "artifact_path_scope": "archive-root",
        "epub": epub_name,
        "pdf": pdf_name,
    });
    let manifest_path = out.join("manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;

    // 出上架包（ZIP）。
    let safe = report
        .book_title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>();
    let zip_path = out.join(format!("{safe}.abf-release.zip"));
    let mut bundle: Vec<(&str, &std::path::Path)> = vec![
        ("manifest.json", &manifest_path),
        ("a11y-report.md", &a11y_md),
        ("a11y-report.json", &a11y_json),
        ("NOTICE", &notice_path),
    ];
    if let (Some(name), Some(path)) = (epub_name, report.epub.as_deref()) {
        bundle.push((name, path));
    }
    if let (Some(name), Some(path)) = (pdf_name, report.pdf.as_deref()) {
        bundle.push((name, path));
    }
    if let Some(cover) = report.cover.as_deref() {
        bundle.push(("cover.svg", cover));
    }
    write_release_zip(&zip_path, &bundle)?;

    println!("上架包    : {}", zip_path.display());
    println!("无障碍    : {}（通过率 {}%）", if a11y.conformant() { "符合" } else { "不符合" }, a11y.score);
    if !a11y.conformant() {
        return Err("无障碍合规未通过（存在阻断项）".into());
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

#[cfg(test)]
mod release_zip_tests {
    use super::{release_member_name, write_release_zip};
    use std::io::Read as _;
    use std::path::PathBuf;

    fn scratch(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "abf-release-{label}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn release_zip_packages_both_formats_under_the_manifest_names() {
        let dir = scratch("formats");
        let epub = dir.join("fixture.epub");
        let pdf = dir.join("fixture.pdf");
        let manifest = dir.join("manifest.json");
        let zip = dir.join("fixture.abf-release.zip");
        let epub_name = release_member_name(&epub).unwrap();
        let pdf_name = release_member_name(&pdf).unwrap();
        let declared = serde_json::json!({ "epub": epub_name, "pdf": pdf_name });
        std::fs::write(&epub, b"epub fixture bytes").unwrap();
        std::fs::write(&pdf, b"%PDF-test").unwrap();
        std::fs::write(&manifest, serde_json::to_vec(&declared).unwrap()).unwrap();

        write_release_zip(
            &zip,
            &[("manifest.json", &manifest), (epub_name, &epub), (pdf_name, &pdf)],
        )
        .unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        assert_eq!(archive.len(), 3);
        let packed: serde_json::Value =
            serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
        assert_eq!(packed, declared);
        for (format, bytes) in [
            ("epub", b"epub fixture bytes".as_slice()),
            ("pdf", b"%PDF-test".as_slice()),
        ] {
            let member = packed[format].as_str().unwrap();
            let mut actual = Vec::new();
            archive.by_name(member).unwrap().read_to_end(&mut actual).unwrap();
            assert_eq!(actual.as_slice(), bytes);
        }
        drop(archive);

        for path in [epub, pdf, manifest, zip] {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn claimed_missing_pdf_leaves_no_zip() {
        let dir = scratch("missing");
        let epub = dir.join("fixture.epub");
        let missing = dir.join("missing.pdf");
        let zip = dir.join("fixture.abf-release.zip");
        std::fs::write(&epub, b"epub fixture bytes").unwrap();
        let failure =
            write_release_zip(&zip, &[("fixture.epub", &epub), ("missing.pdf", &missing)])
                .unwrap_err();
        assert!(failure.to_string().contains("missing.pdf"));
        assert!(!zip.exists());

        std::fs::remove_file(epub).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
