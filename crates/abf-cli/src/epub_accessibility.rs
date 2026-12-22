//! Explicit actual-package mode, distinct from the legacy source/preset report.
use std::{io::Write, path::Path};

pub(crate) fn run(input: &Path, out: Option<&Path>, check_raster_envelopes: bool) -> crate::authoring_io::Result<()> {
    #[cfg(not(windows))]
    if check_raster_envelopes { return Err("pinned raster envelope inspection requires a fixed local Windows NTFS volume; standard --package is unchanged".into()); }
    let raw = std::path::absolute(input)?;
    #[cfg(windows)]
    let raw = if check_raster_envelopes {
        abf_pipeline::batch_release::check_local_selection(&raw)?
    } else { raw };
    #[cfg(windows)]
    if !matches!(raw.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("EPUB package audit only reads an ordinary local drive".into());
    }
    let input = crate::authoring_io::input(&raw)?;
    if !input.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("epub")) {
        return Err("--package expects a local .epub file".into());
    }
    let target = out.map(|p| crate::authoring_io::out(p, "json")).transpose()?;
    let checked = if check_raster_envelopes {
        const MAX_EPUB: u64 = 128 * 1024 * 1024;
        let owned = abf_pipeline::batch_release::read_review_round_file(&input, MAX_EPUB)?;
        abf_ingest::epub::inspect_accessibility_bytes_with_rasters(&owned)?
    } else { abf_ingest::epub::inspect_accessibility(&input)? };
    let bytes = serde_json::to_vec_pretty(&checked)?;
    if let Some(target) = target {
        let mut file = std::fs::File::create_new(target)?;
        file.write_all(&bytes)?;
        file.write_all(b"\n")?;
    } else {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(&bytes)?;
        stdout.write_all(b"\n")?;
    }
    Ok(())
}
