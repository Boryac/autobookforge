//! Read-only local reader compatibility. Reported observations are not device runs.

use crate::{ast_to_book, BookAst, BuildOptions};
use abf_layout::{resolve_bundle, Category};
use abf_preflight::{
    analyze_compat_with_evidence, default_reader_targets, FeatureFlags, ReaderFixtureObservation,
    ReaderTarget,
};
pub use abf_preflight::CompatMatrix;
use serde::Deserialize;

const MAX_FIXTURE_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureDocument {
    targets: Vec<ReaderTarget>,
    #[serde(default)]
    observations: Vec<ReaderFixtureObservation>,
}

pub fn reader_compatibility(
    ast: &BookAst,
    opts: &BuildOptions,
    fixture_json: Option<&str>,
) -> Result<CompatMatrix, String> {
    let book = ast_to_book(ast);
    let bundle = resolve_bundle(
        opts.template.as_deref(),
        Category::parse(&opts.category).unwrap_or_default(),
    );
    let mut flags = FeatureFlags::detect(&book);
    flags.vertical = opts.vertical || bundle.vertical;
    // Only flag multi-column if the actual selected template requests it.
    flags.multi_column = bundle.css.contains("column-count:");
    let (targets, observations) = match fixture_json {
        Some(raw) => {
            if raw.len() > MAX_FIXTURE_BYTES {
                return Err("reader fixture JSON exceeds 512 KiB".into());
            }
            let data: FixtureDocument = serde_json::from_str(raw)
                .map_err(|error| format!("invalid reader fixture JSON: {error}"))?;
            if data.targets.len() > 40 || data.observations.len() > 500 {
                return Err("expected at most 40 reader targets and 500 observations".into());
            }
            if data.observations.iter().any(|observation| !data.targets.contains(&observation.target)) {
                return Err("a fixture observation references a target not listed exactly in targets".into());
            }
            (data.targets, data.observations)
        }
        None => (default_reader_targets(), Vec::new()),
    };
    analyze_compat_with_evidence(&book, flags, &targets, &observations).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_preflight::{CompatEvidence, CompatStatus, FixtureMethod};
    use crate::{BlockDto, ChapterDto};
    use serde_json::json;

    #[test]
    fn studio_reader_compat_anchors_and_matches_only_exact_supplied_evidence() {
        let ast = BookAst {
            title: "Compatibility fixture".into(),
            chapters: vec![ChapterDto {
                id: "stable-chapter".into(), title: "Chapter".into(), word_count: 3,
                blocks: vec![BlockDto { kind: "paragraph".into(), level: None, text: "注：样张脚注".into(), translation: None }],
            }],
            ..Default::default()
        };
        let mut opts = BuildOptions::default();
        opts.template = Some("magazine-columns".into());
        let default = reader_compatibility(&ast, &opts, None).unwrap();
        assert_eq!(default.passed, 0);
        assert!(default.unknown > 0);
        assert!(default.rows.iter().any(|row| row.feature == "multi_column"));

        let one = json!({"reader_id":"kindle","version":"5.0-a","platform":"Test fixture A","workflow":"converted_epub"});
        let two = json!({"reader_id":"kindle","version":"5.0-b","platform":"Test fixture B","workflow":"native_epub"});
        let mut fixture = json!({ "targets": [one.clone(), two.clone()], "observations": [{
            "target": one, "feature":"epub3", "fixture_id":"synthetic-book",
            "observation_id":"synthetic-log", "method":"reported_emulator", "status":"pass", "notes":"synthetic observation",
        }]});
        let matrix = reader_compatibility(&ast, &opts, Some(&fixture.to_string())).unwrap();
        let baseline = matrix.rows.iter().find(|row| row.feature == "epub3").unwrap();
        assert_eq!(baseline.cells[0].status, CompatStatus::Pass);
        assert!(matches!(baseline.cells[0].evidence, CompatEvidence::ReportedFixture { method: FixtureMethod::ReportedEmulator, .. }));
        assert_eq!(baseline.cells[1].status, CompatStatus::Unknown);
        let note = matrix.rows.iter().find(|row| row.feature == "footnotes").unwrap();
        assert_eq!(note.locations[0].chapter_id, "stable-chapter");
        assert_eq!(note.locations[0].block_index, 0);
        fixture["observations"][0]["target"]["version"] = json!("5.0-missing");
        assert!(reader_compatibility(&ast, &opts, Some(&fixture.to_string())).is_err());
    }
}
