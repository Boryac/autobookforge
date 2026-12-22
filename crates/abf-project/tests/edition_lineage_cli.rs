use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

use abf_ir::content_fingerprint;
use abf_project::edition_lineage::{LINEAGE_FILE, LINEAGE_SCHEMA};
use serde_json::Value;

const OLD_NAME: &str = "private-original.md";
const NEW_NAME: &str = "private-revised.md";
const OLD: &[u8] = b"# PRIVATE_BOOK\r\nOriginal authored payload.\r\n";
const NEW: &[u8] = b"# PRIVATE_BOOK\r\nRevised authored payload.\r\n";

struct Fixture(PathBuf);
impl Fixture {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "abf_edition_lineage_{}_{}",
            std::process::id(),
            tag
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join(OLD_NAME), OLD).unwrap();
        fs::write(root.join(NEW_NAME), NEW).unwrap();
        Self(root)
    }

    fn manifest(&self, parent_hash: &str) -> String {
        format!(concat!(
            "schema='{s}'\nwork_id='sample-work'\n",
            "[[editions]]\nid='new'\nsource='{new_name}'\nsource_blake3='{new}'\nparent_id='old'\nparent_source_blake3='{parent}'\n",
            "[[editions]]\nid='old'\nsource='{old_name}'\nsource_blake3='{old}'\n"
        ),s=LINEAGE_SCHEMA,new_name=NEW_NAME,new=content_fingerprint(NEW),parent=parent_hash,
        old_name=OLD_NAME,old=content_fingerprint(OLD))
    }

    fn pins(&self, manifest: &str) -> String {
        fs::write(self.0.join(LINEAGE_FILE), manifest).unwrap();
        content_fingerprint(manifest.as_bytes())
    }

    fn cli(&self, pin: &str, edition: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf-edition-lineage"))
            .args([self.0.as_os_str(), pin.as_ref(), edition.as_ref()])
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for file in [LINEAGE_FILE, OLD_NAME, NEW_NAME] {
            let _ = fs::remove_file(self.0.join(file));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn true_cli_checks_two_exact_edition_files_and_only_reports_declared_ancestry() {
    let fixture = Fixture::new("valid");
    let root_pin = content_fingerprint(OLD);
    let text = fixture.manifest(&root_pin);
    let text = format!(
        "{text}{}",
        format_args!(
            concat!(
        "[[editions]]\nid='branch'\nsource='unavailable-private.md'\nsource_blake3='{branch}'\n",
        "parent_id='old'\nparent_source_blake3='{root}'\n"
    ),
            branch = "0".repeat(64),
            root = root_pin
        )
    );
    let pin = fixture.pins(&text);
    let response = fixture.cli(&pin, "new");
    assert!(response.status.success(), "{:?}", response);
    let stdout = String::from_utf8(response.stdout).unwrap();
    assert!(
        !stdout.contains("PRIVATE_BOOK") && !stdout.contains("payload") && !stdout.contains(".md")
    );
    let data: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(data["review_scope"], "declared_selected_ancestry_only");
    assert_eq!(data["manifest_blake3"], pin);
    assert_eq!(data["declared_edition_count"], 3);
    assert_eq!(data["unverified_branch_edition_count"], 1);
    assert_eq!(data["root_to_selected"][0]["id"], "old");
    assert_eq!(data["root_to_selected"][0]["source_bytes"], OLD.len());
    assert_eq!(
        data["root_to_selected"][1]["source_blake3"],
        content_fingerprint(NEW)
    );
    assert_eq!(
        data["root_to_selected"][1]["parent_source_blake3"],
        root_pin
    );
    assert_eq!(data["publication_approved"], false);
    assert_eq!(
        fs::read(fixture.0.join(LINEAGE_FILE)).unwrap(),
        text.as_bytes()
    );
    assert_eq!(fs::read(fixture.0.join(OLD_NAME)).unwrap(), OLD);
    assert_eq!(fs::read(fixture.0.join(NEW_NAME)).unwrap(), NEW);

    let branch = fixture.cli(&pin, "branch");
    assert!(!branch.status.success() && branch.stdout.is_empty());
}

#[test]
fn true_cli_refuses_forged_edges_cycles_and_independently_stale_reads() {
    let fixture = Fixture::new("invalid");
    let root_pin = content_fingerprint(OLD);
    let content = fixture.manifest(&root_pin);
    let pin = fixture.pins(&content);
    assert!(!fixture.cli(&"0".repeat(64), "new").status.success());
    fs::write(fixture.0.join(OLD_NAME), b"Modified predecessor.").unwrap();
    assert!(!fixture.cli(&pin, "new").status.success());
    fs::write(fixture.0.join(OLD_NAME), OLD).unwrap();
    for invalid in [
        fixture.manifest(&"0".repeat(64)),
        format!(
            "{content}parent_id='new'\nparent_source_blake3='{}'\n",
            content_fingerprint(NEW)
        ),
        content.replace(OLD_NAME, "../unsafe.md"),
        content.replace(OLD_NAME, NEW_NAME),
    ] {
        let invalid_pin = fixture.pins(&invalid);
        let failed = fixture.cli(&invalid_pin, "new");
        assert!(!failed.status.success() && failed.stdout.is_empty());
        assert!(!String::from_utf8(failed.stderr).unwrap().contains(".md"));
    }
}

// One actual root exists, but two other declared nodes cycle without reaching it.
#[test]
fn disconnected_cycle_holds_even_when_selected_branch_itself_is_valid() {
    let fixture = Fixture::new("cycle");
    let pin_old = content_fingerprint(OLD);
    let pin_new = content_fingerprint(NEW);
    let manifest=format!(concat!(
        "schema='{schema}'\nwork_id='book'\n",
        "[[editions]]\nid='old'\nsource='{old}'\nsource_blake3='{a}'\n",
        "[[editions]]\nid='new'\nsource='{new}'\nsource_blake3='{b}'\nparent_id='cycle'\nparent_source_blake3='{c}'\n",
        "[[editions]]\nid='cycle'\nsource='other.md'\nsource_blake3='{c}'\nparent_id='new'\nparent_source_blake3='{b}'\n"
    ),schema=LINEAGE_SCHEMA,old=OLD_NAME,new=NEW_NAME,a=pin_old,b=pin_new,c="0".repeat(64));
    let response = fixture.cli(&fixture.pins(&manifest), "old");
    assert!(!response.status.success() && response.stdout.is_empty());
    assert!(String::from_utf8(response.stderr)
        .unwrap()
        .contains("one root"));
}
