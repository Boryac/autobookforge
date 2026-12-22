use std::{ffi::OsString, path::Path, process::ExitCode};

use abf_project::series::resolve_book;

const HELP:&str="Usage: abf-series-resolve ABSOLUTE_SERIES_DIRECTORY SERIES_TOML_BLAKE3 BOOK_ID
Reads Series.toml and the independently pinned child Bookfile.toml; prints validated effective TOML.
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
