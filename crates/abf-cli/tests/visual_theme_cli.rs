use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn visual_theme_opt_in_preserves_default_export_and_edition_sample_selection() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("abf-theme-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let bookfile = r#"
[book]
title="ThemeBook"
[[chapters]]
source="first.md"
[[chapters]]
source="second.md"
"#;
    let first = "# First\n\nPublic first lesson.\n\n【答案】unreleased-answer-marker.\n";
    std::fs::write(root.join("Bookfile.toml"), bookfile).unwrap();
    std::fs::write(root.join("first.md"), first).unwrap();
    std::fs::write(
        root.join("second.md"),
        "# Second\n\nHidden second lesson.\n",
    )
    .unwrap();
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["build", "--bookfile", "Bookfile.toml"])
            .args(arguments)
            .output()
            .unwrap()
    };
    let ok = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        )
    };
    ok(run(&[]));
    let ordinary = root.join("output/ThemeBook.epub");
    let before = std::fs::read(&ordinary).unwrap();
    for bad in [
        r##"{"accent":"#102f38","bogus":"bad"}"##,
        r#"{"accent":"red;fill:url(https://invalid.example/)"}"#,
        r#"{"accent":null}"#,
    ] {
        std::fs::write(root.join("bad.json"), bad).unwrap();
        assert!(!run(&["--visual-theme", "bad.json"]).status.success());
        assert!(!root.join("output/visual-theme").exists());
    }
    std::fs::write(root.join("huge.json"), vec![b' '; 65537]).unwrap();
    assert!(!run(&["--visual-theme", "huge.json"]).status.success());
    let theme = r##"{"background":"#F3EEE0","foreground":"#282A33","accent":"#405381","motif":"minimal","density":0.3}"##;
    std::fs::write(root.join("theme.json"), theme).unwrap();
    ok(run(&[
        "--visual-theme",
        "theme.json",
        "--textbook-edition",
        "student",
        "--sample",
        "1",
    ]));
    let scoped = root.join("output/textbook/student/visual-theme");
    let entries: Vec<_> = std::fs::read_dir(&scoped)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 1);
    let themed = &entries[0];
    let mut epub = None;
    let mut svg = None;
    for path in std::fs::read_dir(themed)
        .unwrap()
        .map(|item| item.unwrap().path())
    {
        let name = path.file_name().unwrap().to_string_lossy();
        if name.ends_with("-sample.epub") {
            epub = Some(path);
        } else if name.ends_with(".cover.svg") {
            svg = Some(path);
        }
    }
    let cover = std::fs::read_to_string(svg.unwrap()).unwrap();
    for color in ["#F3EEE0", "#282A33", "#405381"] {
        assert!(cover.contains(color), "{color}");
    }
    let preview = abf_ingest::ingest(&epub.unwrap()).unwrap().book;
    let text = preview
        .chapters
        .into_iter()
        .flat_map(|c| c.blocks.into_iter().map(|b| b.text))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Public first lesson."));
    assert!(!text.contains("unreleased-answer-marker"));
    assert!(!text.contains("Hidden second lesson."));
    assert_eq!(std::fs::read(&ordinary).unwrap(), before);
    ok(run(&[]));
    assert_eq!(std::fs::read(&ordinary).unwrap(), before);
    assert_eq!(
        std::fs::read_to_string(root.join("Bookfile.toml")).unwrap(),
        bookfile
    );
    assert_eq!(
        std::fs::read_to_string(root.join("first.md")).unwrap(),
        first
    );
    std::fs::remove_dir_all(root).unwrap();
}
