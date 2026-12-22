use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn init_creates_buildable_script_project_and_never_overwrites() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("abf-init-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let project = root.join("script");
    let args = [
        "init",
        "script",
        "--category",
        "script",
        "--title",
        "StageBook",
        "--language",
        "zh-CN",
    ];
    let bin = env!("CARGO_BIN_EXE_abf");
    let first = Command::new(bin)
        .current_dir(&root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bookfile_path = project.join("Bookfile.toml");
    let before = std::fs::read(&bookfile_path).unwrap();
    let bookfile = abf_project::Bookfile::load_validated(&bookfile_path).unwrap();
    assert_eq!(bookfile.style.template.as_deref(), Some("script-dialogue"));
    assert_eq!(bookfile.chapters.len(), 2);
    let repeated = Command::new(bin)
        .current_dir(&root)
        .args(args)
        .output()
        .unwrap();
    assert!(!repeated.status.success());
    assert_eq!(std::fs::read(&bookfile_path).unwrap(), before);
    let build = Command::new(bin)
        .current_dir(&project)
        .args(["build", "--bookfile", "Bookfile.toml"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let book = abf_ingest::ingest(&project.join("output/StageBook.epub"))
        .unwrap()
        .book;
    let text = book
        .chapters
        .iter()
        .flat_map(|chapter| chapter.blocks.iter().map(|block| block.text.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    // The re-importer also sees generated pages, so compare authored text only.
    let cast = text
        .match_indices("记录角色名称")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let act = text
        .match_indices("在此写台词")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(cast.len(), 1, "{text}");
    assert_eq!(act.len(), 1, "{text}");
    assert!(cast[0] < act[0], "{text}");
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn all_six_init_recipes_pass_native_configured_preflight_without_output() {
    use serde_json::Value;
    use std::fs;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!(
        "abf-six-starter-cli-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir(&base).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&base)
            .args(args)
            .output()
            .unwrap()
    };
    for (arg, category, template, expected_files) in [
        (
            "novel",
            "novel",
            "penguin-minimal",
            ["chapter-01.md", "chapter-02.md"],
        ),
        (
            "textbook",
            "textbook",
            "textbook-exercises",
            ["lesson-01.md", "exercises-01.md"],
        ),
        (
            "academic",
            "academic",
            "bilingual-academic",
            ["introduction.md", "method.md"],
        ),
        (
            "children",
            "children",
            "children-picture",
            ["spread-01.md", "spread-02.md"],
        ),
        (
            "poetry",
            "poetry",
            "poetry-special",
            ["poem-01.md", "poem-02.md"],
        ),
        (
            "script",
            "novel",
            "script-dialogue",
            ["cast.md", "act-01.md"],
        ),
    ] {
        let args = [
            "init",
            arg,
            "--category",
            arg,
            "--title",
            "First starter",
            "--author",
            "Fixture author",
            "--language",
            "zh-CN",
        ];
        let started = run(&args);
        assert!(
            started.status.success(),
            "{arg}: {}",
            String::from_utf8_lossy(&started.stderr)
        );
        let project = base.join(arg);
        let config = project.join("Bookfile.toml");
        let snapshot = fs::read(&config).unwrap();
        let bookfile = abf_project::Bookfile::load_validated(&config).unwrap();
        assert_eq!(bookfile.style.category.id(), category);
        assert_eq!(bookfile.style.template.as_deref(), Some(template));
        assert_eq!(bookfile.book.author.as_deref(), Some("Fixture author"));
        assert_eq!(bookfile.export.formats, ["epub"]);
        assert_eq!(bookfile.chapters.len(), 2);
        let originals: Vec<_> = bookfile
            .chapters
            .iter()
            .zip(expected_files)
            .map(|(entry, expected)| {
                let relative = format!("manuscript/{expected}");
                assert_eq!(entry.source, relative);
                let path = project.join(relative);
                let text = fs::read_to_string(&path).unwrap();
                assert!(text.starts_with("# ") && text.contains("\n\n"));
                (path, text)
            })
            .collect();
        assert_eq!(fs::read_dir(project.join("manuscript")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(project.join("assets")).unwrap().count(), 0);

        let preflight = run(&["preflight", "--bookfile", config.to_str().unwrap()]);
        assert!(
            preflight.status.success(),
            "{arg}: {}",
            String::from_utf8_lossy(&preflight.stderr)
        );
        let report: Value = serde_json::from_slice(&preflight.stdout).unwrap();
        assert_eq!(report["ready_for_export_review"], true, "{arg}: {report}");
        assert_eq!(report["renderers_run"], false);
        assert_eq!(report["publication_approved"], false);
        assert_eq!(report["formats"][0]["format"], "epub");
        assert_eq!(report["inputs_blake3"].as_str().unwrap().len(), 64);
        assert!(!project.join("output").exists());
        assert!(
            !run(&args).status.success(),
            "repeat init must refuse {arg}"
        );
        assert_eq!(fs::read(&config).unwrap(), snapshot);
        for (path, prior) in originals {
            assert_eq!(fs::read_to_string(&path).unwrap(), prior);
            fs::remove_file(path).unwrap();
        }
        fs::remove_file(config).unwrap();
        fs::remove_dir(project.join("manuscript")).unwrap();
        fs::remove_dir(project.join("assets")).unwrap();
        fs::remove_dir(project).unwrap();
    }
    fs::remove_dir(base).unwrap();
}
