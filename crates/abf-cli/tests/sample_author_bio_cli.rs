use std::{fs, path::PathBuf, process::{Command, Output}};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn author_bio_is_exact_labeled_trial_tail_only_and_invalid_never_runs_export() {
    let root = std::env::temp_dir().join(format!("abf-sample-bio-cli-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let demo = Fixture(root);
    let bookfile = "[book]\ntitle='Sample Proof'\nauthor='Synthetic Author'\nlanguage='en'\nrights='Synthetic Rights'\nisbn='9780306406157'\ndescription='Book description, not an author biography'\n[visual]\nemit_artwork=false\n[export]\nformats=['epub']\n[[chapters]]\nsource='one.txt'\ntitle='First chapter'\n[[chapters]]\nsource='two.txt'\ntitle='Second chapter'\n";
    fs::write(demo.0.join("Bookfile.toml"), bookfile).unwrap();
    fs::write(demo.0.join("one.txt"), "VisibleTrialContent").unwrap();
    fs::write(demo.0.join("two.txt"), "PrivateLaterOnly").unwrap();
    let bio = "Synthetic author & <literal-bio> writes about quiet harbors.\r\n\r\nAnother bio paragraph.";
    fs::write(demo.0.join("about.txt"), bio).unwrap();
    fs::write(demo.0.join("bad.txt"), b"Bad\0bio").unwrap();
    fs::write(demo.0.join("large.txt"), "A".repeat(4097)).unwrap();
    let run = |opts: &[&str]| -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&demo.0)
            .args(["build","--bookfile","Bookfile.toml"]).args(opts).output().unwrap()
    };
    let out = demo.0.join("output");
    for invalid in [
        vec!["--sample-author-bio-file","about.txt"],
        vec!["--sample","1","--sample-author-bio-file","bad.txt"],
        vec!["--sample","1","--sample-author-bio-file","large.txt"],
        vec!["--sample","1","--sample-author-bio-file","missing.txt"],
    ] {
        assert!(!run(&invalid).status.success());
        assert!(!out.exists());
    }
    let stale = "0".repeat(64);
    let r = run(&["--sample","1","--sample-author-bio-file","about.txt","--sample-author-bio-blake3",&stale]);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("stale"), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(!out.exists());

    let digest = abf_ir::content_fingerprint(bio.as_bytes());
    let r = run(&["--sample","1","--sample-author-bio-file","about.txt","--sample-author-bio-blake3",&digest,
        "--purchase-url","https://example.invalid/buy"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let sample = fs::read_dir(&out).unwrap().flatten().map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().ends_with("-sample.epub")).unwrap();
    let outer = abf_ingest::ingest(&sample).unwrap().book;
    assert!(outer.meta.isbn.is_none());
    let chapters: Vec<_> = outer.chapters.iter().map(|ch| ch.blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n")).collect();
    assert_eq!(chapters.iter().filter(|text| text.contains("Synthetic author & <literal-bio>")).count(), 1);
    let tail = chapters.iter().find(|text| text.contains("作者简介")).expect("sample tail includes bio heading");
    assert!(tail.contains("试读结束") && tail.contains("Another bio paragraph."));
    assert!(chapters[0].contains("VisibleTrialContent") && !chapters[0].contains("literal-bio"));
    assert!(!chapters.iter().any(|text| text.contains("PrivateLaterOnly") || text.contains("about.txt")));
    let no_bio = run(&["--sample","1"]);
    assert!(no_bio.status.success());
    let no_bio_book = abf_ingest::ingest(&sample).unwrap().book;
    assert!(no_bio_book.chapters.iter().flat_map(|ch| &ch.blocks).all(|b| !b.text.contains("literal-bio") && !b.text.contains("作者简介")));
    let r = run(&[]);
    assert!(r.status.success());
    let full = fs::read_dir(&out).unwrap().flatten().map(|e| e.path())
        .find(|p| p.extension().and_then(|e|e.to_str())==Some("epub") && p != &sample).unwrap();
    let full = abf_ingest::ingest(&full).unwrap().book;
    assert!(full.chapters.iter().flat_map(|ch| &ch.blocks).any(|b| b.text.contains("PrivateLaterOnly")));
    assert!(!full.chapters.iter().flat_map(|ch| &ch.blocks).any(|b| b.text.contains("literal-bio")));
    assert_eq!(fs::read(demo.0.join("about.txt")).unwrap(), bio.as_bytes());
    assert_eq!(fs::read(demo.0.join("Bookfile.toml")).unwrap(), bookfile.as_bytes());
}
