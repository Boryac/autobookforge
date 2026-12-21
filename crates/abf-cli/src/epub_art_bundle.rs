//! Explicit, create-only handoff of validated EPUB art; the original EPUB is read only.

#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

use crate::authoring_io::Result;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Existing local EPUB. Unvalidated files are never extracted.
    epub: PathBuf,
    /// Fresh bundle directory (atomic no-replace publish on Windows).
    #[arg(long)]
    out: PathBuf,
}

#[cfg(not(windows))]
pub(crate) fn run(args: Args) -> Result<()> {
    let _ = (args.epub, args.out);
    Err("epub-art-bundle requires atomic no-replace directory publishing; only Windows is supported currently".into())
}

#[cfg(windows)]
pub(crate) fn run(args: Args) -> Result<()> {
    use abf_ingest::epub::read_epub_art;
    use serde_json::json;

    let source =
        crate::authoring_io::input(&args.epub).map_err(|e| format!("validate local EPUB: {e}"))?;
    if !source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
    {
        return Err("expected a local .epub file".into());
    }
    let out =
        windows::destination(&args.out).map_err(|e| format!("validate bundle destination: {e}"))?;
    const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
    let fingerprint = || -> Result<String> {
        let bytes = crate::authoring_io::bounded(&source, MAX_ARCHIVE)
            .map_err(|e| format!("read EPUB fingerprint: {e}"))?;
        Ok(abf_ir::content_fingerprint(&bytes))
    };
    let original = fingerprint()?;
    let bundle = read_epub_art(&source).map_err(|e| format!("read EPUB art: {e}"))?;
    if fingerprint()? != original {
        return Err("source changed during art bundle read; retry without editing it".into());
    }
    let book = serde_json::to_vec_pretty(&bundle.book)?;
    let manifest = serde_json::to_vec_pretty(&bundle.manifest)?;
    let mut stage = windows::Stage::new(out.parent().ok_or("missing bundle parent")?)
        .map_err(|e| format!("create bundle staging directory: {e}"))?;
    stage.write(Path::new("book.json"), &book)?;
    stage.write(Path::new("epub-art.json"), &manifest)?;
    stage.make_dir(Path::new("assets"))?;
    stage.make_dir(Path::new("assets/epub"))?;
    for asset in &bundle.assets {
        if !windows::asset_name(&asset.filename) {
            return Err("ingest provided an invalid generated raster filename".into());
        }
        stage.write(
            &Path::new("assets/epub").join(&asset.filename),
            &asset.bytes,
        )?;
    }
    stage.publish(&out)?;
    println!(
        "{}",
        json!({
            "schema_version":1, "bundle":out, "images":bundle.assets.len(),
            "book":"book.json", "manifest":"epub-art.json", "assets":"assets/epub", "source_fingerprint_blake3":original
        })
    );
    Ok(())
}

#[cfg(windows)]
mod windows {
    use std::fs::{self, File};
    use std::io::{self, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::authoring_io::{safe_part, Result};

    pub(super) fn destination(path: &Path) -> Result<PathBuf> {
        let path = std::path::absolute(path)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| safe_part(n) && !n.to_ascii_lowercase().starts_with(".abf-epub-art-stage-"))
            .ok_or("expected a safe new bundle directory name")?;
        let parent = path.parent().ok_or("missing bundle parent")?;
        if !crate::batch::absolute_no_links(parent)?.is_dir() {
            return Err("bundle parent must be an existing ordinary directory".into());
        }
        let out = parent.canonicalize()?.join(name);
        match fs::symlink_metadata(&out) {
            Ok(_) => Err("bundle destination already exists; refusing overwrite".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(out),
            Err(e) => Err(e.into()),
        }
    }

    pub(super) fn asset_name(name: &str) -> bool {
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return false;
        };
        let Some(index) = stem.strip_prefix("image-") else {
            return false;
        };
        safe_part(name)
            && (4..=8).contains(&index.len())
            && index.bytes().all(|b| b.is_ascii_digit())
            && matches!(ext, "png" | "jpg")
    }

    pub(super) struct Stage {
        path: PathBuf,
        files: Vec<PathBuf>,
        directories: Vec<PathBuf>,
        published: bool,
    }

    impl Stage {
        pub(super) fn new(parent: &Path) -> Result<Self> {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..32 {
                let path = parent.join(format!(
                    ".abf-epub-art-stage-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => {
                        return Ok(Self {
                            path,
                            files: Vec::new(),
                            directories: Vec::new(),
                            published: false,
                        })
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                }
            }
            Err("could not reserve a private staging directory".into())
        }

        pub(super) fn make_dir(&mut self, name: &Path) -> Result<()> {
            let path = self.path.join(name);
            fs::create_dir(&path)
                .map_err(|e| format!("create staged directory {}: {e}", name.display()))?;
            self.directories.push(path);
            Ok(())
        }

        pub(super) fn write(&mut self, name: &Path, bytes: &[u8]) -> Result<()> {
            let path = self.path.join(name);
            let mut file = File::create_new(&path)
                .map_err(|e| format!("create staged file {}: {e}", name.display()))?;
            self.files.push(path);
            file.write_all(bytes)
                .map_err(|e| format!("write staged file {}: {e}", name.display()))?;
            file.sync_all()
                .map_err(|e| format!("sync staged file {}: {e}", name.display()))?;
            Ok(())
        }

        pub(super) fn publish(mut self, out: &Path) -> Result<()> {
            move_no_replace(&self.path, out)
                .map_err(|e| format!("publish staged bundle without replacement: {e}"))?;
            self.published = true;
            Ok(())
        }
    }

    impl Drop for Stage {
        fn drop(&mut self) {
            if !self.published {
                // Only clean names this instance created. Never recurse into user paths.
                for path in self.files.iter().rev() {
                    let _ = fs::remove_file(path);
                }
                for path in self.directories.iter().rev() {
                    let _ = fs::remove_dir(path);
                }
                let _ = fs::remove_dir(&self.path);
            }
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
    }

    fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
        let wide = |path: &Path| -> io::Result<Vec<u16>> {
            let mut buffer: Vec<_> = path.as_os_str().encode_wide().collect();
            if buffer.contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "path contains NUL",
                ));
            }
            buffer.push(0);
            Ok(buffer)
        };
        let from = wide(from)?;
        let to = wide(to)?;
        // The same-directory MoveFileW operation does not replace an existing
        // path. The terminated UTF-16 buffers live throughout this native call.
        if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    #[test]
    fn publish_refuses_target_created_after_destination_check() {
        let parent = std::env::temp_dir().join(format!(
            "abf-art-publish-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&parent).unwrap();
        let dest = destination(&parent.join("bundle")).unwrap();
        let mut stage = Stage::new(&parent.canonicalize().unwrap()).unwrap();
        stage.write(Path::new("book.json"), b"book").unwrap();
        let internal = stage.path.clone();
        fs::create_dir(&dest).unwrap();
        assert!(stage.publish(&dest).is_err());
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
        assert!(!internal.exists());
        fs::remove_dir(&dest).unwrap();
        fs::remove_dir(parent).unwrap();
    }
}
