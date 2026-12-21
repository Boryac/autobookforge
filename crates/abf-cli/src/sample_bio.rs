use std::path::Path;
use abf_pipeline::{SampleAuthorBio, MAX_SAMPLE_BIO_BYTES};

pub(crate) fn read(path: &Path, expected: Option<&str>) -> crate::authoring_io::Result<SampleAuthorBio> {
    let path = std::path::absolute(path)?;
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("sample author bio requires an ordinary local drive".into());
    }
    let bio = crate::authoring_io::input(&path).map_err(|_| "choose an existing ordinary local author bio file")?;
    if !bio.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("txt")) {
        return Err("sample author bio must be explicitly supplied as UTF-8 .txt".into());
    }
    let bytes = crate::authoring_io::bounded(&bio, MAX_SAMPLE_BIO_BYTES as u64)?;
    if expected.is_some_and(|digest| digest.len() != 64 || digest != abf_ir::content_fingerprint(&bytes)) {
        return Err("sample author bio fingerprint is stale; recheck the selected bio".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "sample author bio must be valid UTF-8")?;
    Ok(SampleAuthorBio::try_from(text)?)
}
