//! Bounded local files for authored proof commands.

use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) fn input(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    if !crate::batch::absolute_no_links(&path)?.is_file() {
        return Err("expected a regular local input file".into());
    }
    Ok(path.canonicalize()?)
}

pub(crate) fn out(path: &Path, extension: &str) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("missing output filename")?;
    if !safe_part(name)
        || !Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return Err(format!("output must be a new .{extension} filename").into());
    }
    let parent = path.parent().ok_or("output parent is missing")?;
    if !crate::batch::absolute_no_links(parent)?.is_dir() {
        return Err("output parent must already be an ordinary directory".into());
    }
    let path = parent.canonicalize()?.join(name);
    match fs::symlink_metadata(&path) {
        Ok(_) => Err("output already exists; refusing overwrite".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(path),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn safe_part(name: &str) -> bool {
    let device = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 256
        && name != "."
        && name != ".."
        && name.trim() == name
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:<>?*|\"".contains(c))
        && !matches!(
            device.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|p| {
            device.strip_prefix(p).is_some_and(|suffix| {
                (suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit())
                    || matches!(suffix, "¹" | "²" | "³")
            })
        })
}

pub(crate) fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("authored input exceeds size limit".into());
    }
    Ok(bytes)
}

pub(crate) fn object(value: &Value, keys: &[&str]) -> Result<()> {
    let actual = value.as_object().ok_or("expected JSON object")?;
    if actual.len() != keys.len() || keys.iter().any(|key| !actual.contains_key(*key)) {
        return Err(format!("expected JSON fields: {}", keys.join(", ")).into());
    }
    Ok(())
}

pub(crate) struct EpubStage(PathBuf);

impl EpubStage {
    pub(crate) fn new(parent: &Path) -> Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let path = parent.join(format!(
                ".abf-editorial-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err("unable to reserve editorial EPUB staging directory".into())
    }
    pub(crate) fn path(&self) -> PathBuf {
        self.0.join("edition.epub")
    }
}
impl Drop for EpubStage {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path());
        let _ = fs::remove_dir(&self.0);
    }
}
