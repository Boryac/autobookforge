//! Narrow Windows local card I/O; never interprets paths inside a card.
use std::path::Path;

use super::BatchContentError;

/// Read a caller-selected ordinary file, with no writer sharing or reparse parents.
pub fn read_review_round_file(selected: &Path, cap: u64) -> Result<Vec<u8>, BatchContentError> {
    #[cfg(not(windows))]
    {
        let _ = (selected, cap);
        Err(BatchContentError::UnsupportedVolume)
    }
    #[cfg(windows)]
    {
        use std::io::Read;
        use super::{check_local_selection, open_ordinary_read, recovery_windows};
        if cap == 0 || cap > 128 * super::MIB as u64 { return Err(BatchContentError::InputLimit); }
        let path = check_local_selection(selected)?;
        let parent = path.parent().ok_or(BatchContentError::UnsafeProject)?;
        let pins = recovery_windows::pin_dirs(parent)?;
        recovery_windows::require_ntfs(pins.last().ok_or(BatchContentError::UnsafeProject)?)?;
        let (mut file, length) = open_ordinary_read(&path, cap)?;
        let mut bytes = Vec::with_capacity(length as usize);
        (&mut file).take(cap + 1).read_to_end(&mut bytes).map_err(|_| BatchContentError::ArtifactChanged)?;
        if bytes.len() as u64 != length || length == 0 { return Err(BatchContentError::ArtifactChanged); }
        Ok(bytes)
    }
}

/// Create only one fresh local .json card; a pre-existing destination is never replaced.
pub fn write_review_round_card(destination: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(not(windows))]
    {
        let _ = (destination, bytes);
        Err(BatchContentError::UnsupportedVolume.into())
    }
    #[cfg(windows)]
    {
        use std::io::{self, Write};
        use super::{check_local_selection, ordinary_name, recovery_windows};
        if bytes.is_empty() || bytes.len() > 32 * 1024 { return Err(BatchContentError::InputLimit.into()); }
        let path = check_local_selection(destination)?;
        let name = path.file_name().filter(|name| ordinary_name(name))
            .filter(|n| n.to_str().and_then(|s| s.strip_suffix(".json")).is_some_and(|stem| !stem.is_empty()))
            .ok_or("review card destination needs a safe new .json filename")?;
        let parent = path.parent().ok_or("review card destination parent is missing")?;
        let pins = recovery_windows::pin_dirs(parent)?;
        recovery_windows::require_ntfs(pins.last().ok_or(BatchContentError::OutputUnavailable)?)?;
        let parent = parent.canonicalize().map_err(|_| "review card destination parent could not be resolved")?;
        let target = parent.join(name);
        match std::fs::symlink_metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Ok(_) => return Err("review card destination already exists; refusing overwrite".into()),
            Err(_) => return Err("review card destination cannot be inspected or safely created".into()),
        }
        let mut stage = recovery_windows::Stage::new(&parent)
            .map_err(|_| "could not create the review card's exclusive local staging file")?;
        stage.file.write_all(bytes).map_err(|_| "could not write the review card's local staging file")?;
        stage.commit(&target).map_err(|_| "could not commit the review card without overwriting an existing file")?;
        Ok(())
    }
}
