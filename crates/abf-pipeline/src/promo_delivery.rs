//! Create-only local delivery for the five deterministic promotional SVGs.
use std::path::Path;

pub fn write_fresh_promo_directory(
    destination: &Path, kit: &abf_visual::PromoKit,
) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(not(windows))]
    {
        let _ = (destination, kit);
        Err("fresh promo output requires Windows on a fixed local NTFS volume".into())
    }
    #[cfg(windows)]
    {
        use std::{collections::BTreeSet, fs, io::{self, Write}};
        use super::{check_local_selection, ordinary_name, receipt::recovery_windows};
        const ROLES: [(&str, u32, u32); 5] = [
            ("ecommerce-main", 800, 800), ("detail-long", 800, 2000),
            ("social-share", 1200, 630), ("audiobook-square", 1200, 1200), ("banner", 1200, 400),
        ];
        let mut seen = BTreeSet::new();
        if kit.items.len() != ROLES.len() || kit.items.iter().any(|item| {
            !ROLES.contains(&(item.id, item.width, item.height)) || !seen.insert(item.id)
                || item.svg.is_empty() || item.svg.len() > 128 * 1024
        }) {
            return Err("fresh promo requires exactly five bounded SVG variants".into());
        }

        let selected = check_local_selection(destination)?;
        let name = selected.file_name().filter(|name| ordinary_name(name))
            .filter(|name| !name.to_string_lossy().to_ascii_lowercase().starts_with(".abf-snapshot-stage-"))
            .ok_or("choose a safe new promo directory name")?;
        let parent = selected.parent().ok_or("promo destination parent does not exist")?;
        let pins = recovery_windows::pin_dirs(parent)?;
        recovery_windows::require_ntfs(pins.last().ok_or("promo destination parent is not pinned")?)?;
        let parent = parent.canonicalize()?;
        let target = parent.join(name);
        match fs::symlink_metadata(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => return Err("promo destination already exists or is unavailable; never overwritten".into()),
        }
        let mut stage = recovery_windows::DirectoryStage::new(&parent)?;
        for item in &kit.items {
            stage.create_file(&format!("{}.svg", item.id))?.write_all(item.svg.as_bytes())?;
        }
        stage.commit(&target)?;
        Ok(())
    }
}
