use serde_json::{json, Value};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn distribution_cli_prices_local_publications_and_rejects_conflicting_writes() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "abf-distribution-cli-{}-{stamp}",
        std::process::id()
    ));
    let project = root.join("book");
    std::fs::create_dir_all(project.join("output")).unwrap();
    let bookfile = "[book]\ntitle='Fixture'\n";
    std::fs::write(project.join("Bookfile.toml"), bookfile).unwrap();
    std::fs::write(project.join("output/Fixture.epub"), b"Original artifact").unwrap();
    let save_json = |name: &str, value: &Value| {
        std::fs::write(root.join(name), serde_json::to_vec(value).unwrap()).unwrap();
    };
    let product = json!({"sku":"PAPER-1","edition_id":"first","format":"paperback","isbn":"978-0-306-40615-7"});
    let offer = json!({"status":"listed","price":{"currency":"USD","minor":1299},
        "promotions":[{"starts_at":1735689600,"ends_at":1735776000,"minor":999}]});
    save_json("product.json", &product);
    save_json("offer.json", &offer);
    let mut bad = product.clone();
    bad["isbn"] = "9780306406158".into();
    save_json("bad-isbn.json", &bad);
    let mut paused = offer.clone();
    paused["status"] = "paused".into();
    save_json("paused.json", &paused);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(["distribution", "book"])
            .args(args)
            .output()
            .unwrap()
    };
    let reported = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value["portal_status"], "not_connected");
        value["local_catalog"].clone()
    };
    let state = project.join(".abf-distribution.json");
    let lock = project.join(".abf-distribution.cli-lock");
    assert!(reported(run(&["list"]))["products"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(!state.exists());
    assert!(!run(&["add-product", "bad-isbn.json"]).status.success());
    assert!(!state.exists());
    std::fs::write(&lock, "").unwrap();
    assert!(!run(&["add-product", "product.json"]).status.success());
    std::fs::remove_file(lock).unwrap();
    assert_eq!(
        reported(run(&["add-product", "product.json"]))["product"]["isbn"],
        "9780306406157"
    );
    assert!(!run(&["add-product", "product.json"]).status.success());
    let update = |file, flag, expected| {
        let mut args = vec!["set-offer", "PAPER-1", "--channel", "kdp", file, flag];
        if let Some(expected) = expected {
            args.push(expected);
        }
        run(&args)
    };
    reported(update("offer.json", "--expect-absent", None));
    assert!(!update("paused.json", "--expect-absent", None)
        .status
        .success());
    let during = reported(run(&[
        "price",
        "PAPER-1",
        "--channel",
        "kdp",
        "--at",
        "1735689600",
    ]));
    assert_eq!(
        during["visible_price"],
        json!({"currency":"USD","minor":999})
    );
    let after = reported(run(&[
        "price",
        "PAPER-1",
        "--channel",
        "kdp",
        "--at",
        "1735776000",
    ]));
    assert_eq!(
        after["visible_price"],
        json!({"currency":"USD","minor":1299})
    );
    assert!(reported(run(&[
        "price",
        "PAPER-1",
        "--channel",
        "apple-books",
        "--at",
        "1735689600"
    ]))["visible_price"]
        .is_null());
    assert!(
        !update("paused.json", "--expect-current", Some("paused.json"))
            .status
            .success()
    );
    reported(update(
        "paused.json",
        "--expect-current",
        Some("offer.json"),
    ));
    assert!(reported(run(&[
        "price",
        "PAPER-1",
        "--channel",
        "kdp",
        "--at",
        "1735689600"
    ]))["visible_price"]
        .is_null());
    assert_eq!(
        std::fs::read_to_string(project.join("Bookfile.toml")).unwrap(),
        bookfile
    );
    assert_eq!(
        std::fs::read(project.join("output/Fixture.epub")).unwrap(),
        b"Original artifact"
    );
    assert_eq!(
        std::fs::read_dir(project.join("output")).unwrap().count(),
        1
    );
    std::fs::remove_dir_all(root).unwrap();
}
