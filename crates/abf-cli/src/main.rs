//! AutoBookForge Headless CLI（CI/CD 批量构建）。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use abf_export::{
    accessibility_report, check_channel, render_a11y_markdown, render_review_package, summarize_channel,
    Channel, ExportFormat, IssueSeverity, ReviewNote,
};
use abf_layout::{Category, DesignTokens, TemplateDef, TemplateFamily};
use abf_pipeline::{build_from_bookfile, build_from_input, BuildReport};

use abf_assets::museum::{CuratedIndex, MuseumProvider, StaticMuseumProvider};
use abf_assets::routing::{plan as route_plan, CostTier, RouteRequest};
use abf_assets::sources::{GenreCatalog, LicensePolicy};
use abf_visual::{render_book_artwork, style_sheet, ArtBrief};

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
        /// 内容品类（叠加品类模板包）：novel / textbook / poetry / academic / children
        #[arg(short = 'c', long, default_value = "novel")]
        category: String,
        /// 精排模板 id（40 套内置模板之一，优先于品类；`abf templates` 查看列表）
        #[arg(short = 't', long)]
        template: Option<String>,
        /// 发行渠道预设：kdp / apple-books / wechat-read / jd-read / dangdang / publisher
        #[arg(long)]
        channel: Option<String>,
        /// 试读样章：仅导出前 N 章并追加试读尾页
        #[arg(long)]
        sample: Option<usize>,
        /// BibTeX 文献库文件：替换正文 `[@key]` 引用并生成参考文献章
        #[arg(long)]
        bib: Option<PathBuf>,
    },
    /// 列出内置发行渠道预设（Channel Profiles）
    Channels,
    /// 按渠道规则检查书稿元数据（导出前预检）
    ChannelCheck {
        input: PathBuf,
        #[arg(long)]
        channel: String,
    },
    /// 生成无障碍合规报告（EAA / WCAG 2.1），输出 Markdown
    A11y {
        input: PathBuf,
        #[arg(short, long, default_value = "classic")]
        preset: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 生成审阅交付包（自包含 HTML，含精校批注对比）
    Review {
        input: PathBuf,
        #[arg(short, long, default_value = "L1,L2")]
        levels: String,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// 查看输出目录的导出历史与快照
    History { out: PathBuf },
    /// 回滚到指定快照（恢复该次导出的产物）
    Rollback { out: PathBuf, snapshot: String },
    /// 书稿体检 BI 报告（章节节奏 / 可读性 / 对白占比 / 重复段 / 结构建议）
    Bi {
        input: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 解析 BibTeX 文献库并列出格式化后的参考文献
    Bib { file: PathBuf },
    /// 生成宣发物料五件套（电商主图 / 详情长图 / 社媒分享 / 有声书方图 / Banner）
    Promo {
        #[arg(short, long)]
        bookfile: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        genre: Option<String>,
        #[arg(short, long, default_value = "promo")]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        palette: usize,
    },
    /// 批量构建：传入 Bookfile 路径或包含 Bookfile.toml 的目录（递归一层）
    Batch {
        inputs: Vec<PathBuf>,
    },
    /// 阅读器兼容性矩阵（版式特性 × 主流阅读器）
    Compat {
        input: PathBuf,
        /// 版式竖排（也可用 --template 指定竖排模板）
        #[arg(long)]
        vertical: bool,
        /// 精排模板 id（影响竖排 / 多栏 / 字体判定）
        #[arg(short = 't', long)]
        template: Option<String>,
    },
    /// 列出内置精排模板（40 套，按家族分组）与品类模板包
    Templates {
        /// 仅列出指定家族：classic / academic / genre / practical
        #[arg(short, long)]
        family: Option<String>,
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
        /// 逗号分隔受保护区类别：poetry,code,ascii_table
        #[arg(long)]
        protect: Option<String>,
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
        /// 一键自动执行全部低风险修复，修复后重新体检判定签发
        #[arg(long)]
        fix: bool,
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

fn parse_category(s: &str) -> Result<Category, Box<dyn std::error::Error>> {
    let known: Vec<&str> = Category::ALL.iter().map(|c| c.id()).collect();
    Category::parse(s).ok_or_else(|| format!("未知品类: {s}（可选 {}）", known.join(" / ")).into())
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
            category,
            template,
            channel,
            sample,
            bib,
        } => {
            let category = parse_category(&category)?;
            let template = match &template {
                Some(t) => {
                    if TemplateDef::parse(t).is_none() {
                        return Err(format!("未知模板: {t}（可用 `abf templates` 查看内置模板）").into());
                    }
                    Some(t.as_str())
                }
                None => None,
            };
            let channel = match &channel {
                Some(c) => Some(
                    Channel::parse(c)
                        .ok_or_else(|| format!("未知渠道: {c}（可用 `abf channels` 查看内置渠道）"))?,
                ),
                None => None,
            };
            if let Some(ch) = channel {
                let ingested = abf_ingest::ingest(&input)?;
                let issues = check_channel(&ingested.book, ch);
                let (errors, warns, _infos) = summarize_channel(&issues);
                println!(
                    "渠道检查  : {}（{} 错误 / {} 警告）",
                    ch.name().0,
                    errors,
                    warns
                );
                for i in issues.iter().filter(|i| i.severity != IssueSeverity::Info) {
                    println!("  - {:?}: {}", i.severity, i.message);
                }
                if errors > 0 {
                    return Err(format!("{} 渠道元数据检查未通过（{} 项错误）", ch.name().0, errors).into());
                }
            }
            let citations = match &bib {
                Some(path) => {
                    let src = std::fs::read_to_string(path)?;
                    let entries = abf_layout::parse_bibtex(&src);
                    println!("文献库    : {} 条（{}）", entries.len(), path.display());
                    entries
                }
                None => Vec::new(),
            };
            let r = build_from_input(
                &input,
                &out,
                parse_formats(&formats),
                &preset,
                category,
                template,
                channel,
                sample,
                citations,
            )?;
            print_report(&r);
        }
        Cmd::Channels => {
            println!("内置发行渠道预设: {} 个", Channel::ALL.len());
            for c in Channel::ALL {
                let (zh, en) = c.name();
                let (blurb_zh, _) = c.blurb();
                println!(
                    "- {:<12} {} / {}  格式={:?}  必填={:?}",
                    c.id(),
                    zh,
                    en,
                    c.formats(),
                    c.required_fields()
                );
                println!("    {blurb_zh}");
            }
        }
        Cmd::ChannelCheck { input, channel } => {
            let ch = Channel::parse(&channel)
                .ok_or_else(|| format!("未知渠道: {channel}（可用 `abf channels` 查看内置渠道）"))?;
            let ingested = abf_ingest::ingest(&input)?;
            let issues = check_channel(&ingested.book, ch);
            let (errors, warns, infos) = summarize_channel(&issues);
            println!("渠道      : {} ({})", ch.name().0, ch.id());
            println!("结果      : {} 错误 / {} 警告 / {} 提示", errors, warns, infos);
            for i in &issues {
                let tag = match i.severity {
                    IssueSeverity::Error => "错误",
                    IssueSeverity::Warn => "警告",
                    IssueSeverity::Info => "提示",
                };
                println!("  [{tag}] {} : {}", i.field, i.message);
            }
            if errors > 0 {
                std::process::exit(2);
            }
        }
        Cmd::A11y { input, preset, out } => {
            let ingested = abf_ingest::ingest(&input)?;
            let tokens = DesignTokens::from_preset(&preset);
            let lang = ingested
                .book
                .meta
                .language
                .clone()
                .unwrap_or_else(|| "zh-CN".into());
            let report = accessibility_report(&ingested.book, &tokens, &lang);
            println!(
                "无障碍检查: {} 通过 / {} 改进 / {} 阻断（{}）",
                report.passed, report.warnings, report.failures, report.standard
            );
            for p in &report.contrast {
                println!(
                    "  对比度 {:<6}: {:.2}:1  {}  {} on {}",
                    p.label, p.ratio, p.level, p.fg, p.bg
                );
            }
            let md = render_a11y_markdown(&ingested.book.meta.title, &report);
            if let Some(path) = out {
                std::fs::write(&path, &md)?;
                println!("报告已写入: {}", path.display());
            } else {
                print!("{md}");
            }
        }
        Cmd::Review { input, levels, out } => {
            let ingested = abf_ingest::ingest(&input)?;
            let book = &ingested.book;
            let mut text = String::new();
            struct Anchor {
                chapter: usize,
                block: usize,
                start: usize,
                len: usize,
            }
            let mut anchors: Vec<Anchor> = Vec::new();
            for (ci, ch) in book.chapters.iter().enumerate() {
                for (bi, b) in ch.blocks.iter().enumerate() {
                    anchors.push(Anchor {
                        chapter: ci,
                        block: bi,
                        start: text.len(),
                        len: b.text.len(),
                    });
                    text.push_str(&b.text);
                    text.push('\n');
                }
            }
            let cfg = abf_proofread::ProofreadConfig {
                levels: abf_proofread::ProofreadConfig::parse_levels(&levels),
                ..Default::default()
            };
            let src = abf_ir::AuthorSource::new(text);
            let report = abf_proofread::ProofreadEngine::run(&src, &cfg, None, None);
            let mut notes: Vec<ReviewNote> = Vec::new();
            for p in &report.patches {
                if let Some(a) = anchors
                    .iter()
                    .find(|a| p.span.start >= a.start && p.span.end <= a.start + a.len)
                {
                    notes.push(ReviewNote {
                        chapter_index: a.chapter,
                        block_index: a.block,
                        original: p.original.clone(),
                        replacement: p.replacement.clone(),
                        reason: p.reason.clone(),
                        level: p.level.as_str().to_string(),
                    });
                }
            }
            let lang = book.meta.language.clone().unwrap_or_else(|| "zh-CN".into());
            let html = render_review_package(book, &notes, &lang);
            std::fs::write(&out, &html)?;
            println!("审阅交付包: {}（{} 章 / {} 条批注）", out.display(), book.chapters.len(), notes.len());
        }
        Cmd::History { out } => {
            let hist = abf_project::history::load_history(&out);
            if hist.entries.is_empty() {
                println!("暂无导出历史: {}", out.display());
            } else {
                println!("导出历史（{} 条，最新在前）:", hist.entries.len());
                for e in &hist.entries {
                    println!(
                        "- {}  {}  格式={:?}  {} 章 / {} 块  {} 文件 [{}]",
                        &e.snapshot[..e.snapshot.len().min(12)],
                        e.timestamp,
                        e.formats,
                        e.chapters,
                        e.blocks,
                        e.files.len(),
                        e.title
                    );
                }
            }
        }
        Cmd::Rollback { out, snapshot } => {
            let restored = abf_project::history::restore_snapshot(&out, &snapshot)?;
            println!("已回滚快照 {}，恢复 {} 个文件:", snapshot, restored.len());
            for p in restored {
                println!("  - {}", p.display());
            }
        }
        Cmd::Bi { input, out } => {
            let ingested = abf_ingest::ingest(&input)?;
            let report = abf_bi::analyze(&ingested.book);
            println!("书名      : {}", report.title);
            println!(
                "全书      : {} 字 / {} 段 / 对白占比 {:.1}% / 可读性 {:.0}/100 / {}",
                report.total_chars,
                report.total_paragraphs,
                report.dialogue_ratio * 100.0,
                report.readability,
                report.rhythm
            );
            for c in &report.chapters {
                println!(
                    "  {:>2}. {:<16} {:>6} 字  段 {:>3}  对白 {:>3.0}%  句长 {:>4.1}  可读性 {:>3.0}",
                    c.index + 1,
                    c.title,
                    c.chars,
                    c.paragraphs,
                    c.dialogue_ratio * 100.0,
                    c.avg_sentence_len,
                    c.readability
                );
            }
            if !report.repeated_paragraphs.is_empty() {
                println!("重复段落  : {} 处", report.repeated_paragraphs.len());
            }
            for s in &report.suggestions {
                println!("  建议 [{}] {}", s.kind, s.message);
            }
            let md = abf_bi::render_markdown(&report);
            if let Some(path) = out {
                std::fs::write(&path, &md)?;
                println!("报告已写入: {}", path.display());
            }
        }
        Cmd::Bib { file } => {
            let src = std::fs::read_to_string(&file)?;
            let entries = abf_layout::parse_bibtex(&src);
            println!("文献条目  : {} 条（{}）", entries.len(), file.display());
            for (i, e) in entries.iter().enumerate() {
                println!("  [{}] {}", i + 1, abf_layout::format_reference(e));
            }
        }
        Cmd::Promo {
            bookfile,
            title,
            author,
            description,
            genre,
            out,
            palette,
        } => {
            let mut meta = abf_ir::BookMeta {
                title: title.unwrap_or_else(|| "未命名".into()),
                author,
                description,
                ..Default::default()
            };
            let mut genre_hint = genre;
            if let Some(bf_path) = bookfile {
                let bf = abf_project::Bookfile::load(&bf_path)?;
                meta.title = bf.book.title.clone();
                meta.author = bf.book.author.clone();
                meta.description = bf.book.description.clone();
                if genre_hint.is_none() {
                    genre_hint = bf.visual.art_direction.clone();
                }
            }
            let sheet = style_sheet(&ArtBrief {
                title: meta.title.clone(),
                author: meta.author.clone(),
                genre: genre_hint,
                palette_index: palette,
            });
            let kit = abf_visual::render_promo_kit(&meta, &sheet);
            std::fs::create_dir_all(&out)?;
            println!("宣发物料  : {} 件（{}）", kit.items.len(), meta.title);
            for item in &kit.items {
                let p = out.join(format!("{}.svg", item.id));
                std::fs::write(&p, &item.svg)?;
                println!("  {:<18} {}×{}  {}", item.id, item.width, item.height, p.display());
            }
        }
        Cmd::Batch { inputs } => {
            // 发现 Bookfile：文件原样使用；目录则检查自身与一层子目录。
            let mut bookfiles: Vec<PathBuf> = Vec::new();
            for input in &inputs {
                if input.is_file() {
                    bookfiles.push(input.clone());
                } else if input.is_dir() {
                    let direct = input.join("Bookfile.toml");
                    if direct.is_file() {
                        bookfiles.push(direct);
                    }
                    let mut subs: Vec<PathBuf> = std::fs::read_dir(input)?
                        .filter_map(|e| e.ok())
                        .map(|e| e.path().join("Bookfile.toml"))
                        .filter(|p| p.is_file())
                        .collect();
                    subs.sort();
                    bookfiles.extend(subs);
                } else {
                    return Err(format!("批量输入不存在: {}", input.display()).into());
                }
            }
            bookfiles.sort();
            bookfiles.dedup();
            if bookfiles.is_empty() {
                return Err("未找到任何 Bookfile.toml".into());
            }
            println!("批量构建: {} 个工程", bookfiles.len());
            let started = std::time::Instant::now();
            let mut ok = 0usize;
            let mut failed = 0usize;
            for bf in &bookfiles {
                match build_from_bookfile(bf) {
                    Ok(r) => {
                        ok += 1;
                        let out = r
                            .epub
                            .as_ref()
                            .or(r.pdf.as_ref())
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        println!(
                            "  [OK]   {:<20} {} 章 / {} 块  {} ms  {}",
                            r.book_title, r.chapters, r.blocks, r.elapsed_ms, out
                        );
                    }
                    Err(e) => {
                        failed += 1;
                        println!("  [FAIL] {} : {e}", bf.display());
                    }
                }
            }
            println!(
                "批量完成: {} 成功 / {} 失败 · 共 {} ms",
                ok,
                failed,
                started.elapsed().as_millis()
            );
            if failed > 0 {
                std::process::exit(2);
            }
        }
        Cmd::Compat {
            input,
            vertical,
            template,
        } => {
            let ingested = abf_ingest::ingest(&input)?;
            let mut flags = abf_preflight::FeatureFlags::detect(&ingested.book);
            flags.custom_fonts = true;
            flags.vertical |= vertical;
            if let Some(t) = &template {
                let def = TemplateDef::parse(t)
                    .ok_or_else(|| format!("未知模板: {t}（可用 `abf templates` 查看内置模板）"))?;
                flags.vertical |= def.vertical;
                if def.id == "magazine-columns" {
                    flags.multi_column = true;
                }
            }
            let m = abf_preflight::analyze_compat(&ingested.book, flags);
            let header: Vec<&str> = m.readers.iter().map(|r| r.name_zh.as_str()).collect();
            println!("阅读器兼容性矩阵: {} 项特性 × {} 个阅读器", m.rows.len(), m.readers.len());
            println!("{:<34} {}", "特性", header.join("  "));
            for row in &m.rows {
                let cells: Vec<String> = row
                    .cells
                    .iter()
                    .map(|c| format!("{:<4}", c.status.tag()))
                    .collect();
                println!("{:<34} {}", format!("{} ({})", row.label_zh, row.feature), cells.join("  "));
                for (r, c) in m.readers.iter().zip(row.cells.iter()) {
                    if c.status != abf_preflight::CompatStatus::Pass {
                        println!("    - {}：{}", r.name_zh, c.note);
                    }
                }
            }
            println!("汇总: {} 通过 / {} 警告 / {} 不兼容", m.passed, m.warned, m.failed);
        }
        Cmd::Templates { family } => {
            let filter = match &family {
                Some(f) => Some(
                    TemplateFamily::parse(f)
                        .ok_or_else(|| format!("未知家族: {f}（可选 classic / academic / genre / practical）"))?,
                ),
                None => None,
            };
            println!("内置精排模板: {} 套（4 个家族）", TemplateDef::all().len());
            for fam in TemplateFamily::ALL {
                if let Some(f) = filter {
                    if f != fam {
                        continue;
                    }
                }
                let (zh, en) = fam.name();
                println!("\n【{zh} · {en}】");
                for t in TemplateDef::by_family(fam) {
                    let (name_zh, name_en) = t.name;
                    let flags = format!(
                        "字号 x{:<4} 扉页={} 竖排={}",
                        t.tokens.font_scale,
                        if t.title_page { "是" } else { "否" },
                        if t.vertical { "是" } else { "否" },
                    );
                    println!("- {:<22} {} / {}  [{}]", t.id, name_zh, name_en, flags);
                    println!("    {}", t.blurb.0);
                }
            }
            if filter.is_none() {
                println!("\n品类默认模板包（[style] category）: {}", Category::ALL.len());
                for c in Category::ALL {
                    let (zh, en) = c.name();
                    let (blurb_zh, _) = c.blurb();
                    println!("- {:<10} {} / {}  {blurb_zh}", c.id(), zh, en);
                }
            }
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
            if o.stats.verses > 0 {
                println!("诗行组    : {}", o.stats.verses);
            }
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
            protect,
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
                protect_categories: protect
                    .map(|p| abf_proofread::ProofreadConfig::parse_protect_categories(&p))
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
        Cmd::Preflight {
            input,
            commercial,
            fix,
        } => {
            let mut o = abf_ingest::ingest(&input)?;
            let opts = abf_preflight::PreflightOptions {
                commercial,
                ..Default::default()
            };
            let mut gate = abf_preflight::PreflightCenter::run(&o.book, &opts);
            println!("文件      : {}", input.display());
            if fix {
                let outcome = abf_preflight::FixBusExec::auto_fix(&mut o.book, &gate);
                println!(
                    "自动修复  : 执行 {} 条，跳过 {} 条",
                    outcome.applied, outcome.skipped
                );
                for d in &outcome.details {
                    println!("  - {d}");
                }
                if outcome.applied > 0 {
                    gate = abf_preflight::PreflightCenter::run(&o.book, &opts);
                }
            }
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
