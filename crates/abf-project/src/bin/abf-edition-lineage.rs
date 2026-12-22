use std::{ffi::OsString, path::Path, process::ExitCode};

use abf_project::edition_lineage::{compare_lineage, verify_lineage};

const HELP: &str =
    "Usage: abf-edition-lineage ABSOLUTE_PROJECT_DIRECTORY LINEAGE_TOML_BLAKE3 EDITION_ID [OTHER_EDITION_ID]
Verifies the locally declared and pinned root-to-edition ancestry in Lineage.toml.
With two editions, compares their exact paths and reports the latest common ancestor.
Prints metadata-only JSON, with no edits, inferred history, or publication authority.";

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<OsString>) -> Result<(), String> {
    if args.len() == 1 && matches!(args[0].to_str(), Some("-h" | "--help")) {
        println!("{HELP}");
        return Ok(());
    }
    let output = match args.as_slice() {
        [root, pin, edition] => serde_json::to_string_pretty(
            &verify_lineage(
                Path::new(root),
                pin.to_str().ok_or(HELP)?,
                edition.to_str().ok_or(HELP)?,
            )
            .map_err(|error| error.to_string())?,
        ),
        [root, pin, left, right] => serde_json::to_string_pretty(
            &compare_lineage(
                Path::new(root),
                pin.to_str().ok_or(HELP)?,
                left.to_str().ok_or(HELP)?,
                right.to_str().ok_or(HELP)?,
            )
            .map_err(|error| error.to_string())?,
        ),
        _ => return Err(HELP.into()),
    }
    .map_err(|error| error.to_string())?;
    println!("{output}");
    Ok(())
}
