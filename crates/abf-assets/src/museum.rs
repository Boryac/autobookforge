//! 免 Key 公版博物馆 CC0：接口 + 精选索引 + 本地缓存。
//!
//! - [`MuseumProvider`]：统一的博物馆检索接口。真实实现可对接 The Met / Art Institute
//!   of Chicago / Smithsonian Open Access 等 **无需 API Key** 的 CC0 开放接口；本阶段
//!   提供 [`StaticMuseumProvider`]（内置精选索引，离线、确定性）作为默认与测试替身。
//! - [`CuratedIndex`]：内置精选的 CC0 名作清单，按体裁 / 关键词检索。
//! - [`MuseumCache`]：以资产 id 稳定哈希为文件名的本地缓存，命中即离线复用，避免重复拉取。

use std::path::{Path, PathBuf};

use crate::sources::License;

/// 一条博物馆 CC0 藏品。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuseumItem {
    /// 稳定 id（跨 provider 唯一）。
    pub id: String,
    /// 标题。
    pub title: String,
    /// 来源机构（met / artic / smithsonian / rijksmuseum …）。
    pub provider: String,
    /// 许可（公版馆藏恒为 CC0）。
    pub license: License,
    /// 原图 URL。
    pub image_url: String,
    /// 缩略图 URL。
    pub thumb_url: String,
    /// 体裁 / 主题标签。
    pub tags: Vec<String>,
}

impl MuseumItem {
    /// 是否可安全商用（CC0 恒真）。
    pub fn commercial_ok(&self) -> bool {
        self.license.commercial_ok()
    }
}

/// 博物馆检索接口。
pub trait MuseumProvider {
    /// provider 名称。
    fn name(&self) -> &str;
    /// 按关键词检索（最多 `limit` 条）。
    fn search(&self, query: &str, limit: usize) -> Vec<MuseumItem>;
    /// 按 id 取单条。
    fn fetch(&self, id: &str) -> Option<MuseumItem>;
}

/// 内置精选索引（离线确定性数据）。
#[derive(Debug, Clone, Default)]
pub struct CuratedIndex {
    items: Vec<MuseumItem>,
}

impl CuratedIndex {
    /// 内置精选清单（示例数据；真实部署可替换为远程索引 JSON）。
    pub fn curated() -> Self {
        let mk = |id: &str, title: &str, provider: &str, tags: &[&str]| MuseumItem {
            id: id.into(),
            title: title.into(),
            provider: provider.into(),
            license: License::Cc0,
            image_url: format!("https://example.org/{provider}/{id}/full.jpg"),
            thumb_url: format!("https://example.org/{provider}/{id}/thumb.jpg"),
            tags: tags.iter().map(|s| s.to_string()).collect(),
        };
        Self {
            items: vec![
                mk("met.ink-landscape", "Landscape in Ink", "met", &["仙侠", "山水", "ink"]),
                mk("met.bamboo", "Bamboo Study", "met", &["诗词", "植物", "bamboo"]),
                mk("artic.moon-night", "Moonlit Night", "artic", &["古风", "夜景", "moon"]),
                mk("smithsonian.floral", "Floral Ornament", "smithsonian", &["言情", "花卉", "floral"]),
                mk("rijks.wave", "Great Wave Study", "rijksmuseum", &["仙侠", "水波", "wave"]),
                mk("met.geometry", "Geometric Motif", "met", &["商务", "几何", "geometry"]),
            ],
        }
    }

    /// 全部藏品。
    pub fn all(&self) -> &[MuseumItem] {
        &self.items
    }

    /// 按体裁 / 标签筛选（空串返回全部）。
    pub fn for_genre(&self, genre: &str) -> Vec<&MuseumItem> {
        let g = genre.trim();
        if g.is_empty() {
            return self.items.iter().collect();
        }
        self.items
            .iter()
            .filter(|i| i.tags.iter().any(|t| t == g))
            .collect()
    }

    /// 关键词检索（标题或标签包含，大小写不敏感）。
    pub fn search(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.items.iter().take(limit).cloned().collect();
        }
        self.items
            .iter()
            .filter(|i| {
                i.title.to_lowercase().contains(&q)
                    || i.tags.iter().any(|t| t.to_lowercase().contains(&q))
            })
            .take(limit)
            .cloned()
            .collect()
    }

    /// 按 id 取。
    pub fn get(&self, id: &str) -> Option<MuseumItem> {
        self.items.iter().find(|i| i.id == id).cloned()
    }
}

/// 基于内置索引的默认 provider（真实网络接入前的离线实现）。
#[derive(Debug, Clone, Default)]
pub struct StaticMuseumProvider {
    index: CuratedIndex,
}

impl StaticMuseumProvider {
    /// 以精选索引构造。
    pub fn new() -> Self {
        Self {
            index: CuratedIndex::curated(),
        }
    }
}

impl MuseumProvider for StaticMuseumProvider {
    fn name(&self) -> &str {
        "static-curated"
    }
    fn search(&self, query: &str, limit: usize) -> Vec<MuseumItem> {
        self.index.search(query, limit)
    }
    fn fetch(&self, id: &str) -> Option<MuseumItem> {
        self.index.get(id)
    }
}

/// 本地缓存：以资产 id 的稳定 FNV-1a 哈希命名文件，命中即离线复用。
#[derive(Debug, Clone)]
pub struct MuseumCache {
    root: PathBuf,
}

impl MuseumCache {
    /// 以 root 目录打开（不自动建目录，`put` 时创建）。
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 缓存根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 计算某 id 的缓存文件路径（不检查存在性）。
    pub fn path_for(&self, id: &str) -> PathBuf {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in id.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.root.join(format!("{hash:016x}.bin"))
    }

    /// 命中则返回本地路径。
    pub fn get(&self, id: &str) -> Option<PathBuf> {
        let p = self.path_for(id);
        if p.is_file() {
            Some(p)
        } else {
            None
        }
    }

    /// 写入缓存（必要时创建目录）。
    pub fn put(&self, id: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.root)?;
        let p = self.path_for(id);
        std::fs::write(&p, bytes)?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_items_are_cc0() {
        let idx = CuratedIndex::curated();
        assert!(!idx.all().is_empty());
        assert!(idx.all().iter().all(|i| i.license == License::Cc0));
        assert!(idx.all().iter().all(|i| i.commercial_ok()));
    }

    #[test]
    fn genre_lookup_and_search() {
        let idx = CuratedIndex::curated();
        assert!(idx.for_genre("仙侠").len() >= 2);
        let hits = idx.search("moon", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "artic.moon-night");
    }

    #[test]
    fn static_provider_implements_trait() {
        let p = StaticMuseumProvider::new();
        assert_eq!(p.name(), "static-curated");
        assert_eq!(p.search("ink", 3).len(), 1);
        assert!(p.fetch("met.bamboo").is_some());
        assert!(p.fetch("missing").is_none());
    }

    #[test]
    fn cache_put_then_get() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("abf_museum_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = MuseumCache::open(&dir);
        assert!(cache.get("met.bamboo").is_none());
        let p = cache.put("met.bamboo", b"fake-image").unwrap();
        assert!(p.is_file());
        let got = cache.get("met.bamboo").unwrap();
        assert_eq!(std::fs::read(got).unwrap(), b"fake-image");
        // 稳定命名：同一 id 恒同路径。
        assert_eq!(cache.path_for("met.bamboo"), cache.path_for("met.bamboo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
