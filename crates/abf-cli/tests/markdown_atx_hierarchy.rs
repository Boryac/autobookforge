use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("abf-atx-{}-{now}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn convert(&self, input: &str, out: &str, opt_in: bool) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
        cmd.current_dir(&self.0).args(["convert", input, "--out", out, "--formats", "epub"]);
        if opt_in { cmd.args(["--heading-policy", "markdown-atx-hierarchy"]); }
        cmd.output().unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self.0.file_name().and_then(|x| x.to_str()).is_some_and(|x| x.starts_with("abf-atx-"))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn entry(path: &Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut xml = String::new();
    archive.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn passed(result: Output) {
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn explicit_atx_chapters_and_cache_leave_legacy_exports_unchanged() {
    let f = Fixture::new();
    let source = "# First\n\nordinary body.\n\n## Section\n\nSection body.\n\n### Repeat\n\nSubsection body.\n\n# Second\n\n## Section two\n\n### Repeat\n\nCJK \u{96e8}\u{91cf}.\n";
    let input = f.0.join("manuscript.md");
    fs::write(&input, source).unwrap();
    passed(f.convert("manuscript.md", "out", false));
    let legacy = f.0.join("out/manuscript.epub");
    let default = fs::read(&legacy).unwrap();
    assert!(entry(&legacy, "OEBPS/content.opf").contains("text/chapter-005.xhtml"));

    passed(f.convert("manuscript.md", "out", true));
    let epub = f.0.join("out/markdown-atx-hierarchy/manuscript.epub");
    let opf = entry(&epub, "OEBPS/content.opf");
    assert!(opf.contains("text/chapter-001.xhtml") && !opf.contains("text/chapter-002.xhtml"));
    let chapter = entry(&epub, "OEBPS/text/chapter-000.xhtml");
    assert!(chapter.contains(">First</h1>") && chapter.contains(">Section</h2>") && chapter.contains(">Repeat</h3>"));
    let chapter = entry(&epub, "OEBPS/text/chapter-001.xhtml");
    assert!(chapter.contains(">Second</h1>") && chapter.contains(">Section two</h2>") && chapter.contains(">Repeat</h3>"));
    assert!(chapter.contains("\u{96e8}\u{91cf}"));
    let initial = fs::read(&epub).unwrap();
    passed(f.convert("manuscript.md", "out", true));
    assert_eq!(initial,fs::read(&epub).unwrap());

    let changed = source.replacen("### Repeat", "## Repeat", 1);
    fs::write(&input, &changed).unwrap();
    passed(f.convert("manuscript.md", "out", true));
    let chapter = entry(&epub, "OEBPS/text/chapter-000.xhtml");
    assert!(chapter.contains(">Repeat</h2>") && !chapter.contains(">Repeat</h3>"));
    assert_eq!(fs::read(&legacy).unwrap(), default);
    assert_eq!(fs::read_to_string(&input).unwrap(), changed);

    let disabled = f.0.join("out/markdown-atx-hierarchy/manuscript.epub");
    for (i, (ext, invalid, reason)) in [
        ("md", "# Chapter\n### No section", "requires a ## section"),
        ("md", "## No chapter\n# Later", "chapter before content"),
        ("md", "# Chapter\n~~~\n## Code\n~~~", "fenced"),
        ("md", "# Chapter\n    ## Indented", "indented with a tab or more than three spaces"),
        ("md", "# Chapter\n#### Unsupported", "accepts only nonempty #, ##, and ### headings"),
        ("txt", "# Chapter\n## Section", "available only for .md or .markdown input"),
    ].into_iter().enumerate() {
        let file = format!("bad-{i}.{ext}");
        let target = format!("bad-{i}-out");
        fs::write(f.0.join(&file), invalid).unwrap();
        let result = f.convert(&file, &target, true);
        let message = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success() && message.contains(reason), "{message}");
        assert!(!f.0.join(target).exists());
    }
    assert!(disabled.exists());
}


#[test]
fn section_navigation_links_real_repeated_h2_h3_without_changing_flat_epub() {
    let f = Fixture::new();
    let source = "# Chapter One\n\n## Group & notes\n\n### Repeat\n\nFirst source paragraph.\n\n## Group & notes\n\n### Repeat\n\nSecond source paragraph.\n\n# Chapter Two\n\n## \u{96e8}\u{91cf}\n\n### Repeat\n\nLast source paragraph.\n";
    fs::write(f.0.join("contents.md"), source).unwrap();
    let call = |input, out, atx, formats| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_abf"));
        cmd.current_dir(&f.0).args(["convert", input, "--out", out, "--formats", formats, "--section-navigation"]);
        if atx { cmd.args(["--heading-policy", "markdown-atx-hierarchy"]); }
        cmd.output().unwrap()
    };
    passed(f.convert("contents.md", "deliver", true));
    let flat = f.0.join("deliver/markdown-atx-hierarchy/contents.epub");
    let unchanged = fs::read(&flat).unwrap();
    assert!(!entry(&flat, "OEBPS/nav.xhtml").contains("#abf-section"));
    passed(call("contents.md", "deliver", true, "epub"));
    let selected = f.0.join("deliver/markdown-atx-hierarchy/section-navigation/contents.epub");
    assert_eq!(fs::read(&flat).unwrap(), unchanged);
    for name in ["OEBPS/content.opf", "OEBPS/style.css", "OEBPS/images/cover.svg"] {
        assert_eq!(entry(&flat, name), entry(&selected, name));
    }
    let nav = entry(&selected, "OEBPS/nav.xhtml");
    for (chapter, parent, first, second) in [(0, "Group &amp; notes", 1, 2), (0, "Group &amp; notes", 4, 5), (1, "\u{96e8}\u{91cf}", 1, 2)] {
        let doc = format!("text/chapter-{chapter:03}.xhtml");
        let parent_id = format!("abf-section-{chapter:03}-{first}");
        let child_id = format!("abf-section-{chapter:03}-{second}");
        assert_eq!(nav.matches(&format!("href=\"{doc}#{child_id}\"")).count(),1);
        assert!(nav.contains(&format!("<a href=\"{doc}#{parent_id}\">{parent}</a><ol><li><a href=\"{doc}#{child_id}\">Repeat</a>")));
        let chapter = entry(&selected, &format!("OEBPS/{doc}"));
        assert!(chapter.contains(&format!("<h2 id=\"{parent_id}\" class=")));
        assert!(chapter.contains(&format!("<h3 id=\"{child_id}\" class=")));
    }
    assert_eq!(nav.matches("href=\"text/chapter-000.xhtml\"").count(),1);
    assert_eq!(nav.matches("href=\"text/chapter-001.xhtml\"").count(),1);
    let prior = fs::read(&selected).unwrap();
    passed(call("contents.md", "deliver", true, "epub"));
    assert_eq!(fs::read(selected).unwrap(), prior);

    for (out, atx, formats) in [("legacy-with-nav", false, "epub"), ("pdf-with-nav", true, "pdf"), ("unknown-format", true, "epbu")] {
        assert!(!call("contents.md", out, atx, formats).status.success());
        assert!(!f.0.join(out).exists());
    }
    fs::write(f.0.join("orphan.md"), "# One\n## Section\n### Valid\n# Two\n### No parent\n").unwrap();
    assert!(!call("orphan.md", "orphan-out", true, "epub").status.success());
    assert!(!f.0.join("orphan-out").exists());
    fs::write(f.0.join("no-sections.md"), "# Chapter\n\nOnly paragraph.\n").unwrap();
    let rejected = call("no-sections.md", "missing-out", true, "epub");
    assert!(!rejected.status.success() && String::from_utf8_lossy(&rejected.stderr).contains("at least one authored level-two"));
    assert!(!f.0.join("missing-out").exists());
}
