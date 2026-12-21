//! Create one separate copy of the exact recent Studio trial EPUB; not a publication step.
use std::path::{Path, PathBuf};

use super::{ArtifactSeal, BatchContentError};

pub struct StudioTrialArtifact {
    #[cfg(windows)]
    source: PathBuf,
    #[cfg(windows)]
    artifact: ArtifactSeal,
}

#[cfg(windows)]
fn complete(source: &Path) -> Result<(), BatchContentError> {
    match std::fs::symlink_metadata(source.join("INCOMPLETE")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(BatchContentError::ArtifactChanged),
    }
}

impl StudioTrialArtifact {
    /// Called only with the current native fresh Local Quality trial result, not arbitrary IPC paths.
    pub fn retain(output: &Path, epub: &Path) -> Result<Self, BatchContentError> {
        #[cfg(not(windows))]
        {
            let _ = (output, epub);
            Err(BatchContentError::UnsupportedVolume)
        }
        #[cfg(windows)]
        {
            use super::{check_local_selection, measure_epub, recovery_windows};
            let source = check_local_selection(output)?;
            let pins = recovery_windows::pin_dirs(&source)?;
            recovery_windows::require_ntfs(pins.last().ok_or(BatchContentError::UnsafeProject)?)?;
            let source = source.canonicalize().map_err(|_| BatchContentError::UnsafeProject)?;
            if source.parent().and_then(Path::file_name).and_then(|n| n.to_str()) != Some("local-quality") {
                return Err(BatchContentError::UnsafeProject);
            }
            let epub = check_local_selection(epub)?;
            let name = epub.file_name().and_then(|n| n.to_str())
                .filter(|n| n.ends_with("-sample.epub"))
                .ok_or(BatchContentError::ArtifactChanged)?;
            if epub.parent() != Some(source.as_path()) {
                return Err(BatchContentError::UnsafeProject);
            }
            complete(&source)?;
            let artifact = measure_epub(&source, name, &mut std::io::sink(), 128 * super::MIB as u64)?;
            complete(&source)?;
            Ok(Self { source, artifact })
        }
    }

    /// Pin the source and destination, recheck the exact held bytes as they
    /// stream into scratch space, then atomically publish without replacement.
    pub fn copy_to(&self, destination: &Path) -> Result<(PathBuf, ArtifactSeal), BatchContentError> {
        #[cfg(not(windows))]
        {
            let _ = destination;
            Err(BatchContentError::UnsupportedVolume)
        }
        #[cfg(windows)]
        {
            use super::{check_local_selection, ordinary_name, measure_epub, recovery_windows};
            let source_pins = recovery_windows::pin_dirs(&self.source)?;
            recovery_windows::require_ntfs(source_pins.last().ok_or(BatchContentError::UnsafeProject)?)?;
            complete(&self.source)?;
            if !destination.is_absolute() { return Err(BatchContentError::OutputUnavailable); }
            let requested = check_local_selection(destination)?;
            let name = requested.file_name().filter(|n| ordinary_name(n))
                .filter(|n| n.to_str().and_then(|n| n.strip_suffix(".epub")).is_some_and(|stem| !stem.is_empty()))
                .ok_or(BatchContentError::OutputUnavailable)?;
            let parent = requested.parent().ok_or(BatchContentError::OutputUnavailable)?;
            let dest_pins = recovery_windows::pin_dirs(parent)?;
            recovery_windows::require_ntfs(dest_pins.last().ok_or(BatchContentError::OutputUnavailable)?)?;
            let parent = parent.canonicalize().map_err(|_| BatchContentError::OutputUnavailable)?;
            if self.source.parent().is_some_and(|namespace| parent.starts_with(namespace)) {
                return Err(BatchContentError::OutputUnavailable);
            }
            let target = parent.join(name);
            match std::fs::symlink_metadata(&target) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err(BatchContentError::OutputUnavailable),
            }
            let mut stage = recovery_windows::Stage::new(&parent)?;
            let observed = measure_epub(&self.source, &self.artifact.filename, &mut stage.file, self.artifact.bytes)?;
            if observed.bytes != self.artifact.bytes || observed.blake3 != self.artifact.blake3 {
                return Err(BatchContentError::ArtifactChanged);
            }
            complete(&self.source)?;
            stage.commit(&target)?;
            Ok((target, observed))
        }
    }
}
