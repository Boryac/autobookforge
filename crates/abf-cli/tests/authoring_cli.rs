use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn fixture(label: &str) -> PathBuf {
    let tick = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "abf-authoring-{label}-{}-{tick}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn magazine_cli_emits_millimetre_svg_and_safe_selected_raster() {
    let root = fixture("magazine");
    let design = root.join("design");
    std::fs::create_dir(&design).unwrap();
    let hex="89504e470d0a1a0a0000000d4948445200000004000000020802000000f0caea340000001549444154789c633821220244221a2780880199030064ba07d1561482920000000049454e44ae426082";
    let png: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    std::fs::write(design.join("art.png"), &png).unwrap();
    std::fs::write(root.join("outside.png"), &png).unwrap();
    let manifest = design.join("spread.json");
    let mut plan = json!({
        "schema_version":1,
        "print":{"trim_width_mm":100,"trim_height_mm":100,"bleed_mm":3,"inner_margin_mm":10,"outer_margin_mm":10,
          "top_margin_mm":10,"bottom_margin_mm":10,"paper_caliper_mm":0.1,"page_count":4},
        "spread_index":1,
        "grid":{"columns_per_page":2,"column_gap_mm":4,"line_height_mm":5,"minimum_run_mm":10},
        "lines":[{"page":2,"column":0,"run":0,"text":"First & <marker>"},{"page":3,"column":0,"run":0,"text":"Facing page"}],
        "artwork":{"description":"Asset <placeholder>","placement":{"bounds":{"x":53,"y":23,"width":100,"height":40},
          "allow_outer_bleed":false,"fold_keepout_mm":3,"wrap_shape":"ellipse","wrap_padding_mm":2}}
    });
    let save =
        |value: &Value| std::fs::write(&manifest, serde_json::to_vec(value).unwrap()).unwrap();
    let run = |out| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["magazine-print-proof", "design/spread.json", "--out", out])
            .output()
            .unwrap()
    };
    save(&plan);
    assert_eq!(ok(run("placeholder.svg"))["authored_runs"], 2);
    let proof = std::fs::read_to_string(root.join("placeholder.svg")).unwrap();
    assert!(proof.contains(r#"width="206mm" height="106mm""#));
    assert!(proof.contains("First &amp; &lt;marker&gt;"));
    assert!(proof.contains("art-page-2") && proof.contains("art-page-3"));
    assert!(proof.contains("Asset &lt;placeholder&gt;"));
    assert!(!proof.contains("data:image"));
    assert!(!run("placeholder.svg").status.success());
    assert_eq!(
        std::fs::read_to_string(root.join("placeholder.svg")).unwrap(),
        proof
    );
    plan["artwork"]["png"] = "art.png".into();
    save(&plan);
    ok(run("illustrated.svg"));
    let svg = std::fs::read_to_string(root.join("illustrated.svg")).unwrap();
    assert_eq!(svg.matches("data:image/png;base64,").count(), 1);
    assert!(svg.contains("art-page-2") && svg.contains("art-page-3"));
    plan["artwork"]["png"] = "../outside.png".into();
    save(&plan);
    assert!(!run("outside.svg").status.success());
    assert!(!root.join("outside.svg").exists());
    plan["artwork"] = Value::Null;
    plan["lines"][1] = plan["lines"][0].clone();
    save(&plan);
    assert!(!run("duplicate.svg").status.success());
    assert!(!root.join("duplicate.svg").exists());
    assert_eq!(std::fs::read(design.join("art.png")).unwrap(), png);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn interactive_cli_writes_quiz_glossary_and_internal_branch_without_overwrite() {
    let root = fixture("interactive");
    let body="# First Chapter\n\nOriginal local manuscript.\n\n# Second Chapter\n\nBranch destination.\n";
    std::fs::write(root.join("book.md"), body).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .arg("interactive-book")
            .args(args)
            .output()
            .unwrap()
    };
    let map = ok(run(&["map", "book.md"]));
    let first = map["chapters"][0]["id"].as_str().unwrap();
    let second = map["chapters"][1]["id"].as_str().unwrap();
    let mut manifest = json!({"schema_version":1,"interactions":[
        {"chapter_id":first,"interaction":{"type":"quiz","prompt":"Question <script>escaped</script>","choices":["one","two"],"answer":1,"explanation":"Answer insight"}},
        {"chapter_id":first,"interaction":{"type":"glossary","term":"Reread","definition":"To read again."}},
        {"chapter_id":first,"interaction":{"type":"branch","prompt":"Where next?","choices":[{"label":"Start again","target_chapter_id":first},{"label":"Continue","target_chapter_id":second}]}}
    ]});
    let input = root.join("interactions.json");
    let save = |v: &Value| std::fs::write(&input, serde_json::to_vec(v).unwrap()).unwrap();
    save(&manifest);
    let build = |out| {
        run(&[
            "build",
            "book.md",
            "--interactions",
            "interactions.json",
            "--out",
            out,
        ])
    };
    let made = ok(build("book.html"));
    assert_eq!(made["interactions"], 3);
    let file = root.join("book.html");
    let html = std::fs::read_to_string(&file).unwrap();
    assert!(html.contains("Original local manuscript."));
    assert!(html.contains("Question &lt;script&gt;escaped&lt;/script&gt;"));
    assert!(!html.contains("<script"));
    assert!(
        html.contains("<details")
            && html.contains("Answer insight")
            && html.contains("To read again.")
    );
    assert!(html.contains(r##"href="#chapter-2">Continue"##));
    assert!(!build("book.html").status.success());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), html);
    manifest["interactions"][2]["interaction"]["choices"][1]["target_chapter_id"] =
        "missing".into();
    save(&manifest);
    assert!(!build("missing.html").status.success());
    assert!(!root.join("missing.html").exists());
    manifest["interactions"][2]["interaction"]["choices"][1]["target_chapter_id"] = second.into();
    manifest["interactions"][0]["interaction"]["extra_html"] = "<b>ignored?</b>".into();
    save(&manifest);
    assert!(!build("unknown-field.html").status.success());
    assert!(!root.join("unknown-field.html").exists());
    assert_eq!(std::fs::read_to_string(root.join("book.md")).unwrap(), body);
    std::fs::remove_dir_all(root).unwrap();
}
