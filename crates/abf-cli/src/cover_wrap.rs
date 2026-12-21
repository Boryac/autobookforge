use abf_export::{render_cover_wrap, render_cover_wrap_with_isbn, CoverPanel, CoverRaster, CoverWrap, CoverWrapSpec, Rgb};
use serde_json::Value;
use std::fs::File;
use std::io::Write;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn number(v: &Value, key: &str) -> Result<u32> {
    v.get(key).and_then(Value::as_u64).and_then(|x| u32::try_from(x).ok())
        .ok_or_else(|| format!("{key} 必须是微米单位的非负整数").into())
}

fn color(v: &Value, key: &str) -> Result<Rgb> {
    let value = v.get(key).and_then(Value::as_str).ok_or_else(|| format!("缺少 {key}"))?;
    let hex = value.strip_prefix('#').ok_or("颜色须是 #RRGGBB")?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("颜色须是 #RRGGBB".into());
    }
    Ok(Rgb(
        u8::from_str_radix(&hex[..2], 16)?,
        u8::from_str_radix(&hex[2..4], 16)?,
        u8::from_str_radix(&hex[4..], 16)?,
    ))
}

fn load_raster(dir: &Path, v: &Value) -> Result<Option<(String, Vec<u8>)>> {
    let name = match v.get("image") {
        None | Some(Value::Null) => return Ok(None),
        Some(value) => value.as_str().ok_or("image 必须是清单目录中的相对路径")?,
    };
    if name.len() > 256 || !name.split('/').all(|part| {
        !part.is_empty() && part != "." && part != ".."
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-. ".contains(&b))
            && !part.starts_with(' ') && !part.ends_with([' ', '.'])
    }) {
        return Err("插图必须采用清单目录下的相对路径".into());
    }
    let ext = name.rsplit_once('.').map(|(_, s)| s.to_ascii_lowercase()).ok_or("缺少插图扩展名")?;
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") { return Err("仅允许本地 PNG/JPEG".into()); }
    let file = dir.join(name).canonicalize()?;
    if !file.starts_with(dir) {
        return Err("插图必须位于清单目录内，不能穿过指向外部的符号链接".into());
    }
    let bytes = crate::picture_book::read_bounded(&file, 16 * 1024 * 1024)?;
    Ok(Some((ext, bytes)))
}

fn panel<'a>(v: &Value, lines: &'a [&'a str], image: Option<&'a (String, Vec<u8>)>) -> Result<CoverPanel<'a>> {
    Ok(CoverPanel {
        background: color(v, "background")?,
        ink: color(v, "ink")?,
        lines,
        image: image.map(|(ext, bytes)| if ext == "png" { CoverRaster::Png(bytes) } else { CoverRaster::Jpeg(bytes) }),
    })
}

fn lines(v: &Value) -> Result<Vec<&str>> {
    let Some(raw) = v.get("lines") else { return Ok(Vec::new()); };
    let arr = raw.as_array().ok_or("lines 必须是文本数组")?;
    if arr.len() > 20 { return Err("每个封面最多 20 行".into()); }
    arr.iter().map(|line| line.as_str().ok_or_else(|| "lines 必须是文本数组".into())).collect()
}

pub(crate) fn dimensions(v: &Value) -> Result<CoverWrapSpec> {
    let spec = v.get("spec").ok_or("缺少 spec 尺寸")?;
    let spec = CoverWrapSpec {
        trim_width_um: number(spec, "trim_width_um")?,
        trim_height_um: number(spec, "trim_height_um")?,
        spine_width_um: number(spec, "spine_width_um")?,
        bleed_um: number(spec, "bleed_um")?,
        safe_inset_um: number(spec, "safe_inset_um")?,
    };
    spec.geometry()?;
    Ok(spec)
}

pub fn export(manifest: &Path, out: &Path, isbn: Option<&str>) -> Result<()> {
    if isbn.is_some_and(|value| value.len() > 64) {
        return Err("ISBN 参数超过 64 字节".into());
    }
    let manifest = manifest.canonicalize()?;
    let dir = manifest.parent().ok_or("清单必须位于一个目录中")?;
    let v: Value = serde_json::from_slice(&crate::picture_book::read_bounded(&manifest, 64 * 1024)?)?;
    let svg = with_wrap(&v, Some(dir), |wrap| {
        Ok(match isbn {
            Some(value) => render_cover_wrap_with_isbn(wrap, value)?,
            None => render_cover_wrap(wrap)?,
        })
    })?;
    File::create_new(out)?.write_all(svg.as_bytes())?;
    Ok(())
}

pub(crate) fn prepare_bound_review(
    v: &Value, met_jpeg: Option<&[u8]>,
) -> Result<abf_export::cover_wrap::PairedReviewCover> {
    with_wrap(v, None, |wrap| Ok(match met_jpeg {
        None => abf_export::cover_wrap::prepare_paired_review_cover(wrap)?,
        Some(bytes) => abf_export::cover_wrap::prepare_paired_review_met70033(wrap, bytes)?,
    }))
}

fn with_wrap<T>(v: &Value, asset_dir: Option<&Path>, f: impl FnOnce(&CoverWrap<'_>) -> Result<T>) -> Result<T> {
    let spec = dimensions(v)?;
    let (front, back, spine) = (
        v.get("front").ok_or("缺少 front 封面")?,
        v.get("back").ok_or("缺少 back 封底")?,
        v.get("spine").ok_or("缺少 spine 书脊")?,
    );
    let front_lines = lines(front)?;
    let back_lines = lines(back)?;
    let (front_art, back_art) = if let Some(dir) = asset_dir {
        (load_raster(dir, front)?, load_raster(dir, back)?)
    } else {
        if [front, back, spine].iter().any(|panel| panel.get("image").is_some_and(|image| !image.is_null())) {
            return Err("paired review ZIP supports solid panels only; cover image paths are not opened".into());
        }
        (None, None)
    };
    let proof = match v.get("show_proof_guides") {
        None => true,
        Some(flag) => flag.as_bool().ok_or("show_proof_guides 必须是布尔值")?,
    };
    let spine_title = match spine.get("title") {
        None => "",
        Some(title) => title.as_str().ok_or("spine.title 必须是文本")?,
    };
    let wrap = CoverWrap {
        spec,
        back: panel(back, &back_lines, back_art.as_ref())?,
        front: panel(front, &front_lines, front_art.as_ref())?,
        spine_background: color(spine, "background")?,
        spine_ink: color(spine, "ink")?,
        spine_title,
        show_proof_guides: proof,
    };
    f(&wrap)
}
