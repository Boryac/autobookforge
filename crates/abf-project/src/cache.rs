//! 章节级增量编译缓存（Blake3 指纹）。
//!
//! [`IncrementalCache`] 在缓存目录维护 `abf-cache.json` 清单：记录每个章节键
//! 对应的内容指纹与产物路径。指纹不变且产物存在即视为“新鲜”，可跳过重编，
//! 从而实现增量构建。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ProjectError;

/// 缓存清单文件名。
pub const CACHE_FILE: &str = "abf-cache.json";

/// 单条缓存记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheEntry {
    /// 内容 blake3 指纹（hex）。
    pub fingerprint: String,
    /// 产物相对路径。
    pub output: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheManifest {
    version: u32,
    entries: BTreeMap<String, CacheEntry>,
}

/// 增量缓存。
#[derive(Debug)]
pub struct IncrementalCache {
    dir: PathBuf,
    manifest: CacheManifest,
    hits: usize,
    misses: usize,
}

impl IncrementalCache {
    /// 打开（或初始化）缓存目录。
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, ProjectError> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(CACHE_FILE);
        let manifest = if path.is_file() {
            let s = std::fs::read_to_string(&path)?;
            serde_json::from_str(&s).map_err(|e| ProjectError::Cache(e.to_string()))?
        } else {
            CacheManifest {
                version: 1,
                entries: BTreeMap::new(),
            }
        };
        Ok(Self {
            dir,
            manifest,
            hits: 0,
            misses: 0,
        })
    }

    /// 计算内容指纹（与 abf-ir 一致）。
    pub fn fingerprint(bytes: &[u8]) -> String {
        abf_ir::content_fingerprint(bytes)
    }

    /// 判断某键在给定指纹下是否新鲜（指纹一致且产物存在）。
    pub fn is_fresh(&mut self, key: &str, fingerprint: &str) -> bool {
        let fresh = self
            .manifest
            .entries
            .get(key)
            .map(|e| {
                e.fingerprint == fingerprint
                    && !e.output.is_empty()
                    && self.dir.join(&e.output).is_file()
            })
            .unwrap_or(false);
        if fresh {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        fresh
    }

    /// 记录 / 更新一条缓存。
    pub fn mark(
        &mut self,
        key: impl Into<String>,
        fingerprint: impl Into<String>,
        output: impl Into<String>,
    ) {
        self.manifest.entries.insert(
            key.into(),
            CacheEntry {
                fingerprint: fingerprint.into(),
                output: output.into(),
            },
        );
    }

    /// 落盘缓存清单。
    pub fn save(&self) -> Result<(), ProjectError> {
        let s = serde_json::to_string_pretty(&self.manifest)
            .map_err(|e| ProjectError::Cache(e.to_string()))?;
        std::fs::write(self.dir.join(CACHE_FILE), s)?;
        Ok(())
    }

    /// 命中计数。
    pub fn hits(&self) -> usize {
        self.hits
    }

    /// 未命中计数。
    pub fn misses(&self) -> usize {
        self.misses
    }

    /// 记录条数。
    pub fn len(&self) -> usize {
        self.manifest.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.manifest.entries.is_empty()
    }

    /// 查询记录。
    pub fn entry(&self, key: &str) -> Option<&CacheEntry> {
        self.manifest.entries.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let mut d = std::env::temp_dir();
        d.push(format!("abf_cache_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn fingerprint_stable_and_distinct() {
        assert_eq!(
            IncrementalCache::fingerprint(b"abc"),
            IncrementalCache::fingerprint(b"abc")
        );
        assert_ne!(
            IncrementalCache::fingerprint(b"abc"),
            IncrementalCache::fingerprint(b"abd")
        );
    }

    #[test]
    fn freshness_requires_matching_fp_and_output() {
        let dir = tmp("fresh");
        let mut c = IncrementalCache::open(&dir).unwrap();
        std::fs::write(dir.join("out.epub"), b"x").unwrap();

        let fp = IncrementalCache::fingerprint(b"chapter1");
        // 未记录 → 不新鲜
        assert!(!c.is_fresh("ch1", &fp));
        c.mark("ch1", &fp, "out.epub");
        // 指认一致且产物存在 → 新鲜
        assert!(c.is_fresh("ch1", &fp));
        // 指纹变化 → 不新鲜
        assert!(!c.is_fresh("ch1", "deadbeef"));

        c.save().unwrap();
        // 重新打开应保留记录
        let c2 = IncrementalCache::open(&dir).unwrap();
        assert_eq!(c2.entry("ch1").unwrap().fingerprint, fp);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_and_reloads() {
        let dir = tmp("reload");
        {
            let mut c = IncrementalCache::open(&dir).unwrap();
            c.mark("a", "111", "a.epub");
            c.save().unwrap();
        }
        let c = IncrementalCache::open(&dir).unwrap();
        assert_eq!(c.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
