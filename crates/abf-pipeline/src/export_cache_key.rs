//! Private sequential export-cache receipt. It is not a publish transaction or a writer lock.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use abf_ingest::HeadingPolicy;
use abf_layout::CompiledStyles;
use blake3::Hasher;

use crate::BuildRequest;

// Bump when output semantics change in a way not already represented below.
const VERSION: &str = "abf-export-v3";

fn field(hash: &mut Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

pub(crate) fn request_prefix(
    req: &BuildRequest,
    policy: HeadingPolicy,
    section_navigation: bool,
    destination: &Path,
    compiled: &CompiledStyles,
    cover_svg: &str,
    formats: (bool, bool),
) -> String {
    let mut hash = Hasher::new();
    field(&mut hash, VERSION.as_bytes());
    field(&mut hash, env!("CARGO_PKG_VERSION").as_bytes());
    field(&mut hash, destination.as_os_str().as_encoded_bytes());
    let heading_policy = match policy {
        HeadingPolicy::Legacy => 0,
        HeadingPolicy::MarkdownAtxHierarchy => 1,
    };
    hash.update(&[
        heading_policy,
        u8::from(section_navigation),
        u8::from(formats.0),
        u8::from(formats.1),
        u8::from(req.vertical),
        u8::from(req.enable_ruby),
        u8::from(req.enable_bilingual),
    ]);
    field(&mut hash, req.language.as_bytes());
    field(&mut hash, req.preset.as_bytes());
    hash.update(&[u8::from(req.base_font_size.is_some())]);
    if let Some(size) = req.base_font_size {
        hash.update(&size.to_le_bytes());
    }
    field(&mut hash, compiled.css.as_bytes());
    field(&mut hash, compiled.body_class.as_bytes());
    field(&mut hash, cover_svg.as_bytes());

    serde_json::to_writer(&mut hash, &req.book).expect("Book IR has a JSON representation");
    format!("{VERSION}:{}:", hash.finalize().to_hex())
}

fn retained_lengths(prefix: &str, retained: &str) -> Option<[Option<u64>; 2]> {
    let (lengths, digest) = retained.strip_prefix(prefix)?.split_once(':')?;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')) {
        return None;
    }
    let (epub, pdf) = lengths.split_once(',')?;
    let parse = |value: &str| match value {
        "-" => Some(None),
        _ if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) => value.parse().ok().map(Some),
        _ => None,
    };
    Some([parse(epub)?, parse(pdf)?])
}

/// Bind every requested artifact to this request, even when callers use different cache directories.
/// On a warm check, reject a size mismatch before reading the held output descriptor.
pub(crate) fn receipt(
    prefix: &str,
    epub: Option<&Path>,
    pdf: Option<&Path>,
    retained: Option<&str>,
) -> io::Result<Option<String>> {
    let paths = [epub, pdf];
    let expected = match retained {
        Some(value) => match retained_lengths(prefix, value) {
            Some(lengths) if paths.iter().zip(lengths).all(|(path, length)| path.is_some() == length.is_some()) => Some(lengths),
            _ => return Ok(None),
        },
        None => None,
    };
    let mut lengths = [None; 2];
    let mut outputs = Hasher::new();
    let mut buffer = [0; 32 * 1024];
    for (index, (kind, path)) in [b'e', b'p'].into_iter().zip(paths).enumerate() {
        if let Some(path) = path {
            if !path.is_file() {
                return Ok(None);
            }
            let mut file = match File::open(path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error),
            };
            let metadata = file.metadata()?;
            let length = metadata.len();
            if !metadata.is_file() || expected.is_some_and(|sizes| sizes[index] != Some(length)) {
                return Ok(None);
            }
            lengths[index] = Some(length);
            let mut content = Hasher::new();
            let mut remaining = length;
            while remaining != 0 {
                let read_limit = remaining.min(buffer.len() as u64) as usize;
                let read = file.read(&mut buffer[..read_limit])?;
                if read == 0 {
                    return Ok(None);
                }
                remaining -= read as u64;
                content.update(&buffer[..read]);
            }
            if file.read(&mut buffer[..1])? != 0 {
                return Ok(None);
            }
            outputs.update(&[kind]);
            outputs.update(content.finalize().as_bytes());
        }
    }
    let [epub, pdf] = lengths.map(|length| length.map_or_else(|| "-".into(), |length| length.to_string()));
    Ok(Some(format!("{prefix}{epub},{pdf}:{}", outputs.finalize().to_hex())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_receipt_records_exact_lengths() {
        let root = std::env::temp_dir().join(format!("abf-cache-receipt-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let epub = root.join("sample.epub");
        struct Cleanup(std::path::PathBuf, std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
                let _ = std::fs::remove_dir(&self.1);
            }
        }
        let _cleanup = Cleanup(epub.clone(), root);
        let prefix = "test-prefix:";
        std::fs::write(&epub, b"exact").unwrap();
        let retained = receipt(prefix, Some(&epub), None, None).unwrap().unwrap();
        assert!(retained.starts_with("test-prefix:5,-:"));
        assert_eq!(receipt(prefix, Some(&epub), None, Some(&retained)).unwrap(), Some(retained.clone()));
        let file = std::fs::OpenOptions::new().write(true).open(&epub).unwrap();
        file.set_len(32 * 1024 * 1024).unwrap();
        drop(file);
        assert_eq!(receipt(prefix, Some(&epub), None, Some(&retained)).unwrap(), None);
        std::fs::write(&epub, b"other").unwrap();
        let changed = receipt(prefix, Some(&epub), None, Some(&retained)).unwrap().unwrap();
        assert!(changed.starts_with("test-prefix:5,-:"));
        assert_ne!(changed, retained);
        assert_eq!(std::fs::read(&epub).unwrap(), b"other");
        assert_eq!(receipt(prefix, Some(&epub), None, Some("test-prefix:old-digest")).unwrap(), None);
    }
}
