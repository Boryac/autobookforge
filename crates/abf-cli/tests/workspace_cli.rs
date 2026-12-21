use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn workspace_lists_and_resolves_inheritance_without_rewriting_a_standalone_bookfile() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture =
        std::env::temp_dir().join(format!("abf-workspace-cli-{}-{stamp}", std::process::id()));
    let root = fixture.join("library");
    let project = root.join("books/one");
    std::fs::create_dir_all(&project).unwrap();
    let catalog = root.join("Workspace.toml");
    let catalog_contents = r#"
[defaults.style]
base_font_size = 18
[defaults.book]
publisher = "Fixture Press"
author = "Inherited Author"

[series.literature]
name = "Literature"
[series.literature.defaults.style]
template = "penguin-minimal"

[[books]]
id = "one"
bookfile = "books/one/Bookfile.toml"
series = "literature"

[[books]]
id = "future"
bookfile = "books/future/Bookfile.toml"

[[books]]
id = "escapes"
bookfile = "books/escape/Bookfile.toml"
"#;
    std::fs::write(&catalog, catalog_contents).unwrap();
    let bookfile = project.join("Bookfile.toml");
    let original = r#"
[book]
title = "Standalone"

[style]
base_font_size = 14

[[chapters]]
source = "body.md"
"#;
    std::fs::write(&bookfile, original).unwrap();
    std::fs::write(
        project.join("body.md"),
        "# Body\n\nUnmodified local manuscript.\n",
    )
    .unwrap();

    let escape = root.join("books/escape");
    std::fs::create_dir(&escape).unwrap();
    std::fs::write(fixture.join("outside.md"), "# Outside the workspace").unwrap();
    std::fs::write(
        escape.join("Bookfile.toml"),
        "[book]\ntitle='Unsafe'\n[[chapters]]\nsource='../../../outside.md'\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let read_json = |out: std::process::Output| -> serde_json::Value {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let list = read_json(run(&["workspace", "Workspace.toml"]));
    assert_eq!(list["schema_version"], 1);
    assert_eq!(list["books"][0]["id"], "one");
    assert_eq!(list["books"][1]["id"], "future");
    assert_eq!(list["series"][0]["name"], "Literature");
    let book = read_json(run(&["workspace", "Workspace.toml", "--book", "one"]));
    assert_eq!(book["id"], "one");
    let effective = &book["effective_bookfile"];
    assert_eq!(effective["style"]["base_font_size"], 14);
    assert_eq!(effective["style"]["template"], "penguin-minimal");
    assert_eq!(effective["book"]["publisher"], "Fixture Press");
    assert_eq!(effective["book"]["series_name"], "Literature");
    assert_eq!(effective["book"]["title"], "Standalone");
    assert!(!run(&["workspace", "Workspace.toml", "--book", "future"])
        .status
        .success());
    assert!(!run(&["workspace", "Workspace.toml", "--book", "unknown"])
        .status
        .success());
    assert!(!project.join("output").exists());
    assert_eq!(std::fs::read_to_string(&catalog).unwrap(), catalog_contents);
    assert_eq!(std::fs::read_to_string(&bookfile).unwrap(), original);

    let build = run(&["build", "--bookfile", "books/one/Bookfile.toml"]);
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ordinary = project.join("output/Standalone.epub");
    let before = std::fs::read(&ordinary).unwrap();
    let ordinary_book = abf_ingest::ingest(&ordinary).unwrap().book;
    assert_ne!(
        ordinary_book.meta.author.as_deref(),
        Some("Inherited Author")
    );
    assert!(!run(&["workspace", "Workspace.toml", "--build"])
        .status
        .success());
    assert!(
        !run(&["workspace", "Workspace.toml", "--book", "future", "--build"])
            .status
            .success()
    );
    assert!(!run(&[
        "workspace",
        "Workspace.toml",
        "--book",
        "escapes",
        "--build"
    ])
    .status
    .success());
    assert!(!escape.join("output").exists());
    let scoped = read_json(run(&[
        "workspace",
        "Workspace.toml",
        "--book",
        "one",
        "--build",
    ]));
    assert_eq!(scoped["id"], "one");
    let artifact = std::path::PathBuf::from(scoped["epub"].as_str().unwrap());
    assert_eq!(
        artifact.canonicalize().unwrap(),
        project
            .join("output/workspace/book-one/Standalone.epub")
            .canonicalize()
            .unwrap()
    );
    let effective_book = abf_ingest::ingest(&artifact).unwrap().book;
    assert_eq!(
        effective_book.meta.author.as_deref(),
        Some("Inherited Author")
    );
    assert_eq!(std::fs::read(&ordinary).unwrap(), before);
    assert_eq!(std::fs::read_to_string(&catalog).unwrap(), catalog_contents);
    assert_eq!(
        std::fs::read_to_string(project.join("body.md")).unwrap(),
        "# Body\n\nUnmodified local manuscript.\n"
    );
    assert_eq!(std::fs::read_to_string(&bookfile).unwrap(), original);
    std::fs::remove_dir_all(fixture).unwrap();
}
