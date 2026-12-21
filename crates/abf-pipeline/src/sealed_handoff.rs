//! Strict local handoff for the exact owned bytes from an already sealed batch EPUB.
use std::path::{Path, PathBuf};

use super::{AttemptSeal, BatchContentError};

/// Cannot be constructed by a caller without exact receipt/source verification.
pub struct VerifiedSealedEpub {
    source_project: PathBuf,
    seal: AttemptSeal,
    bytes: Vec<u8>,
}

impl VerifiedSealedEpub {
    pub fn bytes(&self) -> &[u8] { &self.bytes }
    pub fn seal(&self) -> &AttemptSeal { &self.seal }

    /// Read the exact ordinary operator-selected metadata file, with no parent links.
    pub fn read_handoff_metadata(path: &Path) -> Result<Vec<u8>, BatchContentError> {
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(BatchContentError::UnsupportedVolume)
        }
        #[cfg(windows)]
        {
            let path = super::check_local_selection(path)?;
            let parent = path.parent().ok_or(BatchContentError::UnsafeProject)?;
            let _pins = super::recovery_windows::pin_dirs(parent)?;
            super::super::bounded_read(&path, super::MIB)
        }
    }

    /// Consume the already verified bytes. Only fixed package filenames are written;
    /// the manifest is last. No existing directory is reused or deleted.
    pub fn write_handoff(
        self, destination: &Path, manifest: &[u8], instructions: &[u8],
    ) -> Result<AttemptSeal, BatchContentError> {
        #[cfg(not(windows))]
        {
            let _ = (self, destination, manifest, instructions);
            Err(BatchContentError::UnsupportedVolume)
        }
        #[cfg(windows)]
        {
            use std::fs::{self, OpenOptions};
            use std::io::Write;
            use std::os::windows::fs::OpenOptionsExt;
            use super::{check_local_selection, ordinary_name, ordinary_path, recovery_windows};

            if manifest.is_empty() || manifest.len() > 2 * super::MIB
                || instructions.is_empty() || instructions.len() > 32 * 1024
            {
                return Err(BatchContentError::InputLimit);
            }
            let requested = check_local_selection(destination)?;
            let name = requested.file_name().filter(|name| ordinary_name(name))
                .ok_or(BatchContentError::OutputUnavailable)?;
            let parent = requested.parent().ok_or(BatchContentError::OutputUnavailable)?;
            let _parent_pins = recovery_windows::pin_dirs(parent)?;
            let parent = parent.canonicalize().map_err(|_| BatchContentError::OutputUnavailable)?;
            if parent.starts_with(&self.source_project) {
                return Err(BatchContentError::OutputUnavailable);
            }
            let directory = parent.join(name);
            fs::create_dir(&directory).map_err(|_| BatchContentError::OutputUnavailable)?;
            // If a new folder cannot be verified and held, never write through it.
            let _directory_pins = recovery_windows::pin_dirs(&directory)?;
            if directory.canonicalize().ok().as_deref() != Some(directory.as_path())
                || !ordinary_path(&directory)?.is_dir()
            {
                return Err(BatchContentError::OutputUnavailable);
            }
            let create = |name, bytes: &[u8]| {
                use std::io;
                let mut file = OpenOptions::new().write(true).create_new(true)
                    .custom_flags(0x0020_0000).share_mode(1).open(directory.join(name))?;
                file.write_all(bytes)?;
                file.sync_all()?;
                Ok::<_, io::Error>(file)
            };
            let written = (|| {
                let artifact = create("publication.epub", &self.bytes)?;
                let readme = create("README.txt", instructions)?;
                let manifest = create("manifest.json", manifest)?;
                Ok::<_, std::io::Error>((artifact, readme, manifest))
            })();
            match written {
                Ok(_files) => Ok(self.seal),
                Err(_) => {
                    // A failure can leave only this newly created, pinned directory.
                    // Do not clean up or overwrite anything. Mark if still possible.
                    let _ = create("INCOMPLETE", b"AutoBookForge local handoff did not finish.\n");
                    Err(BatchContentError::OutputUnavailable)
                }
            }
        }
    }
}

pub fn read_sealed_epub(
    project: &Path, run_id: &str, expected_receipt_blake3: &str,
) -> Result<VerifiedSealedEpub, BatchContentError> {
    read_sealed_owned(project, run_id, expected_receipt_blake3, None)
}

/// Reserve the verified receipt's declared payload before reading any EPUB
/// bytes, even if verification later fails. Never open an over-budget EPUB.
pub fn read_sealed_epub_for_review(
    project: &Path, run_id: &str, expected_receipt_blake3: &str, remaining: &mut u64,
) -> Result<VerifiedSealedEpub, BatchContentError> {
    read_sealed_owned(project, run_id, expected_receipt_blake3, Some(remaining))
}

fn read_sealed_owned(
    project: &Path, run_id: &str, expected_receipt_blake3: &str, remaining: Option<&mut u64>,
) -> Result<VerifiedSealedEpub, BatchContentError> {
    #[cfg(not(windows))]
    {
        let _ = (project, run_id, expected_receipt_blake3, remaining);
        Err(BatchContentError::UnsupportedVolume)
    }
    #[cfg(windows)]
    {
        let directory = super::attempt_directory(project, run_id, expected_receipt_blake3)?;
        let _source_pins = super::recovery_windows::pin_dirs(&directory)?;
        let (seal, _receipt_handle) = super::read_selected_receipt(&directory, run_id, expected_receipt_blake3)?;
        let review_limit = if let Some(remaining) = remaining {
            let length = seal.receipt.artifact.bytes;
            *remaining = remaining.checked_sub(length).ok_or(BatchContentError::InputLimit)?;
            Some(length)
        } else { None };
        let mut bytes = Vec::with_capacity(seal.receipt.artifact.bytes as usize);
        if let Some(limit) = review_limit {
            super::verify_selected_epub_bounded(&directory, &seal, &mut bytes, limit)?;
        } else {
            super::verify_selected_epub(&directory, &seal, &mut bytes)?;
        }
        let source_project = directory.ancestors().nth(3).ok_or(BatchContentError::UnsafeProject)?.to_path_buf();
        Ok(VerifiedSealedEpub { source_project, seal, bytes })
    }
}
