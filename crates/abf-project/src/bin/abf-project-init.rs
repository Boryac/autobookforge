use std::{ffi::OsString, path::Path, process::ExitCode};

use abf_project::starter::{StarterCategory, StarterPlan};

const HELP: &str =
    "Usage: abf-project-init ABSOLUTE_DIRECTORY CATEGORY BOOK_TITLE RELATIVE_TXT_OR_MD [--write]
Categories: novel, reference, classics
Preview is the default (prints validated Bookfile.toml without writing).
--write creates only a new Bookfile.toml, never replaces an existing file or edits the source.";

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
    let [root, category, title, source, flags @ ..] = args.as_slice() else {
        return Err(HELP.into());
    };
    let write = match flags {
        [] => false,
        [flag] if flag == "--write" => true,
        _ => return Err(HELP.into()),
    };
    let category = category
        .to_str()
        .ok_or(HELP)?
        .parse::<StarterCategory>()
        .map_err(|error| error.to_string())?;
    let title = title.to_str().ok_or(HELP)?;
    let source = source.to_str().ok_or(HELP)?;
    let plan = StarterPlan::preview(Path::new(root), source, category, title)
        .map_err(|error| error.to_string())?;
    if write {
        plan.write_new().map_err(|error| error.to_string())?;
        println!("Created Bookfile.toml; source unchanged.");
    } else {
        print!("{}", plan.toml());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_project::Bookfile;
    use std::{fs, path::PathBuf};

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("Bookfile.toml"));
            let _ = fs::remove_file(self.0.join("actual.md"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn cli_preview_writes_nothing_and_only_positional_write_creates_bookfile() {
        let path = std::env::temp_dir().join(format!("abf_starter_cli_{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let fixture = Fixture(path);
        fs::write(fixture.0.join("actual.md"), b"# Existing manuscript\r\n").unwrap();
        let mut args: Vec<OsString> = vec![
            fixture.0.as_os_str().into(),
            "reference".into(),
            "Real title".into(),
            "actual.md".into(),
        ];
        run(args.clone()).unwrap();
        assert!(!fixture.0.join("Bookfile.toml").exists());
        args.push("--force".into());
        assert!(run(args.clone()).is_err());
        assert!(!fixture.0.join("Bookfile.toml").exists());
        args.pop();
        args.push("--write".into());
        run(args.clone()).unwrap();
        assert_eq!(
            Bookfile::load_validated(fixture.0.join("Bookfile.toml"))
                .unwrap()
                .book
                .title,
            "Real title"
        );
        assert!(run(args).unwrap_err().contains("already exists"));
        assert_eq!(
            fs::read(fixture.0.join("actual.md")).unwrap(),
            b"# Existing manuscript\r\n"
        );
    }
}
