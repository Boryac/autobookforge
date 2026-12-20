//! 阅读器兼容性矩阵（PRD #25）：按书稿实际使用的版式特性 × 主流阅读器给出
//! 通过 / 警告 / 不兼容判定，供导出前逐项定位诊断。

use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};

/// 单格兼容状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompatStatus {
    Pass,
    Warn,
    Fail,
}

impl CompatStatus {
    /// 简短标记（CLI / 表格用）。
    pub fn tag(self) -> &'static str {
        match self {
            CompatStatus::Pass => "OK",
            CompatStatus::Warn => "WARN",
            CompatStatus::Fail => "FAIL",
        }
    }
}

/// 阅读器画像。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderProfile {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
}

/// 单格判定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatCell {
    pub status: CompatStatus,
    pub note: String,
}

/// 特性 × 阅读器 的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatRow {
    pub feature: String,
    pub label_zh: String,
    pub label_en: String,
    pub cells: Vec<CompatCell>,
}

/// 兼容性矩阵。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatMatrix {
    pub readers: Vec<ReaderProfile>,
    pub rows: Vec<CompatRow>,
    pub passed: usize,
    pub warned: usize,
    pub failed: usize,
}

/// 书稿 / 版式使用的特性开关。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FeatureFlags {
    pub vertical: bool,
    pub ruby: bool,
    pub footnotes: bool,
    pub verse: bool,
    pub semantic_blocks: bool,
    pub bilingual: bool,
    pub multi_column: bool,
    pub custom_fonts: bool,
}

impl FeatureFlags {
    /// 从书稿内容探测特性（vertical / multi_column / custom_fonts 由调用方按模板补充）。
    pub fn detect(book: &Book) -> Self {
        let mut f = FeatureFlags::default();
        for ch in &book.chapters {
            for b in &ch.blocks {
                match b.kind {
                    BlockKind::Verse => f.verse = true,
                    BlockKind::Dialogue
                    | BlockKind::StageDirection
                    | BlockKind::Exercise
                    | BlockKind::KnowledgeBox
                    | BlockKind::Sidebar => f.semantic_blocks = true,
                    _ => {}
                }
                if b.translation.is_some() {
                    f.bilingual = true;
                }
                let t = b.text.as_str();
                if t.starts_with("注：") || t.starts_with("注:") || t.contains("[^") {
                    f.footnotes = true;
                }
                if !f.ruby && looks_ruby(t) {
                    f.ruby = true;
                }
            }
        }
        f
    }
}

fn looks_ruby(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            let mut j = i + 1;
            let mut latin = false;
            while j < bytes.len() && bytes[j] != b')' {
                if bytes[j].is_ascii_alphabetic() {
                    latin = true;
                }
                j += 1;
            }
            if j < bytes.len() && latin && text[..i].chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
                return true;
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

fn readers() -> Vec<ReaderProfile> {
    let table = [
        ("kindle", "Kindle", "Kindle"),
        ("apple-books", "Apple Books", "Apple Books"),
        ("wechat-read", "微信读书", "WeChat Read"),
        ("jd-read", "京东读书", "JD Read"),
        ("ireader", "掌阅 iReader", "iReader"),
    ];
    table
        .iter()
        .map(|(id, zh, en)| ReaderProfile {
            id: (*id).to_string(),
            name_zh: (*zh).to_string(),
            name_en: (*en).to_string(),
        })
        .collect()
}

fn status_for(feature: &str, reader: &str) -> (CompatStatus, &'static str) {
    use CompatStatus::{Pass, Warn};
    match (feature, reader) {
        ("vertical", "kindle") => (Warn, "部分固件对竖排支持有限，建议检查样张"),
        ("footnotes", "kindle") => (Warn, "旧固件以章末注形式展示，弹窗注体验不一致"),
        ("footnotes", "wechat-read") => (Warn, "弹窗注依赖阅读器版本"),
        ("multi_column", "kindle") => (Warn, "多栏可能被重排为单栏"),
        ("multi_column", "wechat-read") => (Warn, "多栏在手机端可能被重排"),
        ("multi_column", "jd-read") => (Warn, "多栏在手机端可能被重排"),
        ("custom_fonts", "kindle") => (Warn, "阅读器可替换内置字体，字形以设备为准"),
        (_, _) => (Pass, "支持"),
    }
}

fn feature_label(feature: &str) -> (&'static str, &'static str) {
    match feature {
        "epub3" => ("EPUB 3.3 基础结构", "EPUB 3.3 baseline"),
        "vertical" => ("中文竖排 Vertical-RL", "Vertical-RL"),
        "ruby" => ("注音 Ruby", "Ruby annotations"),
        "footnotes" => ("脚注 / 尾注", "Footnotes / endnotes"),
        "verse" => ("诗行组按行排布", "Verse line breaks"),
        "semantic_blocks" => ("语义块（对白 / 习题 / 知识点框 / 旁注）", "Semantic blocks"),
        "bilingual" => ("双语对照", "Bilingual pairing"),
        "multi_column" => ("多栏流式（column-count）", "Multi-column flow"),
        "custom_fonts" => ("自定义字体族", "Custom font stacks"),
        _ => ("其它", "Other"),
    }
}

/// 生成兼容性矩阵（只列出书稿实际用到的特性；`epub3` 恒列出）。
pub fn analyze(book: &Book, flags: FeatureFlags) -> CompatMatrix {
    let readers = readers();
    let mut used: Vec<&'static str> = vec!["epub3"];
    if flags.vertical {
        used.push("vertical");
    }
    if flags.ruby {
        used.push("ruby");
    }
    if flags.footnotes {
        used.push("footnotes");
    }
    if flags.verse {
        used.push("verse");
    }
    if flags.semantic_blocks {
        used.push("semantic_blocks");
    }
    if flags.bilingual {
        used.push("bilingual");
    }
    if flags.multi_column {
        used.push("multi_column");
    }
    if flags.custom_fonts {
        used.push("custom_fonts");
    }
    // 空书也给出一行基线说明。
    let _ = book;

    let mut rows = Vec::with_capacity(used.len());
    let (mut passed, mut warned, mut failed) = (0usize, 0usize, 0usize);
    for feature in used {
        let (zh, en) = feature_label(feature);
        let mut cells = Vec::with_capacity(readers.len());
        for r in &readers {
            let (status, note) = status_for(feature, &r.id);
            match status {
                CompatStatus::Pass => passed += 1,
                CompatStatus::Warn => warned += 1,
                CompatStatus::Fail => failed += 1,
            }
            cells.push(CompatCell {
                status,
                note: note.to_string(),
            });
        }
        rows.push(CompatRow {
            feature: feature.to_string(),
            label_zh: zh.to_string(),
            label_en: en.to_string(),
            cells,
        });
    }
    CompatMatrix {
        readers,
        rows,
        passed,
        warned,
        failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn sample() -> Book {
        let mut b = Book::new(BookMeta {
            title: "兼容性测试".into(),
            ..Default::default()
        });
        let mut ch = Chapter::new("c0", "第一章");
        ch.push(Block::heading(2, "第一章"));
        ch.push(Block::paragraph("注：这是一个脚注。"));
        ch.push(Block::verse(["白日依山尽", "黄河入海流"]));
        ch.push(Block::exercise("【习题】仿写。"));
        b.push(ch);
        b
    }

    #[test]
    fn detects_features_from_content() {
        let f = FeatureFlags::detect(&sample());
        assert!(f.footnotes);
        assert!(f.verse);
        assert!(f.semantic_blocks);
        assert!(!f.bilingual);
        assert!(!f.vertical);
    }

    #[test]
    fn matrix_lists_used_features_for_all_readers() {
        let book = sample();
        let mut flags = FeatureFlags::detect(&book);
        flags.vertical = true;
        let m = analyze(&book, flags);
        assert_eq!(m.readers.len(), 5);
        let features: Vec<&str> = m.rows.iter().map(|r| r.feature.as_str()).collect();
        assert_eq!(features, vec!["epub3", "vertical", "footnotes", "verse", "semantic_blocks"]);
        for row in &m.rows {
            assert_eq!(row.cells.len(), 5);
        }
        // 竖排在 Kindle 上给出警告。
        let v = m.rows.iter().find(|r| r.feature == "vertical").unwrap();
        assert_eq!(v.cells[0].status, CompatStatus::Warn);
        assert_eq!(v.cells[1].status, CompatStatus::Pass);
        assert_eq!(m.failed, 0);
        assert!(m.warned >= 2);
        assert!(m.passed > 0);
    }

    #[test]
    fn empty_book_yields_baseline_row() {
        let book = Book::new(BookMeta::default());
        let m = analyze(&book, FeatureFlags::detect(&book));
        assert_eq!(m.rows.len(), 1);
        assert_eq!(m.rows[0].feature, "epub3");
        assert!(m.rows[0].cells.iter().all(|c| c.status == CompatStatus::Pass));
    }
}
