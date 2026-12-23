use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

const MANUSCRIPT: &str = concat!(
    "\u{feff}# Opening\r\n\r\n",
    "See [[ref:sec:method]]. Ocean wind[[idx:Ocean wind]].\r\n\r\n",
    "# Methods\r\n\r\n",
    "## {#sec:method} Method & limits\r\n\r\n",
    "Author's exact sample prose.\r\n",
);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("abf-scholarly-epub-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.0.join(name), bytes).unwrap();
    }

    fn run(&self, input: &str, pin: &str, out: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&self.0)
            .args(["scholarly-epub-proof", input, "--source-blake3", pin, "--out", out])
            .output()
            .unwrap()
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Remove only the exact files owned by this fixture, never unexpected paths.
        for name in ["source.md", "source.txt", "proof.epub", "held.epub"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn scholarly_epub_cli_packages_exact_markdown_links_and_refuses_overwrite() {
    let f = Fixture::new();
    let raw = MANUSCRIPT.as_bytes();
    let pin = abf_ir::content_fingerprint(raw);
    f.write("source.md", raw);
    let output = f.run("source.md", &pin, "proof.epub");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["source_fingerprint_blake3"], pin.as_str());

    let path = f.0.join("proof.epub");
    let (nav, first, second, index) = {
        let mut archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let mut get = |name: &str| {
            let mut text = String::new();
            archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
            text
        };
        (
            get("OEBPS/nav.xhtml"),
            get("OEBPS/text/chapter-000.xhtml"),
            get("OEBPS/text/chapter-001.xhtml"),
            get("OEBPS/text/scholarly-index.xhtml"),
        )
    };
    assert!(nav.contains("href=\"text/scholarly-index.xhtml\""));
    assert!(first.contains("href=\"chapter-001.xhtml#abf-xref-sec-method\""));
    assert_eq!(second.matches("id=\"abf-xref-sec-method\"").count(), 1);
    assert!(second.contains("Method &amp; limits"));
    assert!(second.contains("Author&#39;s exact sample prose."));
    assert_eq!(first.matches("id=\"abf-index-1\"").count(), 1);
    assert!(index.contains("<dt>Ocean wind</dt>"));
    assert_eq!(index.matches("href=\"chapter-000.xhtml#abf-index-1\"").count(), 1);

    let original_epub = fs::read(&path).unwrap();
    let occupied = f.run("source.md", &pin, "proof.epub");
    assert!(!occupied.status.success());
    assert!(String::from_utf8_lossy(&occupied.stderr).contains("refusing overwrite"));
    assert_eq!(fs::read(&path).unwrap(), original_epub);
    assert_eq!(fs::read(f.0.join("source.md")).unwrap(), raw);
    assert_eq!(f.names(), ["proof.epub", "source.md"]);
}

#[test]
fn scholarly_epub_cli_checks_raw_pin_decoding_and_targets_before_publication() {
    let f = Fixture::new();
    let txt = b"Sample entry[[idx:Sample entry]].\r\n";
    let txt_pin = abf_ir::content_fingerprint(txt);
    f.write("source.txt", txt);
    let output = f.run("source.txt", &txt_pin, "proof.epub");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read(f.0.join("source.txt")).unwrap(), txt);

    let pinned = abf_ir::content_fingerprint(MANUSCRIPT.as_bytes());
    for (raw, pin, reason) in [
        (b"# Changed chapter\n\nFresh text.".as_slice(), Some(pinned.as_str()), "BLAKE3"),
        (b"# Opening\n\nBad byte \xff.".as_slice(), None, "No recognized BOM or valid UTF-8"),
        (b"\xef\xbb\xbfBad byte \xff.".as_slice(), None, "Malformed byte sequence"),
        (b"# Opening\n\nSee [[ref:sec:absent]].".as_slice(), None, "unknown scholarly target"),
        (b"# Opening\n\n## {#sec:repeat} First\n\n## {#sec:repeat} Second\n".as_slice(),
         None, "duplicate scholarly target"),
    ] {
        f.write("source.md", raw);
        let exact = abf_ir::content_fingerprint(raw);
        let result = f.run("source.md", pin.unwrap_or(&exact), "held.epub");
        assert!(!result.status.success(), "unexpected success for {reason}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(fs::read(f.0.join("source.md")).unwrap(), raw);
        assert_eq!(f.names(), ["proof.epub", "source.md", "source.txt"]);
    }

    let large = fs::File::options().write(true).open(f.0.join("source.txt")).unwrap();
    large.set_len(8 * 1024 * 1024 + 1).unwrap();
    drop(large);
    let result = f.run("source.txt", &txt_pin, "held.epub");
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("size limit"));
    assert_eq!(fs::metadata(f.0.join("source.txt")).unwrap().len(), 8 * 1024 * 1024 + 1);
    assert_eq!(f.names(), ["proof.epub", "source.md", "source.txt"]);
}
