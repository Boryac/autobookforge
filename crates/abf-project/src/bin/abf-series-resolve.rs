use std::{ffi::OsString, path::Path, process::ExitCode};

use abf_project::series::{preview_books, resolve_book};

const HELP:&str="Usage: abf-series-resolve ABSOLUTE_SERIES_DIRECTORY SERIES_TOML_BLAKE3 BOOK_ID
       abf-series-resolve --batch ABSOLUTE_SERIES_DIRECTORY SERIES_TOML_BLAKE3 BOOK_ID [BOOK_ID ...]
Reads Series.toml and the independently pinned child Bookfile.toml; prints validated effective TOML.
Batch mode prints metadata-only JSON for the explicitly selected books.
Projects are not edited. Relative paths in the output still belong to the selected Bookfile directory.";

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
    if let [flag, root, pin, ids @ ..] = args.as_slice() {
        if flag == "--batch" {
            let ids = ids
                .iter()
                .map(|id| id.to_str().ok_or(HELP))
                .collect::<Result<Vec<_>, _>>()?;
            let result = preview_books(Path::new(root), pin.to_str().ok_or(HELP)?, &ids)
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|error| error.to_string())?
            );
            return Ok(());
        }
    }
    let [root, pin, id] = args.as_slice() else {
        return Err(HELP.into());
    };
    let resolved = resolve_book(
        Path::new(root),
        pin.to_str().ok_or(HELP)?,
        id.to_str().ok_or(HELP)?,
    )
    .map_err(|error| error.to_string())?;
    print!("{}", resolved.effective_toml);
    Ok(())
}
