//! Local create-only seal and exact, read-only attempt verification.
//! A checksum compared with a caller-retained receipt fingerprint is not a
//! signature, publisher approval, or an assertion about any unrelated attempt.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::{
    BatchContentError, ContentGate, MIB, check_local_selection, check_output_scope,
    open_ordinary_read, ordinary_name, ordinary_path,
};

#[cfg(windows)]
#[path = "batch_recovery_windows.rs"]
pub(super) mod recovery_windows;

#[path = "sealed_handoff.rs"]
mod sealed_handoff;
pub use sealed_handoff::{VerifiedSealedEpub, read_sealed_epub, read_sealed_epub_for_review};

#[path = "studio_trial_copy.rs"]
mod studio_trial_copy;
pub use studio_trial_copy::StudioTrialArtifact;

#[path = "review_round_io.rs"]
mod review_round_io;
pub use review_round_io::{read_review_round_file, write_review_round_card};

pub const ATTEMPT_RECEIPT: &str = "batch-receipt.json";
pub(super) const MARKER: &str = "INCOMPLETE";
const MAX_RECEIPT: usize = 64 * 1024;
const MAX_EPUB: u64 = 128 * MIB as u64;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactSeal {
    pub filename: String,
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptReceipt {
    pub schema_version: u8,
    pub run_id: String,
    pub inputs_blake3: String,
    pub gate: ContentGate,
    pub artifact: ArtifactSeal,
    pub publication_approved: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttemptSeal {
    pub receipt: AttemptReceipt,
    pub receipt_blake3: String,
}

fn valid_blake3(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_run_id(id: &str) -> bool {
    let Some(tail) = id.strip_prefix("run-") else {
        return false;
    };
    let mut pieces = tail.split('-');
    (0..3).all(|_| {
        pieces.next().is_some_and(|part| {
            !part.is_empty()
                && part.len() <= 32
                && part
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    }) && pieces.next().is_none()
}

fn validate_ordinary_epub(dir: &Path, name: &str) -> Result<ArtifactSeal, BatchContentError> {
    measure_epub(dir, name, &mut io::sink(), MAX_EPUB)
}

fn measure_epub(
    dir: &Path,
    name: &str,
    copy: &mut impl Write,
    limit: u64,
) -> Result<ArtifactSeal, BatchContentError> {
    measure_epub_bound(dir, name, copy, limit, None)
}

fn measure_epub_bound(
    dir: &Path,
    name: &str,
    copy: &mut impl Write,
    limit: u64,
    expected_length: Option<u64>,
) -> Result<ArtifactSeal, BatchContentError> {
    if !ordinary_name(name.as_ref())
        || !name
            .strip_suffix(".epub")
            .is_some_and(|stem| !stem.is_empty())
    {
        return Err(BatchContentError::InvalidReceipt);
    }
    let path = dir.join(name);
    let (mut file, length) = open_ordinary_read(&path, limit.min(MAX_EPUB))?;
    if length < 4 || expected_length.is_some_and(|expected| length != expected) {
        return Err(BatchContentError::ArtifactChanged);
    }
    let mut signature = [0; 4];
    file.read_exact(&mut signature)
        .map_err(|_| BatchContentError::ArtifactChanged)?;
    if signature != *b"PK\x03\x04" {
        return Err(BatchContentError::ArtifactChanged);
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(&signature);
    copy.write_all(&signature)
        .map_err(|_| BatchContentError::OutputUnavailable)?;
    let mut total = signature.len() as u64;
    let mut buffer = [0; 64 * 1024];
    while total < length {
        let allowance = (length - total).min(buffer.len() as u64) as usize;
        let read = file
            .read(&mut buffer[..allowance])
            .map_err(|_| BatchContentError::ArtifactChanged)?;
        if read == 0 {
            return Err(BatchContentError::ArtifactChanged);
        }
        total += read as u64;
        hasher.update(&buffer[..read]);
        copy.write_all(&buffer[..read])
            .map_err(|_| BatchContentError::OutputUnavailable)?;
    }
    if file.read(&mut buffer[..1]).map_err(|_| BatchContentError::ArtifactChanged)? != 0
        || file
            .metadata()
            .map_err(|_| BatchContentError::ArtifactChanged)?
            .len()
            != length
    {
        return Err(BatchContentError::ArtifactChanged);
    }
    Ok(ArtifactSeal {
        filename: name.to_owned(),
        bytes: total,
        blake3: hasher.finalize().to_hex().to_string(),
    })
}

pub(super) fn write_attempt(
    dir: &Path,
    path: &Path,
    gate: ContentGate,
    inputs_blake3: String,
) -> Result<AttemptSeal, BatchContentError> {
    if path.parent() != Some(dir)
        || !gate.ready
        || !gate.errors.is_empty()
        || !valid_blake3(&inputs_blake3)
    {
        return Err(BatchContentError::InvalidReceipt);
    }
    let run_id = dir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|id| valid_run_id(id))
        .ok_or(BatchContentError::InvalidReceipt)?
        .to_owned();
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(BatchContentError::InvalidReceipt)?;
    let receipt = AttemptReceipt {
        schema_version: 1,
        run_id,
        inputs_blake3,
        gate,
        artifact: validate_ordinary_epub(dir, filename)?,
        publication_approved: false,
    };
    let bytes =
        serde_json::to_vec_pretty(&receipt).map_err(|_| BatchContentError::InvalidReceipt)?;
    if bytes.len() > MAX_RECEIPT {
        return Err(BatchContentError::InvalidReceipt);
    }
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(ATTEMPT_RECEIPT))
        .map_err(|_| BatchContentError::OutputUnavailable)?;
    output
        .write_all(&bytes)
        .and_then(|()| output.sync_all())
        .map_err(|_| BatchContentError::OutputUnavailable)?;
    Ok(AttemptSeal {
        receipt,
        receipt_blake3: abf_ir::content_fingerprint(&bytes),
    })
}

fn require_complete(dir: &Path) -> Result<(), BatchContentError> {
    match fs::symlink_metadata(dir.join(MARKER)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(BatchContentError::IncompleteAttempt),
    }
}

/// Verify exactly one attempt under the caller-selected local project root,
/// using a receipt digest retained from the successful build report. Never
/// enumerate other attempts or change/remove an output, including failed runs.
pub fn inspect_receipt(
    project: &Path,
    run_id: &str,
    expected_receipt_blake3: &str,
) -> Result<AttemptSeal, BatchContentError> {
    let directory = attempt_directory(project, run_id, expected_receipt_blake3)?;
    let (seal, _receipt_handle) =
        read_selected_receipt(&directory, run_id, expected_receipt_blake3)?;
    verify_selected_epub(&directory, &seal, &mut io::sink())?;
    Ok(seal)
}

fn attempt_directory(
    project: &Path,
    run_id: &str,
    expected_receipt_blake3: &str,
) -> Result<std::path::PathBuf, BatchContentError> {
    if !valid_run_id(run_id) || !valid_blake3(expected_receipt_blake3) {
        return Err(BatchContentError::InvalidReceipt);
    }
    let checked = check_local_selection(project)?;
    if !ordinary_path(&checked)?.is_dir() {
        return Err(BatchContentError::UnsafeProject);
    }
    let root = checked
        .canonicalize()
        .map_err(|_| BatchContentError::UnsafeProject)?;
    check_output_scope(&root)?;
    let directory = root.join("output").join("batch-content").join(run_id);
    if !ordinary_path(&directory)?.is_dir()
        || directory.canonicalize().ok().as_deref() != Some(directory.as_path())
    {
        return Err(BatchContentError::UnsafeProject);
    }
    Ok(directory)
}

fn read_selected_receipt(
    directory: &Path,
    run_id: &str,
    expected_receipt_blake3: &str,
) -> Result<(AttemptSeal, File), BatchContentError> {
    require_complete(directory)?;
    let path = directory.join(ATTEMPT_RECEIPT);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(BatchContentError::IncompleteAttempt);
        }
        Ok(_) => {}
        Err(_) => return Err(BatchContentError::Unreadable),
    }
    let (mut file, length) = open_ordinary_read(&path, MAX_RECEIPT as u64)?;
    let mut bytes = Vec::with_capacity(length as usize);
    (&mut file)
        .take(MAX_RECEIPT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BatchContentError::Unreadable)?;
    if bytes.len() as u64 != length {
        return Err(BatchContentError::ReceiptChanged);
    }
    let receipt_blake3 = abf_ir::content_fingerprint(&bytes);
    if receipt_blake3 != expected_receipt_blake3 {
        return Err(BatchContentError::ReceiptChanged);
    }
    let receipt: AttemptReceipt =
        serde_json::from_slice(&bytes).map_err(|_| BatchContentError::InvalidReceipt)?;
    if receipt.schema_version != 1
        || receipt.run_id != run_id
        || receipt.publication_approved
        || !receipt.gate.ready
        || !receipt.gate.errors.is_empty()
        || !valid_blake3(&receipt.inputs_blake3)
        || receipt.artifact.bytes > MAX_EPUB
        || !valid_blake3(&receipt.artifact.blake3)
    {
        return Err(BatchContentError::InvalidReceipt);
    }
    Ok((
        AttemptSeal {
            receipt,
            receipt_blake3,
        },
        file,
    ))
}

fn verify_selected_epub(
    directory: &Path,
    seal: &AttemptSeal,
    copy: &mut impl Write,
) -> Result<(), BatchContentError> {
    verify_selected_epub_bounded(directory, seal, copy, MAX_EPUB)
}

fn verify_selected_epub_bounded(
    directory: &Path, seal: &AttemptSeal, copy: &mut impl Write, limit: u64,
) -> Result<(), BatchContentError> {
    let artifact = &seal.receipt.artifact;
    // Refuse a length mismatch before reading or staging any payload bytes.
    let measured = measure_epub_bound(directory, &artifact.filename, copy, limit, Some(artifact.bytes))?;
    if measured.bytes != artifact.bytes || measured.blake3 != artifact.blake3 {
        return Err(BatchContentError::ArtifactChanged);
    }
    require_complete(directory)
}

/// Copy the verified sealed EPUB to one explicit new local path. Nothing is
/// restored over current exports. The exact streamed bytes are compared before
/// atomic publication, and all temporary cleanup targets the held scratch file.
pub fn recover_receipt_epub(
    project: &Path,
    run_id: &str,
    expected_receipt_blake3: &str,
    destination: &Path,
) -> Result<AttemptSeal, BatchContentError> {
    #[cfg(not(windows))]
    {
        let _ = (project, run_id, expected_receipt_blake3, destination);
        Err(BatchContentError::UnsupportedVolume)
    }
    #[cfg(windows)]
    {
        let directory = attempt_directory(project, run_id, expected_receipt_blake3)?;
        let _source_pins = recovery_windows::pin_dirs(&directory)?;
        let (seal, _receipt_handle) =
            read_selected_receipt(&directory, run_id, expected_receipt_blake3)?;
        let requested = check_local_selection(destination)?;
        let leaf = requested
            .file_name()
            .filter(|name| ordinary_name(name))
            .filter(|name| {
                name.to_str()
                    .and_then(|name| name.strip_suffix(".epub"))
                    .is_some_and(|name| !name.is_empty())
            })
            .ok_or(BatchContentError::OutputUnavailable)?;
        let parent = requested
            .parent()
            .ok_or(BatchContentError::OutputUnavailable)?;
        let _destination_pins = recovery_windows::pin_dirs(parent)?;
        let parent = parent
            .canonicalize()
            .map_err(|_| BatchContentError::OutputUnavailable)?;
        let namespace = directory.parent().ok_or(BatchContentError::UnsafeProject)?;
        if parent.starts_with(namespace) {
            return Err(BatchContentError::UnsafeProject);
        }
        let target = parent.join(leaf);
        match fs::symlink_metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(BatchContentError::OutputUnavailable),
        }
        let mut stage = recovery_windows::Stage::new(&parent)?;
        verify_selected_epub(&directory, &seal, &mut stage.file)?;
        stage.commit(&target)?;
        Ok(seal)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn sealed_artifact_size_mismatch_never_reaches_copy_sink() {
        use std::sync::atomic::Ordering;
        let seq = super::super::ATTEMPT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().canonicalize().unwrap()
            .join(format!("abf-size-check-{}-{seq}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.epub");
        struct Cleanup(std::path::PathBuf, std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
                let _ = fs::remove_dir(&self.1);
            }
        }
        let _cleanup = Cleanup(path.clone(), dir.clone());
        let original = b"PK\x03\x04sealed";
        fs::write(&path, original).unwrap();
        let seal = AttemptSeal {
            receipt: AttemptReceipt {
                schema_version: 1,
                run_id: "run-1-2-3".into(),
                inputs_blake3: "0".repeat(64),
                gate: ContentGate {
                    ready: true, errors: Default::default(), warnings: Default::default(), infos: Default::default(),
                },
                artifact: validate_ordinary_epub(&dir, "sample.epub").unwrap(),
                publication_approved: false,
            },
            receipt_blake3: "0".repeat(64),
        };
        let mut copied = Vec::new();
        verify_selected_epub(&dir, &seal, &mut copied).unwrap();
        assert_eq!(copied, original);
        for substitute in [b"PK\x03\x04sealed-plus".as_slice(), b"PK\x03\x04short"] {
            fs::write(&path, substitute).unwrap();
            copied.clear();
            assert!(matches!(verify_selected_epub(&dir, &seal, &mut copied),
                Err(BatchContentError::ArtifactChanged)));
            assert!(copied.is_empty(), "different-length file reached copy sink");
        }
    }
}
