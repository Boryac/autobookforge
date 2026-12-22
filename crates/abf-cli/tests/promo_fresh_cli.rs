#![cfg(windows)]

use std::{fs, path::PathBuf, process::Command};

const ROLES: [(&str, u32, u32); 5] = [
    ("ecommerce-main.svg", 800, 800), ("detail-long.svg", 800, 2000),
    ("social-share.svg", 1200, 630), ("audiobook-square.svg", 1200, 1200), ("banner.svg", 1200, 400),
];

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for name in ["new", "same", "race", "legacy"] {
            let dir = self.0.join(name);
            for (file, _, _) in ROLES { let _ = fs::remove_file(dir.join(file)); }
            let _ = fs::remove_dir(dir);
        }
        let _ = fs::remove_file(self.0.join("occupied"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn fresh_promo_creates_one_complete_deterministic_kit_without_clobber() {
    let root = std::env::temp_dir().join(format!("abf-fresh-promo-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Fixture(root);
    let root = &fixture.0;
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
        cmd.current_dir(root).args(["promo", "--title", "雾灯小记", "--author", "作者 <tag> & 正文", "--palette", "1"]);
        cmd
    };
    let run = |args: &[&str]| command().args(args).output().unwrap();
    let fresh = run(&["--fresh", "--out", "new"]);
    assert!(fresh.status.success(), "{}", String::from_utf8_lossy(&fresh.stderr));
    assert!(run(&["--fresh", "--out", "same"]).status.success());
    let initial: Vec<_> = ROLES.iter().map(|(name, w, h)| {
        let bytes = fs::read(root.join("new").join(name)).unwrap();
        assert_eq!(bytes, fs::read(root.join("same").join(name)).unwrap());
        let svg = std::str::from_utf8(&bytes).unwrap();
        assert!(svg.contains(&format!("width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"")));
        assert!(!svg.contains("<tag>"));
        assert!(!svg.contains("<script"));
        bytes
    }).collect();
    assert_eq!(fs::read_dir(root.join("new")).unwrap().count(), 5);
    assert!(!run(&["--fresh", "--out", "new"]).status.success());
    for ((name, _, _), bytes) in ROLES.iter().zip(initial) {
        assert_eq!(fs::read(root.join("new").join(name)).unwrap(), bytes);
    }
    fs::write(root.join("occupied"), "keep original file").unwrap();
    assert!(!run(&["--fresh", "--out", "occupied"]).status.success());
    assert_eq!(fs::read_to_string(root.join("occupied")).unwrap(), "keep original file");
    assert!(!run(&["--fresh"]).status.success());
    assert!(!root.join("promo").exists());
    assert!(!run(&["--fresh", "--out", "unwritten", "--bookfile", "not-opened.toml"]).status.success());
    assert!(!root.join("unwritten").exists());
    assert!(!run(&["--fresh", "--out", "missing/child"]).status.success());
    assert!(!root.join("missing").exists());

    let mut one = command().args(["--fresh", "--out", "race"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let mut two = command().args(["--fresh", "--out", "race"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    assert_ne!(one.wait().unwrap().success(), two.wait().unwrap().success());
    assert_eq!(fs::read_dir(root.join("race")).unwrap().count(), 5);
    assert!(!fs::read_dir(root).unwrap().filter_map(Result::ok)
        .any(|entry| entry.file_name().to_string_lossy().starts_with(".abf-snapshot-stage-")));

    fs::create_dir(root.join("legacy")).unwrap();
    fs::write(root.join("legacy").join(ROLES[0].0), "old").unwrap();
    assert!(run(&["--out", "legacy"]).status.success());
    assert!(fs::read_to_string(root.join("legacy").join(ROLES[0].0)).unwrap().starts_with("<?xml"));
}
