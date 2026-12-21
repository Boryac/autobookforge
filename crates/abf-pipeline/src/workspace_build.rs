//! Path-scoped, read-only inputs for a member build.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::PipelineError;

fn reject(path: &Path) -> PipelineError {
    PipelineError::UnsafeWorkspacePath(path.to_path_buf())
}

fn linklike(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes directory junctions and other traversal-capable reparse points.
        return meta.file_attributes() & 0x400 != 0;
    }
    #[cfg(not(windows))]
    false
}

pub(crate) fn input(
    member_base: &Path,
    workspace_base: Option<&Path>,
    relative: &str,
) -> Result<PathBuf, PipelineError> {
    let configured = Path::new(relative);
    let full = member_base.join(configured);
    let Some(root) = workspace_base else {
        return Ok(full);
    };
    if configured.is_absolute()
        || configured
            .components()
            .any(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
    {
        return Err(reject(configured));
    }
    let actual = fs::canonicalize(&full)?;
    if !actual.starts_with(root) || !actual.is_file() {
        return Err(reject(&full));
    }
    Ok(actual)
}

/// Ensure the generated output/cache tree has no existing link redirecting writes.
/// Missing subdirectories are left for the standard build to create.
pub(crate) fn output(member_base: &Path, book_id: &str) -> Result<PathBuf, PipelineError> {
    let mut existing = member_base.to_path_buf();
    for component in [
        "output".to_owned(),
        "workspace".to_owned(),
        format!("book-{book_id}"),
    ] {
        existing.push(component);
        match fs::symlink_metadata(&existing) {
            Ok(meta) if linklike(&meta) || !meta.is_dir() => return Err(reject(&existing)),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    if existing.exists() {
        let mut directories = vec![existing.clone()];
        let mut seen = 0;
        while let Some(dir) = directories.pop() {
            for entry in fs::read_dir(&dir)? {
                let path = entry?.path();
                let meta = fs::symlink_metadata(&path)?;
                seen += 1;
                if seen > 20_000 || linklike(&meta) || !(meta.is_file() || meta.is_dir()) {
                    return Err(reject(&path));
                }
                if meta.is_dir() {
                    directories.push(path);
                }
            }
        }
    }
    Ok(existing)
}
