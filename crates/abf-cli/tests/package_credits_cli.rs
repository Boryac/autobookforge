use serde_json::{json, Value};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn package_credits_cli_exports_selected_rights_without_importing_unselected_payloads() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "abf-package-credit-cli-{}-{stamp}",
        std::process::id()
    ));
    let choices = root.join("selection");
    let package = choices.join("art");
    std::fs::create_dir_all(&package).unwrap();
    let source = "# Sample\n\nOriginal standalone narrative.\n";
    std::fs::write(root.join("manuscript.md"), source).unwrap();
    std::fs::write(package.join("selected.png"), b"selected-image-payload").unwrap();
    std::fs::write(package.join("other.png"), b"unselected-image-payload").unwrap();
    std::fs::write(package.join("notice.txt"), "Selected license notice.").unwrap();
    let manifest = json!({"schema_version":1,"id":"art-pack","version":"1.2.0","kind":"asset","files":[
        {"id":"chosen","path":"selected.png","kind":"image","title":"Chosen illustration","creator":"Selected Creator",
        "source":"https://art.example/chosen","license":"MIT","notice":"notice.txt"},
        {"id":"omitted","path":"other.png","kind":"image","title":"Unselected Credit Marker","creator":"Omitted Creator",
        "source":"https://art.example/omitted","license":"CC-BY-NC-4.0","notice":null}
    ]});
    let write = |path: &std::path::Path, value: &Value| {
        std::fs::write(path, serde_json::to_vec(value).unwrap()).unwrap()
    };
    let manifest_path = package.join("abf-package.json");
    write(&manifest_path, &manifest);
    let selection = json!({"schema_version":1,"packages":[{"folder":"art","id":"art-pack","version":"1.2.0","files":["chosen"]}]});
    let selection_path = choices.join("materials.json");
    write(&selection_path, &selection);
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
        )
    };
    ok(run(&["convert", "manuscript.md", "--out", "ordinary"]));
    let ordinary = std::fs::read_dir(root.join("ordinary"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "epub"))
        .unwrap();
    let before = std::fs::read(&ordinary).unwrap();
    let build = |output| {
        run(&[
            "package-credits",
            "manuscript.md",
            "--selection",
            "selection/materials.json",
            "--out",
            output,
        ])
    };
    let mut invalid = selection.clone();
    invalid["packages"][0]["folder"] = "../selection/art".into();
    write(&selection_path, &invalid);
    assert!(!build("scope-refused").status.success());
    assert!(!root.join("scope-refused").exists());
    invalid = selection.clone();
    invalid["packages"][0]["version"] = "2.0.0".into();
    write(&selection_path, &invalid);
    assert!(!build("version-refused").status.success());
    assert!(!root.join("version-refused").exists());
    invalid = selection.clone();
    invalid["packages"][0]["files"] = json!(["omitted"]);
    write(&selection_path, &invalid);
    assert!(!build("nc-refused").status.success());
    assert!(!root.join("nc-refused").exists());
    write(&selection_path, &selection);
    let built = build("credited");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let result: Value = serde_json::from_slice(&built.stdout).unwrap();
    assert_eq!(result["selected_files"], 1);
    assert_eq!(result["package_payloads_embedded"], false);
    let epub = std::path::PathBuf::from(result["epub"].as_str().unwrap());
    let rights = std::path::PathBuf::from(result["rights_page"].as_str().unwrap());
    let rights_text = std::fs::read_to_string(rights).unwrap();
    assert!(rights_text.contains("Selected Creator"));
    assert!(rights_text.contains("Selected license notice."));
    assert!(!rights_text.contains("Unselected Credit Marker"));
    assert!(!rights_text.contains("omitted"));
    let book = abf_ingest::ingest(&epub).unwrap().book;
    let text = book
        .chapters
        .iter()
        .flat_map(|c| c.blocks.iter().map(|b| b.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Original standalone narrative."));
    assert!(text.contains("Selected Creator"));
    assert!(!text.contains("Unselected Credit Marker"));
    assert!(!build("credited").status.success());
    assert_eq!(std::fs::read(ordinary).unwrap(), before);
    assert_eq!(
        std::fs::read_to_string(root.join("manuscript.md")).unwrap(),
        source
    );
    assert_eq!(
        std::fs::read_to_string(manifest_path).unwrap(),
        serde_json::to_string(&manifest).unwrap()
    );
    std::fs::remove_dir_all(root).unwrap();
}
