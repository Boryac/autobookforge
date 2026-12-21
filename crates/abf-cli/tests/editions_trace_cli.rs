use abf_project::history::{HISTORY_FILE, SNAPSHOT_DIR, load_history};
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn edition_trace_shows_real_nearest_predecessors_without_following_any_archive_path() {
    let synthetic = std::env::temp_dir().join(format!(
        "abf-lineage-trace-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&synthetic).unwrap();
    let source = synthetic.join("Harbor.md");
    let out = synthetic.join("output");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&synthetic)
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |result: Output| {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    };
    let decoded = |result: Output| -> Value { serde_json::from_slice(&ok(result)).unwrap() };
    let mut archives = Vec::new();
    let mut source_text = String::new();
    for (n, (id, kind, parent)) in [
        ("v1", "first", None),
        ("revised", "revised", Some("v1")),
        ("expanded", "expanded", Some("v1")),
        ("further", "revised", Some("revised")),
    ]
    .into_iter()
    .enumerate()
    {
        source_text = format!("# Harbor\n\nA coastal observation for edition number {n}.\n");
        fs::write(&source, &source_text).unwrap();
        ok(run(&["convert", "Harbor.md", "--out", "output"]));
        let snapshot = load_history(&out).entries[0].snapshot.clone();
        let archive = out.join(SNAPSHOT_DIR).join(&snapshot).join("Harbor.epub");
        let prior = fs::read(&archive).unwrap();
        archives.push((archive, prior));
        let count = n.to_string();
        let mut args = vec![
            "editions",
            "output",
            "add",
            id,
            "--title",
            "Private title label",
            "--kind",
            kind,
            "--snapshot",
            &snapshot,
            "--expected-count",
            &count,
            "--change",
            "Private editorial note",
        ];
        if let Some(parent) = parent {
            args.extend(["--parent", parent]);
        }
        ok(run(&args));
    }
    let state = out.join(".abf-editions.json");
    let before = fs::read(&state).unwrap();
    let history = fs::read(out.join(HISTORY_FILE)).unwrap();
    let trace = |selected: &str, other: Option<&str>| {
        let mut args = vec!["editions", "output", "trace", selected];
        if let Some(other) = other {
            args.extend(["--relative-to", other]);
        }
        run(&args)
    };
    let ids = |path: &Value| {
        path.as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].clone())
            .collect::<Vec<_>>()
    };
    let alone = decoded(trace("further", None));
    assert_eq!(
        ids(&alone["selected_path"]),
        vec![json!("v1"), json!("revised"), json!("further")]
    );
    assert_eq!(alone["relationship"], "single_selection");
    assert_eq!(alone["archive_files_checked"], false);
    assert!(alone["relative_path"].is_null());
    let fork = decoded(trace("further", Some("expanded")));
    assert_eq!(fork["relationship"], "diverged");
    assert_eq!(fork["common_predecessor"], "v1");
    assert_eq!(
        ids(&fork["selected_path"]),
        vec![json!("v1"), json!("revised"), json!("further")]
    );
    assert_eq!(
        ids(&fork["relative_path"]),
        vec![json!("v1"), json!("expanded")]
    );
    assert_eq!(fork["relative_path"][1]["kind"], "expanded");
    let descended = decoded(trace("further", Some("revised")));
    assert_eq!(descended["relationship"], "relative_is_ancestor");
    assert_eq!(descended["common_predecessor"], "revised");
    assert_eq!(
        ids(&descended["selected_path"]),
        vec![json!("revised"), json!("further")]
    );
    assert_eq!(
        decoded(trace("revised", Some("further")))["relationship"],
        "selected_is_ancestor"
    );
    assert_eq!(
        decoded(trace("v1", Some("v1")))["relationship"],
        "same_edition"
    );
    assert!(!trace("missing", None).status.success());
    assert!(!trace("further", Some("../wrong")).status.success());
    let raw = String::from_utf8(ok(trace("further", Some("expanded")))).unwrap();
    assert!(!raw.contains("Private"));
    assert!(!raw.contains(".abf-snapshots"));
    assert_eq!(fs::read(&state).unwrap(), before);
    assert_eq!(fs::read(out.join(HISTORY_FILE)).unwrap(), history);
    assert_eq!(fs::read_to_string(&source).unwrap(), source_text);
    for (archive, exact) in &archives {
        assert_eq!(fs::read(archive).unwrap(), *exact);
    }

    // A missing real archive cannot affect this deliberately metadata-only trace.
    fs::remove_file(&archives[0].0).unwrap();
    decoded(trace("further", Some("expanded")));
    fs::write(&archives[0].0, &archives[0].1).unwrap();
    // An untrusted copied catalog with missing ancestry or a cycle refuses.
    let mut corrupt: Value = serde_json::from_slice(&before).unwrap();
    corrupt["editions"]["revised"]["parent"] = "missing-parent".into();
    fs::write(&state, serde_json::to_vec(&corrupt).unwrap()).unwrap();
    assert!(!trace("further", None).status.success());
    corrupt["editions"]["revised"]["parent"] = "further".into();
    let cyclic = serde_json::to_vec(&corrupt).unwrap();
    fs::write(&state, &cyclic).unwrap();
    assert!(!trace("further", None).status.success());
    assert_eq!(fs::read(&state).unwrap(), cyclic);
    fs::write(&state, &before).unwrap();
}
