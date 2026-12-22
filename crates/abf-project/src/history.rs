//! 导出历史与不可变快照：每次构建记录快照哈希、产物清单与时间戳，
//! 产物复制到 `.abf-snapshots/<hash>/` 以支持一键回滚（PRD #29 / #36）。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[path = "history_preview.rs"]
pub mod preview;

/// 历史记录文件名（位于输出目录）。
pub const HISTORY_FILE: &str = ".abf-history.json";
/// 快照目录名（位于输出目录）。
pub const SNAPSHOT_DIR: &str = ".abf-snapshots";
/// 历史最多保留条数。
pub const MAX_ENTRIES: usize = 100;

/// 一次导出的历史记录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    /// 不可变快照哈希（内容 + 选项指纹）。
    pub snapshot: String,
    /// Unix 秒级时间戳。
    pub timestamp: u64,
    pub title: String,
    /// 导出格式（epub / pdf）。
    pub formats: Vec<String>,
    /// 产物文件名（相对输出目录）。
    pub files: Vec<String>,
    pub chapters: usize,
    pub blocks: usize,
    pub elapsed_ms: u64,
}

/// 导出历史。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportHistory {
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 读取输出目录下的历史（不存在或损坏时返回空历史）。
pub fn load_history(out_dir: &Path) -> ExportHistory {
    let path = out_dir.join(HISTORY_FILE);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// 保存历史到输出目录。
pub fn save_history(out_dir: &Path, history: &ExportHistory) -> std::io::Result<()> {
    let path = out_dir.join(HISTORY_FILE);
    let json = serde_json::to_string_pretty(history)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(path, json)
}

/// 记录一次导出：归档产物快照并追加历史（最新在前，最多保留 [`MAX_ENTRIES`] 条）。
pub fn record_export(
    out_dir: &Path,
    mut entry: HistoryEntry,
    files: &[PathBuf],
) -> std::io::Result<()> {
    if entry.timestamp == 0 {
        entry.timestamp = now_unix();
    }
    let snap_dir = out_dir.join(SNAPSHOT_DIR).join(&entry.snapshot);
    std::fs::create_dir_all(&snap_dir)?;
    for f in files {
        if f.is_file() {
            if let Some(name) = f.file_name() {
                let _ = std::fs::copy(f, snap_dir.join(name));
            }
        }
    }
    let mut history = load_history(out_dir);
    history.entries.retain(|e| e.snapshot != entry.snapshot);
    history.entries.insert(0, entry);
    history.entries.truncate(MAX_ENTRIES);
    save_history(out_dir, &history)
}

/// 按快照哈希查找历史记录。
pub fn find_entry<'a>(history: &'a ExportHistory, snapshot: &str) -> Option<&'a HistoryEntry> {
    history.entries.iter().find(|e| e.snapshot == snapshot)
}

/// 回滚到指定快照：把 `.abf-snapshots/<hash>/` 中的产物复制回输出目录，返回已恢复文件。
pub fn restore_snapshot(out_dir: &Path, snapshot: &str) -> std::io::Result<Vec<PathBuf>> {
    let snap_dir = out_dir.join(SNAPSHOT_DIR).join(snapshot);
    if !snap_dir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("快照不存在: {snapshot}"),
        ));
    }
    let mut restored = Vec::new();
    for item in std::fs::read_dir(&snap_dir)? {
        let item = item?;
        if item.file_type()?.is_file() {
            let dest = out_dir.join(item.file_name());
            std::fs::copy(item.path(), &dest)?;
            restored.push(dest);
        }
    }
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_out(tag: &str) -> PathBuf {
        let mut d = std::env::temp_dir();
        d.push(format!("abf_hist_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn record_and_restore_roundtrip() {
        let out = temp_out("roundtrip");
        let epub = out.join("book.epub");
        std::fs::write(&epub, b"v1").unwrap();
        let entry = HistoryEntry {
            snapshot: "snap-v1".into(),
            timestamp: 0,
            title: "测试书".into(),
            formats: vec!["epub".into()],
            files: vec!["book.epub".into()],
            chapters: 1,
            blocks: 2,
            elapsed_ms: 5,
        };
        record_export(&out, entry, std::slice::from_ref(&epub)).unwrap();
        let h = load_history(&out);
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].snapshot, "snap-v1");
        assert!(h.entries[0].timestamp > 0);
        assert!(out.join(SNAPSHOT_DIR).join("snap-v1").join("book.epub").is_file());

        // 新版本覆盖产物后回滚。
        std::fs::write(&epub, b"v2").unwrap();
        let restored = restore_snapshot(&out, "snap-v1").unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(std::fs::read(&epub).unwrap(), b"v1");

        assert!(restore_snapshot(&out, "missing").is_err());
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn same_snapshot_replaces_previous_entry() {
        let out = temp_out("dedup");
        let epub = out.join("book.epub");
        std::fs::write(&epub, b"x").unwrap();
        for _ in 0..2 {
            record_export(
                &out,
                HistoryEntry {
                    snapshot: "same".into(),
                    timestamp: 0,
                    title: "书".into(),
                    formats: vec!["epub".into()],
                    files: vec!["book.epub".into()],
                    chapters: 1,
                    blocks: 1,
                    elapsed_ms: 1,
                },
                std::slice::from_ref(&epub),
            )
            .unwrap();
        }
        let h = load_history(&out);
        assert_eq!(h.entries.len(), 1);
        let _ = std::fs::remove_dir_all(&out);
    }
}
