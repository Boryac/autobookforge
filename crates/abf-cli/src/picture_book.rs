use abf_ir::{Book, BookMeta};
use abf_layout::picture_book::PictureBookPage;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

const MAX_MANIFEST: usize = 2 * 1024 * 1024;
const MAX_PAGES: usize = 512;
const MAX_IMAGE: usize = 16 * 1024 * 1024;
const MAX_TOTAL_IMAGES: usize = 128 * 1024 * 1024;

pub(crate) fn read_bounded(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "输入必须是普通文件"));
    }
    let mut body = Vec::new();
    File::open(path)?.take((limit + 1) as u64).read_to_end(&mut body)?;
    if body.len() > limit {
        return Err(io::Error::new(ErrorKind::InvalidData, format!("输入超出 {limit} 字节：{}", path.display())));
    }
    Ok(body)
}

pub fn export(manifest: &Path, out: &Path) -> Result<abf_export::EpubReport, Box<dyn std::error::Error>> {
    let manifest = manifest.canonicalize()?;
    let dir = manifest.parent().ok_or("清单必须位于一个目录中")?;
    let value: serde_json::Value = serde_json::from_slice(&read_bounded(&manifest, MAX_MANIFEST)?)?;
    let book: BookMeta = serde_json::from_value(value.get("book").ok_or("缺少 book 元数据")?.clone())?;
    if book.title.trim().is_empty() {
        return Err("缺少 book.title".into());
    }
    let values = value.get("pages").and_then(serde_json::Value::as_array).ok_or("缺少 pages 数组")?;
    if values.is_empty() || values.len() > MAX_PAGES {
        return Err(format!("绘本须包含 1–{MAX_PAGES} 页").into());
    }
    let mut pages = Vec::with_capacity(values.len());
    let mut assets = BTreeMap::new();
    let mut remaining = MAX_TOTAL_IMAGES;
    for (index, item) in values.iter().enumerate() {
        let page: PictureBookPage = serde_json::from_value(item.clone())?;
        page.validate().map_err(|err| format!("第 {} 页：{err}", index + 1))?;
        let name = &page.illustration.asset_path;
        if !assets.contains_key(name) {
            // The renderer validates relative paths; check junctions/symlinks against the
            // resolved manifest directory before opening any image.
            let asset = dir.join(name).canonicalize()?;
            if !asset.starts_with(dir) {
                return Err(format!("插图必须位于清单目录中：{name}").into());
            }
            let data = read_bounded(&asset, MAX_IMAGE.min(remaining))?;
            remaining -= data.len();
            assets.insert(name.clone(), data);
        }
        pages.push(page);
    }
    Ok(abf_export::export_picture_book(&Book::new(book), &pages, &assets, out)?)
}
