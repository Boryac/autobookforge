//! Private sequential export-cache receipt. It is not a publish transaction or a writer lock.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use abf_ingest::HeadingPolicy;
use abf_ir::BlockKind;
use abf_layout::CompiledStyles;
use blake3::Hasher;

use crate::BuildRequest;

// Bump when output semantics change in a way not already represented below.
const VERSION: &str = "abf-export-v2";

fn field(hash: &mut Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn optional_text(hash: &mut Hasher, text: Option<&str>) {
    hash.update(&[u8::from(text.is_some())]);
    if let Some(text) = text {
        field(hash, text.as_bytes());
    }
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

    let book = &req.book;
    field(&mut hash, book.meta.title.as_bytes());
    optional_text(&mut hash, book.meta.author.as_deref());
    optional_text(&mut hash, book.meta.language.as_deref());
    hash.update(&(book.chapters.len() as u64).to_le_bytes());
    for chapter in &book.chapters {
        field(&mut hash, chapter.id.as_bytes());
        field(&mut hash, chapter.title.as_bytes());
        hash.update(&(chapter.blocks.len() as u64).to_le_bytes());
        for block in &chapter.blocks {
            let kind = match block.kind {
                BlockKind::Heading { level } => [0, level],
                BlockKind::Paragraph => [1, 0],
                BlockKind::Quote => [2, 0],
                BlockKind::Separator => [3, 0],
            };
            hash.update(&kind);
            field(&mut hash, block.text.as_bytes());
        }
    }
    format!("{VERSION}:{}:", hash.finalize().to_hex())
}

/// Bind every requested artifact to this request, even when callers use different cache directories.
/// Warm hits therefore read the requested artifacts once, using a fixed-size buffer.
pub(crate) fn receipt(
    prefix: &str,
    epub: Option<&Path>,
    pdf: Option<&Path>,
) -> io::Result<Option<String>> {
    let mut outputs = Hasher::new();
    let mut buffer = [0; 32 * 1024];
    for (kind, path) in [(b'e', epub), (b'p', pdf)] {
        if let Some(path) = path {
            if !path.is_file() {
                return Ok(None);
            }
            let mut file = match File::open(path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error),
            };
            let mut content = Hasher::new();
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                content.update(&buffer[..read]);
            }
            outputs.update(&[kind]);
            outputs.update(content.finalize().as_bytes());
        }
    }
    Ok(Some(format!("{prefix}{}", outputs.finalize().to_hex())))
}
