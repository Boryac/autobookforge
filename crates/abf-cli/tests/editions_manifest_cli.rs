#![cfg(windows)]
use abf_project::history::{SNAPSHOT_DIR, load_history};
use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn edition_comparison_uses_only_exact_manifests_bound_to_real_parent_and_child() {
    let root = std::env::temp_dir().join(format!(
        "abf-edition-diff-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let old = "[book]\ntitle='Lineage Harbor'\npublisher='Synthetic Earlier Press'\n[[chapters]]\nsource='a.md'\n[[chapters]]\nsource='b.md'\n[visual]\nemit_artwork=false\n";
    let new = "[book]\ntitle='Lineage Harbor'\npublisher='Synthetic Later Press'\n[[chapters]]\nsource='b.md'\n[[chapters]]\nsource='a.md'\n[visual]\nemit_artwork=false\n";
    fs::write(root.join("old.toml"), old).unwrap();
    fs::write(root.join("new.toml"), new).unwrap();
    fs::write(
        root.join("a.md"),
        "# Starting pier\n\nA short note at the river pier.\n",
    )
    .unwrap();
    fs::write(
        root.join("b.md"),
        "# Closing hill\n\nA short note from the hillside.\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    let json = |out: Output| -> Value { serde_json::from_slice(&ok(out)).unwrap() };
    let out = root.join("output");
    let build = |manifest| {
        ok(run(&["build", "--bookfile", manifest]));
        load_history(&out).entries[0].snapshot.clone()
    };
    let first = build("old.toml");
    let second = build("new.toml");
    assert_ne!(first, second);
    let archive = |id: &str| out.join(SNAPSHOT_DIR).join(id).join("Lineage_Harbor.epub");
    let original_first = fs::read(archive(&first)).unwrap();
    let original_second = fs::read(archive(&second)).unwrap();
    let register = |id: &str,
                    kind: &str,
                    snapshot: &str,
                    count: &str,
                    parent: Option<&str>,
                    manifest: Option<&str>| {
        let mut args = vec![
            "editions",
            "output",
            "add",
            id,
            "--title",
            "Synthetic",
            "--kind",
            kind,
            "--snapshot",
            snapshot,
            "--expected-count",
            count,
        ];
        if let Some(p) = parent {
            args.extend(["--parent", p]);
        }
        if let Some(m) = manifest {
            args.extend(["--manifest", m]);
        }
        run(&args)
    };
    assert_eq!(
        json(register(
            "first",
            "first",
            &first,
            "0",
            None,
            Some("old.toml")
        ))["edition"]["manifest_blake3"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(
        json(register(
            "second",
            "revised",
            &second,
            "1",
            Some("first"),
            Some("new.toml")
        ))["count"],
        2
    );
    assert_eq!(
        json(register(
            "legacy",
            "expanded",
            &second,
            "2",
            Some("first"),
            None
        ))["count"],
        3
    );
    let state = out.join(".abf-editions.json");
    let before = fs::read(&state).unwrap();
    let compare = |child: &str, p: &str, c: &str| {
        run(&[
            "editions",
            "output",
            "compare",
            child,
            "--parent-manifest",
            p,
            "--child-manifest",
            c,
        ])
    };
    let raw = ok(compare("second", "old.toml", "new.toml"));
    let diff: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(diff["before"]["id"], "first");
    assert_eq!(diff["after"]["id"], "second");
    assert_eq!(diff["verified_artifact_provenance"], false);
    assert_eq!(diff["diff"]["compared_referenced_content"], false);
    assert!(
        diff["diff"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["field"] == "book.publisher")
    );
    assert!(
        diff["diff"]["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["reordered"] == true)
    );
    let shown = String::from_utf8(raw).unwrap();
    for confidential in [
        "Synthetic Earlier Press",
        "Synthetic Later Press",
        "a.md",
        "old.toml",
        "new.toml",
        "A short note",
    ] {
        assert!(!shown.contains(confidential));
    }
    fs::write(
        root.join("modified.toml"),
        format!("{new}\n# byte change only\n"),
    )
    .unwrap();
    for (id, p, c) in [
        ("second", "new.toml", "old.toml"),
        ("second", "old.toml", "modified.toml"),
        ("second", "old.toml", "absent.toml"),
        ("legacy", "old.toml", "new.toml"),
        ("first", "old.toml", "old.toml"),
    ] {
        assert!(!compare(id, p, c).status.success());
    }
    assert_eq!(fs::read(&state).unwrap(), before);
    assert_eq!(fs::read_to_string(root.join("old.toml")).unwrap(), old);
    assert_eq!(fs::read_to_string(root.join("new.toml")).unwrap(), new);
    assert_eq!(fs::read(archive(&first)).unwrap(), original_first);
    assert_eq!(fs::read(archive(&second)).unwrap(), original_second);
    assert!(!out.join(".abf-editions.cli-lock").exists());
}
