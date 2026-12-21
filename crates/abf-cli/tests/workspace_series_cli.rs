#![cfg(windows)]
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn entire_series_uses_resolved_snapshot_and_builds_only_to_new_external_run() {
    let fixture = std::env::temp_dir().join(format!(
        "abf-series-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let library = fixture.join("library");
    for id in ["one", "two"] {
        fs::create_dir_all(library.join(id)).unwrap();
    }
    let workspace = r#"
[defaults.book]
publisher="Workspace Press"
[series.local-books]
name="Local Editions"
[series.local-books.defaults.book]
publisher="Shared Series Press"
[series.local-books.defaults.style]
template="penguin-minimal"
[series.other-books]
name="Different Series"
[[books]]
id="two"
bookfile="two/Bookfile.toml"
series="local-books"
[[books]]
id="one"
bookfile="one/Bookfile.toml"
series="local-books"
[[books]]
id="outside-selection"
bookfile="not-present/Bookfile.toml"
series="other-books"
"#;
    let sources = "# Chapter\n\nA ledger rested by the window.\n";
    let one = "[book]\ntitle='First fixture'\n[[chapters]]\nsource='body.md'\n[visual]\nemit_artwork=false\n";
    let two = "[book]\ntitle='Second fixture'\npublisher='Member Override Press'\n[[chapters]]\nsource='body.md'\n[visual]\nemit_artwork=false\n";
    fs::write(library.join("Workspace.toml"), workspace).unwrap();
    for (id, bookfile) in [("one", one), ("two", two)] {
        fs::write(library.join(id).join("Bookfile.toml"), bookfile).unwrap();
        fs::write(library.join(id).join("body.md"), sources).unwrap();
    }
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&fixture)
            .args(["workspace", "library/Workspace.toml"])
            .args(args)
            .output()
            .unwrap()
    };
    let json = |out: Output| -> Value {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let review = json(run(&["--series", "local-books"]));
    assert_eq!(review["ready"], true);
    assert_eq!(review["publication_approved"], false);
    assert_eq!(review["members"][0]["id"], "one");
    assert_eq!(review["members"][1]["id"], "two");
    assert_eq!(review["members"][0]["template"], "penguin-minimal");
    assert_eq!(review["members"][1]["publisher"], "Member Override Press");
    assert_eq!(fs::read_dir(&fixture).unwrap().count(), 1);
    assert!(
        !run(&["--series", "other-books", "--series-out", "will-not-exist"])
            .status
            .success()
    );
    assert!(!fixture.join("will-not-exist").exists());
    assert!(
        !run(&[
            "--series",
            "local-books",
            "--series-out",
            "library/forbidden"
        ])
        .status
        .success()
    );
    assert!(!library.join("forbidden").exists());
    let selected_source = library.join("two/body.md");
    fs::write(
        &selected_source,
        "# Chapter\n\nInvalid decoded replacement: \u{fffd}\n",
    )
    .unwrap();
    let blocked = run(&["--series", "local-books"]);
    assert!(!blocked.status.success());
    let blocked: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(blocked["ready"], false);
    assert_eq!(blocked["members"][1]["gate"]["ready"], false);
    assert!(
        !run(&["--series", "local-books", "--series-out", "all-or-none"])
            .status
            .success()
    );
    assert!(!fixture.join("all-or-none").exists());
    fs::write(&selected_source, sources).unwrap();
    let output = json(run(&[
        "--series",
        "local-books",
        "--series-out",
        "complete",
    ]));
    assert_eq!(output["series"], "local-books");
    for (n, id, publisher) in [
        (0, "one", "Shared Series Press"),
        (1, "two", "Member Override Press"),
    ] {
        assert_eq!(output["artifacts"][n]["id"], id);
        let rel = output["artifacts"][n]["epub"].as_str().unwrap();
        let path = fixture.join("complete").join(rel);
        assert!(path.starts_with(fixture.join("complete").join(format!("book-{id}"))));
        let native = abf_ingest::ingest(&path).unwrap().book;
        assert_eq!(native.meta.publisher.as_deref(), Some(publisher));
    }
    let retained = fixture.join("complete/retained");
    fs::write(&retained, "unrelated").unwrap();
    assert!(
        !run(&["--series", "local-books", "--series-out", "complete"])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(retained).unwrap(), "unrelated");
    assert!(!fixture.join("complete/INCOMPLETE").exists());
    assert_eq!(
        fs::read_to_string(library.join("Workspace.toml")).unwrap(),
        workspace
    );
    for (id, bookfile) in [("one", one), ("two", two)] {
        assert_eq!(
            fs::read_to_string(library.join(id).join("Bookfile.toml")).unwrap(),
            bookfile
        );
        assert_eq!(
            fs::read_to_string(library.join(id).join("body.md")).unwrap(),
            sources
        );
        assert!(!library.join(id).join("output").exists());
    }
}
