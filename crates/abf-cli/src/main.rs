//! AutoBookForge Headless CLI（CI/CD 批量构建）。

mod assets_sync;
mod authoring_io;
mod batch;
mod distribution;
mod editorial_edition;
mod glossary;
mod editions;
mod epub_art_bundle;
mod epub_accessibility;
mod init;
mod channel_pack;
mod cover_wrap;
mod import_preflight;
mod foldout_proof;
mod interactive_book;
mod magazine_print_proof;
mod media_overlay;
mod package_credits;
mod package_assets;
mod pdf_endnotes;
mod pdf_interior_proof;
mod scholarly_epub_proof;
mod picture_book;
mod publisher;
mod review_package;
mod review_feedback_check;
mod quality_review;
mod review_round;
mod reader_witness;
mod sample_bio;
mod ssml_pacing;
mod ssml_pronunciation;
mod ssml_voice;
mod structure_review;
mod translation;
mod visual_theme;
mod workspace;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use abf_export::{
    accessibility_report, check_channel, render_a11y_markdown, summarize_channel,
    Channel, ExportFormat, IssueSeverity,
};
use abf_layout::{Category, DesignTokens, TemplateDef, TemplateFamily};
use abf_pipeline::{
    build_from_bookfile_selected, build_from_input_selected_with_headings, BuildReport,
    BuildSelection, SampleLimit, SampleOptions, TextbookEdition,
};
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

#[derive(Clone, Copy, clap::ValueEnum)]
enum TextbookArg {
    Student,
    Teacher,
    AnswerBooklet,
}

#[derive(Default, clap::Args)]
struct PublicationArgs {
    /// 教材版次；不指定则不做条件过滤。
    #[arg(long, value_enum)]
    textbook_edition: Option<TextbookArg>,
    /// 试读样章：保留前 N 章；N 必须小于总章数。
    #[arg(long, conflicts_with = "sample_percent")]
    sample: Option<usize>,
    /// 试读比例 1–99；只保留预算内的完整段落。
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=99))]
    sample_percent: Option<u8>,
    /// 试读尾页显示的 HTTPS 购买网址，不会访问。
    #[arg(long)]
    purchase_url: Option<String>,
    /// 将明确选择的本地 UTF-8 .txt 作者简介写入试读尾页。
    #[arg(long)]
    sample_author_bio_file: Option<PathBuf>,
    /// 可选的简介源文件 BLAKE3；内容不匹配时拒绝构建。
    #[arg(long, requires = "sample_author_bio_file")]
    sample_author_bio_blake3: Option<String>,
}

impl PublicationArgs {
    fn selection(self) -> authoring_io::Result<BuildSelection> {
        let limit = self.sample.map(SampleLimit::Chapters)
            .or_else(|| self.sample_percent.map(SampleLimit::Percent));
        if self.purchase_url.is_some() && limit.is_none() {
            return Err("--purchase-url requires --sample or --sample-percent".into());
        }
        if self.sample_author_bio_file.is_some() && limit.is_none() {
            return Err("--sample-author-bio-file requires --sample or --sample-percent".into());
        }
        let author_bio = self.sample_author_bio_file.as_deref().map(|p|
            sample_bio::read(p, self.sample_author_bio_blake3.as_deref())
        ).transpose()?;
        let textbook_edition = self.textbook_edition.map(|edition| match edition {
            TextbookArg::Student => TextbookEdition::Student,
            TextbookArg::Teacher => TextbookEdition::Teacher,
            TextbookArg::AnswerBooklet => TextbookEdition::AnswerBooklet,
        });
        Ok(BuildSelection {
            textbook_edition,
            sample: limit.map(|limit| SampleOptions { limit, purchase_url: self.purchase_url, author_bio }),
        })
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// 创建全新的品类书稿工程（不覆盖）。
    Init(init::Args),
    /// 查看本地书系和单书有效配置，或显式构建继承后的单书。
    Workspace(workspace::Args),
    /// 查看出版版本谱系，或给既有本地快照添加版本记录。
    Editions(editions::Args),
    /// Compare two local Bookfile manifests without reading referenced manuscript or asset files.
    CompareBookfiles { before: PathBuf, after: PathBuf },
    /// 管理本地出版审批记录（不验证真实身份，不执行发布或归档）。
    Publisher(publisher::Args),
    /// 管理本地 ISBN、SKU、渠道标记及价格计划（不连接发行平台）。
    Distribution(distribution::Args),
    /// 维护本地译文草稿、审阅并导出已审阅译文。
    Translation(translation::Args),
    /// 从 Bookfile.toml 构建
    Build {
        #[arg(short, long)]
        bookfile: PathBuf,
        /// 本地视觉主题 JSON（64 KiB 上限，显式启用）。
        #[arg(long)]
        visual_theme: Option<PathBuf>,
        #[command(flatten)]
        publication: PublicationArgs,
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
        /// 内容品类（叠加品类模板包）：novel / textbook / poetry / academic / children
        #[arg(short = 'c', long, default_value = "novel")]
        category: String,
        /// 精排模板 id（40 套内置模板之一，优先于品类；`abf templates` 查看列表）
        #[arg(short = 't', long)]
        template: Option<String>,
        /// 发行渠道预设：kdp / apple-books / wechat-read / jd-read / dangdang / publisher
        #[arg(long)]
        channel: Option<String>,
        #[command(flatten)]
        publication: PublicationArgs,
        /// BibTeX 文献库文件：替换正文 `[@key]` 引用并生成参考文献章
        #[arg(long)]
        bib: Option<PathBuf>,
    },
    /// 35 字族登记/同步、13 官方开源资产源、公版博物馆检索与个人素材库
    AssetRegistry {
        #[command(subcommand)]
        cmd: assets_sync::AssetsCmd,
    },
    /// 列出内置发行渠道预设（Channel Profiles）
    Channels,
    /// 校验现有出版产物，生成供人工提交的本地渠道包（不上传）
    ChannelPack(channel_pack::Args),
    /// 按渠道规则检查书稿元数据（导出前预检）
    ChannelCheck {
        input: PathBuf,
        #[arg(long)]
        channel: String,
    },
    /// 生成本地无障碍检查记录；默认检查书稿，--package 读取 EPUB 实件。
    A11y {
        input: PathBuf,
        /// 检查 EPUB 实件的导航、声明语言和图片替代文字；输出 JSON。
        #[arg(long)]
        package: bool,
        /// Also inspect bounded resident PNG/JPEG structures; this does not decode pixels.
        #[arg(long, requires = "package")]
        check_raster_envelopes: bool,
        #[arg(short, long, default_value = "classic")]
        preset: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 生成审阅交付包（自包含 HTML，含精校批注对比）
    Review(review_package::Args),
    /// Verify feedback against one exact historical local review package without rereading manuscripts.
    ReviewFeedbackCheck(review_feedback_check::Args),
    /// 查看内容块，或同步封装本地 MP3 与 EPUB 正文。
    #[command(subcommand)]
    MediaOverlay(media_overlay::Action),
    /// 生成可离线阅读的互动 HTML，或查看书稿章 ID。
    #[command(subcommand)]
    InteractiveBook(interactive_book::Action),
    /// Review normalized metadata and notes before importing a local book.
    ImportPreflight(import_preflight::Args),
    /// Copy supported local EPUB raster assets into a fresh, opt-in audit bundle.
    EpubArtBundle(epub_art_bundle::Args),
    /// Export a fresh Typst PDF with one book-endnotes section.
    PdfEndnotes(pdf_endnotes::Args),
    /// Export a fresh offline Typst interior proof (not print certification).
    PdfInteriorProof(pdf_interior_proof::Args),
    /// 从经核对的 TXT 或 Markdown 生成带跨章引用和术语索引的学术 EPUB 校样。
    ScholarlyEpubProof(scholarly_epub_proof::Args),
    /// Preview or publish a chapter-routed editorial EPUB edition.
    #[command(subcommand)]
    EditorialEdition(editorial_edition::Action),
    /// Inspect literal preferred/alias glossary matches without editing the manuscript.
    Glossary(glossary::Args),
    /// Inspect or export an explicit local whole-book EPUB edition.
    #[command(subcommand)]
    WholeBook(editorial_edition::whole_book::Action),
    /// 输出物理尺寸的两页杂志校样 SVG。
    MagazinePrintProof(magazine_print_proof::Args),
    /// Render a nominal front-side SVG proof of one right fold-in flap.
    FoldoutProof(foldout_proof::Args),
    /// 构建仅包含显式素材署名的书及版权页（不执行包内容）。
    PackageCredits(package_credits::Args),
    /// Compare explicitly selected local raster assets and declared credits across projects, without copying.
    PackageAssets(package_assets::Args),
    /// 评估本地质量证据是否足以进入内部复核（不是认证）。
    QualityReview(quality_review::Args),
    /// Exchange an offline editorial request and advisory decision for one exact EPUB.
    ReviewRound(review_round::Args),
    /// 生成分章 SSML 脚本（本地、不生成音频）
    Ssml {
        input: PathBuf,
        /// 不得已存在的输出目录
        #[arg(short, long)]
        out: PathBuf,
        /// 可选的语言标签，例如 zh-CN 或 en-GB
        #[arg(long)]
        language: Option<String>,
        /// 本地 JSON 节奏计划（Markdown/TXT）；不与语音角色或发音计划混用
        #[arg(long)]
        pacing_plan: Option<PathBuf>,
        /// Exact local UTF-8 prose IPA/alias plan. No voices, audio or remote service.
        #[arg(long, conflicts_with = "pacing_plan")]
        pronunciation_plan: Option<PathBuf>,
        /// Explicit local structured roles and caller-chosen downstream voice identifiers; no synthesis.
        #[arg(long, conflicts_with_all = ["pacing_plan", "pronunciation_plan"])]
        voice_plan: Option<PathBuf>,
    },
    /// 用 JSON 清单生成印刷展开封面 SVG 校样
    CoverWrap {
        manifest: PathBuf,
        /// 新的 SVG 文件路径（不覆盖）
        #[arg(short, long)]
        out: PathBuf,
        /// 可选的 ISBN-13，封底安全区须能容纳条码和文案。
        #[arg(long)]
        isbn: Option<String>,
    },
    /// 用 JSON 清单导出固定版式绘本 EPUB
    PictureBook {
        manifest: PathBuf,
        /// 新的 EPUB 文件路径（不覆盖）
        #[arg(short, long)]
        out: PathBuf,
    },
    /// 查看输出目录的导出历史与快照
    History {
        out: PathBuf,
        /// Inspect one registered local snapshot without restoring any file.
        #[arg(long)]
        inspect_snapshot: Option<String>,
        /// Optional exact previously retained snapshot digest.
        #[arg(long, requires = "inspect_snapshot")]
        snapshot_blake3: Option<String>,
        /// Copy verified historical files to one explicitly new local directory.
        #[arg(long, requires_all = ["inspect_snapshot", "snapshot_blake3"])]
        recover_to: Option<PathBuf>,
    },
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
    /// Prepare a separate read-only structure packet against exact local UTF-8 source.
    StructureReview {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Include exact original-byte offline proofreading observations (UTF-8 TXT or restricted ATX Markdown).
        #[arg(long)]
        source_proofread: bool,
    },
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
        /// In legacy mode only, omitted output defaults to "promo".
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Write to an explicit new Windows NTFS directory; never overwrite an existing target.
        #[arg(long, conflicts_with = "bookfile")]
        fresh: bool,
        #[arg(long, default_value_t = 0)]
        palette: usize,
    },
    /// 批量构建：传入 Bookfile 路径或包含 Bookfile.toml 的目录（递归一层）
    Batch(batch::Args),
    /// 阅读器兼容性矩阵（版式特性 × 主流阅读器）
    Compat {
        input: PathBuf,
        /// Print the exact local EPUB digest and size before manual reader testing (Windows NTFS).
        #[arg(long, conflicts_with_all = ["reported_witness", "vertical", "template"])]
        artifact_receipt: bool,
        /// Verify a self-reported native EPUB witness against the selected EPUB only.
        #[arg(long, conflicts_with_all = ["vertical", "template"])]
        reported_witness: Option<PathBuf>,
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
        #[arg(required_unless_present = "bookfile")]
        input: Option<PathBuf>,
        /// Inspect one configured local project and emit static JSON without writing.
        #[arg(long, conflicts_with_all = ["input", "commercial"])]
        bookfile: Option<PathBuf>,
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
    A11yAudit {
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

fn write_ssml_bundle(
    out: &std::path::Path,
    chapters: &[abf_export::SsmlChapter],
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Write};

    if chapters.is_empty() {
        return Err(Error::new(ErrorKind::InvalidInput, "书稿没有可导出的章节"));
    }
    // Requiring a new destination protects existing exports. Chapter IDs and manuscript
    // titles are only written as JSON data, never interpreted as filenames.
    std::fs::create_dir(out)?;
    let mut entries = Vec::with_capacity(chapters.len());
    for (i, chapter) in chapters.iter().enumerate() {
        let name = format!("chapter-{:04}.ssml", i + 1);
        std::fs::File::create_new(out.join(&name))?.write_all(chapter.document.as_bytes())?;
        entries.push(serde_json::json!({
            "file": name,
            "chapter_id": chapter.chapter_id,
            "title": chapter.title
        }));
    }
    let manifest = serde_json::json!({"format": "ssml-1.1", "chapters": entries});
    let mut file = std::fs::File::create_new(out.join("manifest.json"))?;
    serde_json::to_writer_pretty(&mut file, &manifest).map_err(Error::other)?;
    file.write_all(b"\n")?;
    Ok(())
}

#[cfg(test)]
mod ssml_bundle_tests {
    use super::*;

    #[test]
    fn bundle_does_not_use_manuscript_ids_for_paths_or_replace_existing_files() {
        let out = std::env::temp_dir().join(format!("abf-ssml-bundle-{}", std::process::id()));
        let scripts = vec![abf_export::SsmlChapter {
            chapter_id: "../outside".into(),
            title: "样章".into(),
            document: "<speak/>".into(),
        }];
        write_ssml_bundle(&out, &scripts).unwrap();
        let script = out.join("chapter-0001.ssml");
        let manifest = out.join("manifest.json");
        assert_eq!(write_ssml_bundle(&out, &[]).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(write_ssml_bundle(&out, &scripts).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&script).unwrap(), "<speak/>");
        let parsed: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(parsed["chapters"][0]["chapter_id"], "../outside");
        assert_eq!(parsed["chapters"][0]["file"], "chapter-0001.ssml");
        std::fs::remove_file(script).unwrap();
        std::fs::remove_file(manifest).unwrap();
        std::fs::remove_dir(out).unwrap();
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Init(args) => init::run(args)?,
        Cmd::Workspace(args) => workspace::run(args)?,
        Cmd::Editions(args) => editions::run(args)?,
        Cmd::CompareBookfiles { before, after } => {
            use abf_project::bookfile_diff::{compare_bookfile_manifests, MANIFEST_COMPARE_MAX_BYTES};
            let load = |path: &std::path::Path| -> authoring_io::Result<Vec<u8>> {
                let path = std::path::absolute(path)?;
                #[cfg(windows)]
                if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
                    if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))) {
                    return Err("Bookfile comparison requires local drive paths".into());
                }
                authoring_io::bounded(&authoring_io::input(&path)?, MANIFEST_COMPARE_MAX_BYTES as u64)
            };
            let before = load(&before)?;
            let after = load(&after)?;
            let diff = compare_bookfile_manifests(std::str::from_utf8(&before)?, std::str::from_utf8(&after)?)?;
            println!("{}", serde_json::to_string_pretty(&diff)?);
        }
        Cmd::Publisher(args) => publisher::run(args)?,
        Cmd::Distribution(args) => distribution::run(args)?,
        Cmd::Translation(args) => translation::run(args)?,
        Cmd::Build { bookfile, publication, visual_theme } => {
            let selection = publication.selection()?;
            let r = match visual_theme {
                Some(theme) => visual_theme::build(&bookfile, &selection, &theme)?,
                None => build_from_bookfile_selected(&bookfile, &selection)?,
            };
            print_report(&r);
        }
        Cmd::Convert {
            input,
            out,
            preset,
            formats,
            heading_policy,
            section_navigation,
            category,
            template,
            channel,
            publication,
            bib,
        } => {
            let policy = match heading_policy {
                ConvertHeadingPolicy::Legacy => HeadingPolicy::Legacy,
                ConvertHeadingPolicy::MarkdownAtxHierarchy => HeadingPolicy::MarkdownAtxHierarchy,
            };
            if section_navigation && !formats.trim().eq_ignore_ascii_case("epub") {
                return Err("Section navigation requires --formats epub".into());
            }
            let selection = publication.selection()?;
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
                let ingested = abf_ingest::ingest_with_heading_policy(&input, policy)?;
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
            let r = build_from_input_selected_with_headings(
                &input,
                &out,
                parse_formats(&formats),
                &preset,
                category,
                template,
                channel,
                None,
                citations,
                &selection,
                policy,
                section_navigation,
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
        Cmd::ChannelPack(args) => channel_pack::run(args)?,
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
        Cmd::A11y { input, preset, out, package, check_raster_envelopes } => {
            if package { return epub_accessibility::run(&input, out.as_deref(), check_raster_envelopes); }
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
        Cmd::CoverWrap { manifest, out, isbn } => {
            cover_wrap::export(&manifest, &out, isbn.as_deref())?;
            println!("已生成展开封面 SVG 校样：{}", out.display());
        }
        Cmd::PictureBook { manifest, out } => {
            let report = picture_book::export(&manifest, &out)?;
            println!("已导出 {} 页固定版式 EPUB：{}", report.chapters, report.path.display());
        }
        Cmd::MediaOverlay(args) => media_overlay::run(args)?,
        Cmd::InteractiveBook(args) => interactive_book::run(args)?,
        Cmd::ImportPreflight(args) => import_preflight::run(args)?,
        Cmd::EpubArtBundle(args) => epub_art_bundle::run(args)?,
        Cmd::PdfEndnotes(args) => pdf_endnotes::run(args)?,
        Cmd::PdfInteriorProof(args) => pdf_interior_proof::run(args)?,
        Cmd::ScholarlyEpubProof(args) => scholarly_epub_proof::run(args)?,
        Cmd::EditorialEdition(args) => editorial_edition::run(args)?,
        Cmd::Glossary(args) => glossary::run(args)?,
        Cmd::WholeBook(args) => editorial_edition::whole_book::run(args)?,
        Cmd::MagazinePrintProof(args) => magazine_print_proof::run(args)?,
        Cmd::FoldoutProof(args) => foldout_proof::run(args)?,
        Cmd::PackageCredits(args) => package_credits::run(args)?,
        Cmd::PackageAssets(args) => package_assets::run(args)?,
        Cmd::QualityReview(args) => quality_review::run(args)?,
        Cmd::ReviewRound(args) => review_round::run(args)?,
        Cmd::Ssml { input, out, language, pacing_plan, pronunciation_plan, voice_plan } => {
            let (out, chapters) = if let Some(plan) = voice_plan {
                ssml_voice::prepare(&input, &plan, &out, language.as_deref())?
            } else if let Some(plan) = pronunciation_plan {
                ssml_pronunciation::prepare(&input, &plan, &out, language.as_deref())?
            } else if let Some(plan) = pacing_plan {
                ssml_pacing::prepare(&input, &plan, &out, language.as_deref())?
            } else {
                let ingested = abf_ingest::ingest(&input)?;
                (out, abf_export::render_ssml_chapters(&ingested.book, language.as_deref()))
            };
            write_ssml_bundle(&out, &chapters)?;
            println!("已导出 {} 章 SSML 脚本：{}", chapters.len(), out.display());
        }
        Cmd::Review(args) => review_package::run(args)?,
        Cmd::ReviewFeedbackCheck(args) => review_feedback_check::run(args)?,
        Cmd::History { out, inspect_snapshot, snapshot_blake3, recover_to } => {
            if let Some(snapshot) = inspect_snapshot {
                if let Some(destination) = recover_to {
                    let expected = snapshot_blake3.as_deref().ok_or("retained snapshot digest required")?;
                    let recovered = abf_pipeline::batch_release::recover_snapshot_directory(&out, &snapshot, expected, &destination)?;
                    println!("{}", serde_json::to_string_pretty(&recovered)?);
                    return Ok(());
                }
                #[cfg(windows)]
                let out = abf_pipeline::batch_release::check_local_selection(&out)?;
                let preview = abf_project::history::preview::inspect_snapshot(&out, &snapshot, snapshot_blake3.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&preview)?);
                return Ok(());
            }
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
        Cmd::StructureReview { input, out, source_proofread } => structure_review::run(&input, &out, source_proofread)?,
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
            fresh,
        } => {
            let out = if fresh {
                let chosen = out.ok_or("fresh promo requires an explicit --out directory")?;
                let valid = |value: Option<&str>, cap: usize| value.is_none_or(|text|
                    !text.trim().is_empty() && text.len() <= cap && !text.chars().any(|c|
                        c.is_control() || (c as u32 & 0xffff) >= 0xfffe));
                if title.is_none() || !valid(title.as_deref(), 256) || !valid(author.as_deref(), 256)
                    || !valid(description.as_deref(), 1024) || !valid(genre.as_deref(), 128)
                {
                    return Err("fresh promo requires a bounded explicit title and plain metadata".into());
                }
                chosen
            } else {
                out.unwrap_or_else(|| PathBuf::from("promo"))
            };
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
            if fresh {
                abf_pipeline::batch_release::write_fresh_promo_directory(&out, &kit)?;
                println!("Wrote five local promotional SVGs to a new directory; nothing published.");
                return Ok(());
            }
            std::fs::create_dir_all(&out)?;
            println!("宣发物料  : {} 件（{}）", kit.items.len(), meta.title);
            for item in &kit.items {
                let p = out.join(format!("{}.svg", item.id));
                std::fs::write(&p, &item.svg)?;
                println!("  {:<18} {}×{}  {}", item.id, item.width, item.height, p.display());
            }
        }
        Cmd::Batch(args) => {
            if !batch::run(args)? { std::process::exit(2); }
        }
        Cmd::Compat {
            input,
            vertical,
            template,
            artifact_receipt,
            reported_witness,
        } => {
            if artifact_receipt || reported_witness.is_some() {
                return reader_witness::run(&input, reported_witness.as_deref());
            }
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
            bookfile,
            commercial,
            fix,
        } => {
            if let Some(path) = bookfile {
                let report = abf_pipeline::batch_release::preflight_configured_project(&path, fix)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !report.ready_for_export_review {
                    return Err("configured project has unresolved static preflight blockers".into());
                }
                return Ok(());
            }
            let input = input.ok_or("a local input or --bookfile is required")?;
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
        Cmd::AssetRegistry { cmd } => {
            assets_sync::run(cmd).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        }
        Cmd::Plugin { action } => run_plugin(action)?,
        Cmd::SkillsRepo { action } => run_skills_repo(action)?,
        Cmd::A11yAudit {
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
        ..Default::default()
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
