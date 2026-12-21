#![cfg(windows)]
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn series_recipe_reports_exact_winning_layers_without_opening_manuscripts() {
    let fixture = std::env::temp_dir().join(format!(
        "abf-series-origins-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    for id in ["one", "two"] {
        fs::create_dir_all(fixture.join(id)).unwrap();
    }
    let catalog = r#"
[defaults.book]
publisher="Workspace press"
[defaults.layout]
vertical=true

[series.fiction]
name="Fiction library"
[series.fiction.defaults.book]
publisher="Series press"
[series.fiction.defaults.style]
template="penguin-minimal"
[series.fiction.defaults.proofread]
terms=["Shared term"]
[series.other]
name="Do not open"

[[books]]
id="two"
bookfile="two/Bookfile.toml"
series="fiction"
[[books]]
id="one"
bookfile="one/Bookfile.toml"
series="fiction"
[[books]]
id="unavailable"
bookfile="missing/Bookfile.toml"
series="other"
"#;
    let first = "[book]\ntitle='Fiction 1'\n[[chapters]]\nsource='not-loaded-a.md'\n[assets]\nbibliography='not-loaded.bib'\n";
    let second = "[book]\ntitle='Fiction 2'\npublisher='Member press'\nseries_name='Printed 2'\n[layout]\nvertical=false\n[proofread]\nterms=[]\n[style]\ntemplate='penguin-minimal'\n[[chapters]]\nsource='not-loaded-b.md'\n";
    fs::write(fixture.join("Workspace.toml"), catalog).unwrap();
    fs::write(fixture.join("one/Bookfile.toml"), first).unwrap();
    fs::write(fixture.join("two/Bookfile.toml"), second).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&fixture)
            .args(["workspace", "Workspace.toml"])
            .args(args)
            .output()
            .unwrap()
    };
    let parse = |out: Output| -> Value {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let report = parse(run(&["--series", "fiction", "--show-origins"]));
    assert_eq!(report["read_only"], true);
    assert_eq!(report["manuscripts_checked"], false);
    assert_eq!(report["series"], "fiction");
    assert_eq!(report["members"][0]["id"], "one");
    assert_eq!(report["members"][1]["id"], "two");
    let a = &report["members"][0]["fields"];
    let b = &report["members"][1]["fields"];
    assert_eq!(
        a["book.publisher"],
        json!({"value":"Series press","origin":"series","replaces":"workspace"})
    );
    assert_eq!(
        b["book.publisher"],
        json!({"value":"Member press","origin":"book","replaces":"series"})
    );
    assert_eq!(a["book.series_name"]["origin"], "series");
    assert_eq!(
        b["book.series_name"],
        json!({"value":"Printed 2","origin":"book","replaces":"series"})
    );
    assert_eq!(a["layout.vertical"]["origin"], "workspace");
    assert_eq!(
        b["layout.vertical"],
        json!({"value":false,"origin":"book","replaces":"workspace"})
    );
    assert_eq!(b["proofread.terms"]["value"], json!([]));
    assert_eq!(b["proofread.terms"]["replaces"], "series");
    assert_eq!(
        b["style.template"],
        json!({"value":"penguin-minimal","origin":"book","replaces":"series"})
    );
    assert_eq!(b["style.base_font_size"]["origin"], "builtin");
    let exact = parse(run(&["--book", "two"]));
    assert_eq!(
        exact["effective_bookfile"]["layout"]["vertical"],
        b["layout.vertical"]["value"]
    );
    assert_eq!(
        exact["effective_bookfile"]["proofread"]["terms"],
        b["proofread.terms"]["value"]
    );
    let serialized = serde_json::to_string(&report).unwrap();
    assert!(!serialized.contains("not-loaded"));
    assert!(!serialized.contains("missing/Bookfile"));
    assert!(
        !run(&["--series", "other", "--show-origins"])
            .status
            .success()
    );
    assert!(
        !run(&[
            "--series",
            "fiction",
            "--show-origins",
            "--series-out",
            "forbidden"
        ])
        .status
        .success()
    );
    assert!(
        !run(&["--series", "fiction"]).status.success(),
        "ordinary preflight should actually need sources"
    );
    assert!(!fixture.join("forbidden").exists());
    assert_eq!(
        fs::read_to_string(fixture.join("Workspace.toml")).unwrap(),
        catalog
    );
    assert_eq!(
        fs::read_to_string(fixture.join("one/Bookfile.toml")).unwrap(),
        first
    );
    assert_eq!(
        fs::read_to_string(fixture.join("two/Bookfile.toml")).unwrap(),
        second
    );
    assert_eq!(fs::read_dir(&fixture).unwrap().count(), 3);
}
