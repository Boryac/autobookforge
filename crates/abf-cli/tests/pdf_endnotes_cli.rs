use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const MANUSCRIPT: &[u8] = b"# FIRSTCHAPTER\n\nFIRSTBODY text with a note[^7].\n\n[^7]: FIRSTENDNOTE from chapter one.\n\n# SECONDCHAPTER\n\nLASTBODY text with a note[^7].\n\n[^7]: SECONDENDNOTE from chapter two.\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let parent =
            std::env::temp_dir().join(format!("abf-pdf-endnotes-{}-{nonce}", std::process::id()));
        fs::create_dir(&parent).unwrap();
        fs::write(parent.join("fixture.md"), MANUSCRIPT).unwrap();
        Self(parent)
    }

    fn run(&self, input: &str, out: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .args(["pdf-endnotes", input, "--out", out])
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn guarded_paths_fail_before_engine_and_leave_inputs_unchanged() {
    let f = Fixture::new();
    fs::write(f.0.join("draft.pdf"), b"existing output").unwrap();
    fs::write(f.0.join("empty.txt"), b" \n").unwrap();
    fs::write(f.0.join("not-source.epub"), b"not a source").unwrap();
    for (input, out) in [
        ("fixture.md", "draft.pdf"),
        ("fixture.md", "missing/out.pdf"),
        ("fixture.md", "fixture.md"),
        ("empty.txt", "empty.pdf"),
        ("not-source.epub", "unsupported.pdf"),
    ] {
        assert!(!f.run(input, out).status.success());
    }
    assert_eq!(fs::read(f.0.join("draft.pdf")).unwrap(), b"existing output");
    assert_eq!(fs::read(f.0.join("fixture.md")).unwrap(), MANUSCRIPT);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 4);
}

#[test]
#[ignore = "requires pinned Typst and an existing Python with PyMuPDF (fitz)"]
fn typst_pdf_contains_grouped_endnotes_after_the_last_body() {
    let f = Fixture::new();
    let produced = f.run("fixture.md", "notes.pdf");
    assert!(
        produced.status.success(),
        "{}",
        String::from_utf8_lossy(&produced.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&produced.stdout).unwrap();
    assert_eq!(report["engine"], "typst");
    assert_eq!(report["placement"], "book_endnotes");
    let path = f.0.join("notes.pdf");
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(report["bytes"], bytes.len());
    let extracted = Command::new(
        std::env::var_os("ABF_TEST_PYTHON").unwrap_or_else(|| "python".into()),
    )
    .args([
        "-c",
        "import fitz,sys; print(' '.join(page.get_text() for page in fitz.open(sys.argv[1])))",
    ])
    .arg(&path)
    .env("PYTHONIOENCODING", "utf-8")
    .output()
    .unwrap();
    assert!(
        extracted.status.success(),
        "{}",
        String::from_utf8_lossy(&extracted.stderr)
    );
    let words = String::from_utf8(extracted.stdout).unwrap();
    let order = ["FIRSTBODY", "LASTBODY", "FIRSTENDNOTE", "SECONDENDNOTE"].map(|word| {
        assert_eq!(words.matches(word).count(), 1, "{words}");
        words.find(word).unwrap()
    });
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{words}");
    assert!(!f.run("fixture.md", "notes.pdf").status.success());
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(fs::read(f.0.join("fixture.md")).unwrap(), MANUSCRIPT);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 2);
}
