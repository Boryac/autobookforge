use std::{fs, process::{Command, Output}};

fn abf(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf")).args(args).output().unwrap()
}

#[test]
fn explicit_help_and_legacy_pdf_command_remain_available() {
    let new = abf(&["pdf-interior-proof", "--help"]);
    assert!(new.status.success());
    let help = String::from_utf8(new.stdout).unwrap();
    for option in ["--width-mm", "--height-mm", "--inner-mm", "--outer-mm", "--top-mm", "--bottom-mm", "--running-furniture", "--facing-spread-index", "--bleed-mm", "--paper-caliper-mm", "--digital-trim-inset-mm", "--digital-note-returns", "--digital-review-source", "--heading-policy", "--cover-pairing", "--paired-review-bundle", "--paired-cover-met70033"] {
        assert!(help.contains(option), "{option}");
    }
    assert!(help.contains("Typst") && help.contains("not print certification"));
    let old = abf(&["pdf-endnotes", "--help"]);
    assert!(old.status.success());
    let help = String::from_utf8(old.stdout).unwrap();
    assert!(!help.contains("--width-mm"));
}

#[test]
fn rejects_invalid_geometry_and_existing_destination_without_rendering() {
    let root = std::env::temp_dir().join(format!("abf-interior-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("fixture.md");
    let output = root.join("proof.pdf");
    fs::write(&source, b"# Chapter 1\n\nFixture.").unwrap();
    let args = ["pdf-interior-proof", source.to_str().unwrap(), "--out", output.to_str().unwrap(),
        "--width-mm", "20", "--height-mm", "240", "--inner-mm", "32", "--outer-mm", "14",
        "--top-mm", "21", "--bottom-mm", "27"];
    let no_geometry = abf(&args);
    assert!(!no_geometry.status.success());
    assert!(String::from_utf8_lossy(&no_geometry.stderr).contains("Invalid interior proof geometry"));
    assert!(!output.exists());
    let mut running = args;
    running[5] = "160";
    running[13] = "8";
    let furnished = abf(&[running.as_slice(), &["--running-furniture"]].concat());
    assert!(!furnished.status.success());
    assert!(String::from_utf8_lossy(&furnished.stderr).contains("top and bottom margins"));
    assert!(!output.exists());
    let mut proper = args;
    proper[5] = "160";
    let no_mode = abf(&[proper.as_slice(), &["--bleed-mm", "3"]].concat());
    assert!(!no_mode.status.success());
    assert!(String::from_utf8_lossy(&no_mode.stderr).contains("--facing-spread-index"));
    let bleed = abf(&[proper.as_slice(), &["--facing-spread-index", "1", "--bleed-mm", "0"]].concat());
    assert!(!bleed.status.success());
    assert!(String::from_utf8_lossy(&bleed.stderr).contains("1–12 mm bleed"));
    assert!(!output.exists());
    for inset in ["0.99", "12.01", "2.001", "NaN"] {
        let result = abf(&[proper.as_slice(), &["--digital-trim-inset-mm", inset]].concat());
        assert!(!result.status.success(), "{inset}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("Digital trim inset"));
        assert!(!output.exists());
    }
    for conflict in [vec!["--facing-spread-index","1"], vec!["--archival-figure","not-a-file.json"], vec!["--running-furniture"]] {
        let result = abf(&[proper.as_slice(), &["--digital-trim-inset-mm","3"], conflict.as_slice()].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot be used with"));
        assert!(!output.exists());
    }
    for conflict in [
        vec!["--facing-spread-index","1"], vec!["--archival-figure","not-a-file.json"],
        vec!["--running-furniture"], vec!["--digital-trim-inset-mm","3"]
    ] {
        let result = abf(&[proper.as_slice(), &["--digital-note-returns"], conflict.as_slice()].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot be used with"));
        assert!(!output.exists());
    }
    for options in [
        vec!["--cover-pairing", "not-a-file.json"],
        vec!["--cover-pairing", "not-a-file.json", "--facing-spread-index", "0"]
    ] {
        let result = abf(&[proper.as_slice(), options.as_slice()].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("--paper-caliper-mm"));
        assert!(!output.exists());
    }
    let bare_bundle = abf(&[proper.as_slice(), &["--paired-review-bundle"]].concat());
    assert!(!bare_bundle.status.success());
    assert!(String::from_utf8_lossy(&bare_bundle.stderr).contains("--cover-pairing"));
    assert!(!output.exists());
    let bare_asset = abf(&[proper.as_slice(), &["--paired-cover-met70033", "no-file.jpg"]].concat());
    assert!(!bare_asset.status.success());
    assert!(String::from_utf8_lossy(&bare_asset.stderr).contains("--paired-review-bundle"));
    assert!(!output.exists());
    let bad_review_name = abf(&[proper.as_slice(), &["--digital-review-source"]].concat());
    assert!(!bad_review_name.status.success());
    assert!(String::from_utf8_lossy(&bad_review_name.stderr).contains("*.review-source.pdf"));
    assert!(!output.exists());
    for conflict in [
        vec!["--facing-spread-index", "1"], vec!["--archival-figure", "unused.json"],
        vec!["--running-furniture"], vec!["--digital-trim-inset-mm", "3"], vec!["--digital-note-returns"]
    ] {
        let result = abf(&[proper.as_slice(), &["--digital-review-source"], conflict.as_slice()].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot be used with"));
        assert!(!output.exists());
    }
    let invalid_policy = abf(&[proper.as_slice(), &["--heading-policy", "guess"]].concat());
    assert!(!invalid_policy.status.success());
    assert!(String::from_utf8_lossy(&invalid_policy.stderr).contains("markdown-atx-hierarchy"));
    for conflict in [vec!["--facing-spread-index", "1"], vec!["--archival-figure", "unused.json"],
        vec!["--editorial-dialogue"], vec!["--digital-note-returns"]] {
        let result = abf(&[proper.as_slice(), &["--heading-policy", "markdown-atx-hierarchy"], conflict.as_slice()].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot be used with"));
        assert!(!output.exists());
    }
    let text = root.join("plain.txt");
    fs::write(&text, b"# Valid-looking but still plain ANSI text
").unwrap();
    let mut txt_args = proper;
    txt_args[1] = text.to_str().unwrap();
    let explicit = ["--heading-policy", "markdown-atx-hierarchy"];
    let result = abf(&[txt_args.as_slice(), &explicit].concat());
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("requires a .md or .markdown"));
    assert!(!output.exists());
    fs::remove_file(text).unwrap();
    for (contents, error) in [
        ("## Orphan

# Chapter", "before the first"),
        ("# Chapter

```rust
", "fenced source blocks"),
        ("Not an ATX header.", "requires at least one"),
    ] {
        fs::write(&source, contents).unwrap();
        let result = abf(&[proper.as_slice(), &explicit].concat());
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(error));
        assert!(!output.exists());
    }
    fs::write(&source, b"# Chapter 1

Fixture.").unwrap();
    fs::write(&output, b"existing").unwrap();
    let trim_collision = abf(&[proper.as_slice(), &["--digital-trim-inset-mm","3"]].concat());
    assert!(!trim_collision.status.success());
    assert!(String::from_utf8_lossy(&trim_collision.stderr).contains("refusing overwrite"));
    let no_clobber = abf(&args);
    assert!(!no_clobber.status.success());
    assert!(String::from_utf8_lossy(&no_clobber.stderr).contains("refusing overwrite"));
    assert_eq!(fs::read(&output).unwrap(), b"existing");
    fs::remove_file(output).unwrap();
    fs::remove_file(source).unwrap();
    fs::remove_dir(root).unwrap();
}
