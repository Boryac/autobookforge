//! `abf assets` subcommands: 35-font registry/sync, 13 official asset sources,
//! live CC0 museum search/fetch, and cross-project personal asset library.

use std::path::{Path, PathBuf};

use clap::Subcommand;

use abf_assets::{
    inspect_font_registry, official_asset_sources, sync_font_family, AssetKind, CurlHttpFetcher,
    FontCatalog, FontPlanMode, LibraryAsset, LibraryLicense, LiveMuseumBackend, LiveMuseumProvider,
    MuseumCache, MuseumProvider, PersonalAssetLibrary, StagedFontManifest,
};

const DEFAULT_CATALOG_JSON: &str = include_str!("../../../tools/font-registry/catalog.json");

#[derive(Subcommand)]
pub enum AssetsCmd {
    /// 列出 PRD §5.3 的 35 字族暂存与 SHA-256 校验状态。
    Fonts {
        /// 本地字体暂存目录（默认 assets/fonts）。
        #[arg(long, default_value = "assets/fonts")]
        root: PathBuf,
        /// 暂存清单 JSON（默认 assets/fonts/staged-manifest.json）。
        #[arg(long, default_value = "assets/fonts/staged-manifest.json")]
        manifest: PathBuf,
        /// 以 JSON 输出。
        #[arg(long)]
        json: bool,
    },
    /// 按固定上游 URL 联网拉取并校验指定字族（或内置 / 全部）。
    SyncFonts {
        /// 单个字族 ID。
        #[arg(long)]
        id: Option<String>,
        /// 仅拉取 builtin 计划字族。
        #[arg(long, conflicts_with_all = ["id", "all"])]
        builtin: bool,
        /// 拉取 manifest 中全部有直链的字族。
        #[arg(long, conflicts_with_all = ["id", "builtin"])]
        all: bool,
        /// 本地字体暂存目录。
        #[arg(long, default_value = "assets/fonts")]
        root: PathBuf,
        /// 暂存清单 JSON。
        #[arg(long, default_value = "assets/fonts/staged-manifest.json")]
        manifest: PathBuf,
    },
    /// 列出 PRD §5.1–5.2 全部 13 个正式开源资产源与商用许可状态。
    Catalog {
        /// 仅显示商用安全源（排除 CC BY-NC）。
        #[arg(long)]
        commercial_only: bool,
        /// 以 JSON 输出。
        #[arg(long)]
        json: bool,
    },
    /// 联网检索免 Key 公版博物馆 CC0 馆藏（met / aic / cma）。
    MuseumSearch {
        #[arg(long, default_value = "met")]
        provider: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 5)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// 下载并缓存指定公版博物馆 CC0 馆藏图片到本地缓存。
    MuseumFetch {
        #[arg(long, default_value = "met")]
        provider: String,
        #[arg(long)]
        id: String,
        #[arg(long, default_value = "assets/museum-cache")]
        cache_dir: PathBuf,
    },
    /// 跨项目个人 / 团队素材库管理与商用红线审计。
    Library {
        #[command(subcommand)]
        action: LibraryAction,
        /// 素材库 JSON 路径（默认 ~/.autobookforge/asset-library.json）。
        #[arg(long)]
        path: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum LibraryAction {
    List,
    Search {
        #[arg(long)]
        query: String,
    },
    Add {
        #[arg(long)]
        id: String,
        #[arg(long)]
        label: String,
        /// font / style / vector / image
        #[arg(long, default_value = "image")]
        kind: String,
        #[arg(long)]
        file: String,
        /// cc0 / cc-by / cc-by-nc / ofl / mit / apache / proprietary
        #[arg(long, default_value = "cc0")]
        license: String,
        #[arg(long, default_value = "")]
        attribution: String,
        /// 逗号分隔标签。
        #[arg(long, default_value = "")]
        tags: String,
    },
    Remove {
        #[arg(long)]
        id: String,
    },
    Audit,
}

pub fn run(cmd: AssetsCmd) -> Result<(), String> {
    match cmd {
        AssetsCmd::Fonts {
            root,
            manifest,
            json,
        } => cmd_fonts(&root, &manifest, json),
        AssetsCmd::SyncFonts {
            id,
            builtin,
            all,
            root,
            manifest,
        } => cmd_sync_fonts(id, builtin, all, &root, &manifest),
        AssetsCmd::Catalog {
            commercial_only,
            json,
        } => cmd_catalog(commercial_only, json),
        AssetsCmd::MuseumSearch {
            provider,
            query,
            limit,
            json,
        } => cmd_museum_search(&provider, &query, limit, json),
        AssetsCmd::MuseumFetch {
            provider,
            id,
            cache_dir,
        } => cmd_museum_fetch(&provider, &id, &cache_dir),
        AssetsCmd::Library { action, path } => {
            let p = path.unwrap_or_else(PersonalAssetLibrary::default_path);
            cmd_library(action, &p)
        }
    }
}

fn load_catalog() -> Result<FontCatalog, String> {
    FontCatalog::from_json(DEFAULT_CATALOG_JSON).map_err(|e| e.to_string())
}

fn cmd_fonts(root: &Path, manifest_path: &Path, json_out: bool) -> Result<(), String> {
    let catalog = load_catalog()?;
    let manifest = StagedFontManifest::load(manifest_path).map_err(|e| e.to_string())?;
    let statuses = inspect_font_registry(&catalog, &manifest, root);
    if json_out {
        let s = serde_json::to_string_pretty(&statuses).map_err(|e| e.to_string())?;
        println!("{s}");
        return Ok(());
    }
    let verified = statuses
        .iter()
        .filter(|s| s.state == abf_assets::FontStageState::Verified)
        .count();
    println!("Font Registry: {verified} / {} verified", statuses.len());
    for s in statuses {
        let mode = match s.plan {
            FontPlanMode::Builtin => "builtin",
            FontPlanMode::Sync => "sync",
        };
        let lic = s.license.as_deref().unwrap_or("-");
        println!(
            "  {:02}. {:<28} [{:<7}] {:?} ({lic})",
            s.number, s.id, mode, s.state
        );
    }
    Ok(())
}

fn cmd_sync_fonts(
    id: Option<String>,
    builtin: bool,
    all: bool,
    root: &Path,
    manifest_path: &Path,
) -> Result<(), String> {
    let catalog = load_catalog()?;
    let manifest = StagedFontManifest::load(manifest_path).map_err(|e| e.to_string())?;
    let fetcher = CurlHttpFetcher::default();

    let targets: Vec<String> = if let Some(single) = id {
        vec![single]
    } else if builtin {
        catalog
            .builtin()
            .map(|e| e.id.clone())
            .collect()
    } else if all {
        manifest.fonts.iter().map(|r| r.id.clone()).collect()
    } else {
        return Err("specify one of --id <family>, --builtin, or --all".into());
    };

    for fid in targets {
        match sync_font_family(&catalog, &manifest, root, &fid, &fetcher) {
            Ok(paths) => println!("OK   {fid} ({} files verified)", paths.len()),
            Err(e) => println!("SKIP {fid}: {e}"),
        }
    }
    Ok(())
}

fn cmd_catalog(commercial_only: bool, json_out: bool) -> Result<(), String> {
    let items: Vec<_> = official_asset_sources()
        .iter()
        .filter(|s| !commercial_only || s.commercial_ok())
        .collect();
    if json_out {
        let rows: Vec<_> = items
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id,
                    "name": s.name,
                    "group": s.group,
                    "url": s.url,
                    "license": s.license_label,
                    "commercial_ok": s.commercial_ok(),
                    "delivery": s.delivery,
                    "description": s.description,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?);
        return Ok(());
    }
    println!("Official Asset Sources ({} listed):", items.len());
    for s in items {
        let flag = if s.commercial_ok() { "COMMERCIAL-OK" } else { "NC-ISOLATED" };
        println!(
            "  - {:<28} [{:<13}] {:<16} {}",
            s.id, flag, s.license_label, s.url
        );
    }
    Ok(())
}

fn cmd_museum_search(provider: &str, query: &str, limit: usize, json_out: bool) -> Result<(), String> {
    let backend = LiveMuseumBackend::parse(provider)
        .ok_or_else(|| format!("unknown museum provider: {provider} (expected met|aic|cma)"))?;
    let fetcher = CurlHttpFetcher::default();
    let client = LiveMuseumProvider::new(backend, &fetcher);
    let items = client.search(query, limit);
    if json_out {
        let rows: Vec<_> = items
            .iter()
            .map(|i| {
                serde_json::json!({
                    "id": i.id,
                    "title": i.title,
                    "provider": i.provider,
                    "license": i.license.label(),
                    "image_url": i.image_url,
                    "thumb_url": i.thumb_url,
                    "tags": i.tags,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?);
        return Ok(());
    }
    println!("{} results from {} for {:?}:", items.len(), backend.as_str(), query);
    for item in items {
        println!("  - {} | {} | {}", item.id, item.title, item.image_url);
    }
    Ok(())
}

fn cmd_museum_fetch(provider: &str, id: &str, cache_dir: &Path) -> Result<(), String> {
    let backend = LiveMuseumBackend::parse(provider)
        .ok_or_else(|| format!("unknown museum provider: {provider} (expected met|aic|cma)"))?;
    let fetcher = CurlHttpFetcher::default();
    let client = LiveMuseumProvider::new(backend, &fetcher);
    let item = client
        .fetch(id)
        .ok_or_else(|| format!("CC0 artwork not found or not public domain: {id}"))?;
    let cache = MuseumCache::open(cache_dir);
    let (path, sha) = client.fetch_and_cache(&item, &cache)?;
    println!("Cached {} -> {} (sha256={sha})", item.id, path.display());
    Ok(())
}

fn cmd_library(action: LibraryAction, path: &Path) -> Result<(), String> {
    let mut lib = PersonalAssetLibrary::load(path).map_err(|e| e.to_string())?;
    match action {
        LibraryAction::List => {
            println!("Asset Library ({}) — {} entries:", path.display(), lib.list().len());
            for a in lib.list() {
                println!(
                    "  - {} | {} | {:?} | {:?} | tags={}",
                    a.id,
                    a.label,
                    a.kind,
                    a.license,
                    a.tags.join(",")
                );
            }
        }
        LibraryAction::Search { query } => {
            let hits = lib.search(&query);
            println!("{} matches for {:?}:", hits.len(), query);
            for a in hits {
                println!("  - {} | {} ({})", a.id, a.label, a.path);
            }
        }
        LibraryAction::Add {
            id,
            label,
            kind,
            file,
            license,
            attribution,
            tags,
        } => {
            let kind = match kind.trim().to_ascii_lowercase().as_str() {
                "font" => AssetKind::Font,
                "style" => AssetKind::Style,
                "vector" | "svg" => AssetKind::Vector,
                "image" | "img" => AssetKind::Image,
                other => return Err(format!("unknown asset kind: {other}")),
            };
            let lic = LibraryLicense::parse(&license)
                .ok_or_else(|| format!("unknown license: {license}"))?;
            let tag_vec = tags
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            lib.add(LibraryAsset {
                id: id.clone(),
                label,
                kind,
                path: file,
                license: lic,
                attribution,
                source_url: None,
                tags: tag_vec,
                sha256: None,
            })
            .map_err(|e| e.to_string())?;
            lib.save(path).map_err(|e| e.to_string())?;
            println!("Added asset {id} -> {}", path.display());
        }
        LibraryAction::Remove { id } => {
            lib.remove(&id).map_err(|e| e.to_string())?;
            lib.save(path).map_err(|e| e.to_string())?;
            println!("Removed asset {id}");
        }
        LibraryAction::Audit => {
            let report = lib.audit_commercial();
            println!(
                "Library Audit: {} total, {} commercial-ok, {} blocked",
                report.total,
                report.commercial_ok,
                report.blocked.len()
            );
            for b in report.blocked {
                println!("  BLOCKED {}: {}", b.id, b.reason);
            }
        }
    }
    Ok(())
}
