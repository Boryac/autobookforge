use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

#[test]
fn foldout_cli_runs_physical_proof_and_rejects_unsafe_or_invalid_output() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("abf-foldout-cli-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let manifest = json!({
        "schema_version":1, "spread_index":1,
        "print":{
            "trim_width_mm":100, "trim_height_mm":100, "bleed_mm":3,
            "inner_margin_mm":12, "outer_margin_mm":10, "top_margin_mm":10,
            "bottom_margin_mm":10, "paper_caliper_mm":0.1, "page_count":4
        },
        "flap":{"flap_width_mm":55,"tuck_clearance_mm":20},
        "flap_label":"Flap & <proof>"
    });
    let run = |src: &str, out: &str| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&dir)
            .args(["foldout-proof", src, "--out", out])
            .output()
            .unwrap()
    };
    let bytes = serde_json::to_vec(&manifest).unwrap();
    fs::write(dir.join("fold.json"), &bytes).unwrap();
    let generated = run("fold.json", "fold.svg");
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let report: Value = serde_json::from_slice(&generated.stdout).unwrap();
    assert_eq!(report["kind"], "right_fold_in_geometry_proof");
    assert_eq!(report["spread_index"], 1);
    let svg_path = dir.join("fold.svg");
    let svg = fs::read_to_string(&svg_path).unwrap();
    assert!(svg.contains(r#"width="261mm" height="106mm""#));
    assert!(svg.contains(r#"data-guide="binding-fold" x1="103""#));
    assert!(svg.contains(r#"data-guide="flap-hinge" x1="203""#));
    assert!(svg.contains("Flap &amp; &lt;proof&gt;"));
    assert!(!svg.contains("href="));
    assert!(!run("fold.json", "fold.svg").status.success());
    assert!(!run("fold.json", "fold.json").status.success());
    assert!(!run("fold.json", "no-parent/fold.svg").status.success());
    assert_eq!(fs::read_to_string(&svg_path).unwrap(), svg);
    assert_eq!(fs::read(dir.join("fold.json")).unwrap(), bytes);

    for (label, changed, error) in [
        (
            "absent",
            {
                let mut m = manifest.clone();
                m["spread_index"] = json!(0);
                m
            },
            "two numbered facing leaves",
        ),
        (
            "overlap",
            {
                let mut m = manifest.clone();
                m["flap"]["flap_width_mm"] = json!(89);
                m
            },
            "binding fold",
        ),
        (
            "extra",
            {
                let mut m = manifest.clone();
                m["flap"]["unexpected"] = json!(true);
                m
            },
            "expected JSON fields",
        ),
        (
            "label",
            {
                let mut m = manifest.clone();
                m["flap_label"] = json!("two\nlines");
                m
            },
            "one nonblank line",
        ),
    ] {
        let input = format!("{label}.json");
        fs::write(dir.join(&input), serde_json::to_vec(&changed).unwrap()).unwrap();
        let output = format!("{label}.svg");
        let denied = run(&input, &output);
        assert!(!denied.status.success(), "{label}");
        assert!(
            String::from_utf8_lossy(&denied.stderr).contains(error),
            "{label}: {:?}",
            denied.stderr
        );
        assert!(!dir.join(output).exists());
    }
    fs::remove_dir_all(dir).unwrap();
}
