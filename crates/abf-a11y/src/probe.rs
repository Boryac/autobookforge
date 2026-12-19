//! EPUB 探针：解包 `.epub`，抽取可达性相关事实（语言、spine、导航、图片 alt、标题层级、
//! schema.org 元数据），供规则引擎判定。纯读取，不修改产物。

use std::fs::File;
use std::io::Read;
use std::path::Path;

use abf_ir::Book;
use zip::ZipArchive;

use crate::A11yError;

/// EPUB 可达性探针结果。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EpubProbe {
    /// `dc:language`。
    pub language: Option<String>,
    /// spine 项数。
    pub spine_len: usize,
    /// 是否存在 Navigation Document。
    pub nav_present: bool,
    /// 章节 XHTML 数量。
    pub chapter_count: usize,
    /// 每个章节是否都有非空 `<title>`。
    pub all_titles_present: bool,
    /// 图片总数。
    pub image_count: usize,
    /// 缺少 `alt` 的图片数。
    pub images_without_alt: usize,
    /// 出现的标题层级（按章顺序展平）。
    pub heading_levels: Vec<u8>,
    /// 已存在的 schema.org 元数据属性。
    pub accessibility_meta: Vec<String>,
    /// 缺失的要求元数据属性。
    pub missing_meta: Vec<String>,
}

const REQUIRED_META: &[&str] = &[
    "schema:accessMode",
    "schema:accessibilityFeature",
    "schema:accessibilitySummary",
    "dcterms:conformsTo",
];

impl EpubProbe {
    /// 探针空结果（无 EPUB 时）。
    pub fn none() -> Self {
        Self::default()
    }

    /// 解包并分析 EPUB。
    pub fn inspect(path: impl AsRef<Path>) -> Result<Self, A11yError> {
        let file = File::open(path)?;
        let mut archive =
            ZipArchive::new(file).map_err(|e| A11yError::Epub(e.to_string()))?;

        let names: Vec<String> = archive
            .file_names()
            .filter_map(|r| r.ok())
            .map(|c| c.into_owned())
            .collect();

        let opf_name = names
            .iter()
            .find(|n| n.ends_with("content.opf"))
            .cloned()
            .ok_or_else(|| A11yError::Epub("EPUB 缺少 content.opf".into()))?;
        let opf = read_named(&mut archive, &opf_name)?;

        let language = extract_between(&opf, "<dc:language>", "</dc:language>")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let spine_len = opf.matches("<itemref").count();
        let nav_present = names.iter().any(|n| n.ends_with("nav.xhtml"));

        let chapter_files: Vec<String> = names
            .iter()
            .filter(|n| n.contains("/text/") && n.ends_with(".xhtml"))
            .cloned()
            .collect();

        let mut all_titles_present = true;
        let mut image_count = 0usize;
        let mut images_without_alt = 0usize;
        let mut heading_levels = Vec::new();

        for name in &chapter_files {
            let xhtml = read_named(&mut archive, name)?;
            if extract_between(&xhtml, "<title>", "</title>")
                .map(|t| t.trim().is_empty())
                .unwrap_or(true)
            {
                all_titles_present = false;
            }
            let (cnt, no_alt) = analyze_images(&xhtml);
            image_count += cnt;
            images_without_alt += no_alt;
            collect_headings(&xhtml, &mut heading_levels);
        }

        let accessibility_meta: Vec<String> = REQUIRED_META
            .iter()
            .filter(|m| opf.contains(&format!("property=\"{m}\"")))
            .map(|m| m.to_string())
            .collect();
        let missing_meta: Vec<String> = REQUIRED_META
            .iter()
            .filter(|m| !opf.contains(&format!("property=\"{m}\"")))
            .map(|m| m.to_string())
            .collect();

        Ok(EpubProbe {
            language,
            spine_len,
            nav_present,
            chapter_count: chapter_files.len(),
            all_titles_present,
            image_count,
            images_without_alt,
            heading_levels,
            accessibility_meta,
            missing_meta,
        })
    }

    /// 由内存中的 EPUB 字节分析（测试 / 流式场景）。
    pub fn inspect_bytes(bytes: &[u8]) -> Result<Self, A11yError> {
        let mut tmp = std::env::temp_dir();
        tmp.push(format!("abf_a11y_probe_{}_{}.epub", std::process::id(), bytes.len()));
        std::fs::write(&tmp, bytes)?;
        let result = Self::inspect(&tmp);
        let _ = std::fs::remove_file(&tmp);
        result
    }
}

fn read_named<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<String, A11yError> {
    let mut f = archive
        .by_name(name)
        .map_err(|e| A11yError::Epub(format!("读取 {name} 失败: {e}")))?;
    let mut s = String::new();
    f.read_to_string(&mut s)?;
    Ok(s)
}

fn extract_between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let rest = &text[start..];
    let end = rest.find(close)?;
    Some(rest[..end].to_string())
}

/// 统计 `<img>` 数量与缺 `alt` 数量。
fn analyze_images(xhtml: &str) -> (usize, usize) {
    let mut count = 0;
    let mut without_alt = 0;
    let mut rest = xhtml;
    while let Some(pos) = rest.find("<img") {
        count += 1;
        let after = &rest[pos..];
        let end = after.find('>').map(|e| e + 1).unwrap_or(after.len());
        let tag = &after[..end];
        if !tag.contains("alt=") {
            without_alt += 1;
        }
        rest = &after[end..];
    }
    (count, without_alt)
}

fn collect_headings(xhtml: &str, out: &mut Vec<u8>) {
    let bytes = xhtml.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'h' && (b'1'..=b'6').contains(&bytes[i + 2]) {
            out.push(bytes[i + 2] - b'0');
            i += 3;
        } else {
            i += 1;
        }
    }
}

/// 由 Book 估算标题层级（无 EPUB 时使用）。
pub fn book_heading_levels(book: &Book) -> Vec<u8> {
    use abf_ir::BlockKind;
    let mut levels = Vec::new();
    for ch in &book.chapters {
        for b in &ch.blocks {
            if let BlockKind::Heading { level } = b.kind {
                levels.push(level);
            }
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_images_and_headings() {
        let html = r#"<h2>t</h2><img src="a.png" alt="描述"/><img src="b.png"/>"#;
        assert_eq!(analyze_images(html), (2, 1));
        let mut h = Vec::new();
        collect_headings(html, &mut h);
        assert_eq!(h, vec![2]);
    }

    #[test]
    fn extract_between_works() {
        let s = "<dc:language>zh-CN</dc:language>";
        assert_eq!(
            extract_between(s, "<dc:language>", "</dc:language>").as_deref(),
            Some("zh-CN")
        );
    }
}
