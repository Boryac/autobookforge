use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        for dir in ["safe","held","legacy"] {
            if let Ok(list)=fs::read_dir(self.0.join(dir)) {
                for entry in list.filter_map(Result::ok) {
                    if entry.path().is_file() { let _=fs::remove_file(entry.path()); }
                }
            }
            let _=fs::remove_dir(self.0.join(dir));
        }
        let _=fs::remove_file(self.0.join("draft.txt"));
        let _=fs::remove_dir(&self.0);
    }
}

#[test]
fn percentage_sample_refuses_a_cut_originally_resolved_numeric_note() {
    let root=std::env::temp_dir().join(format!("abf-p92-sample-note-{}",std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture=Fixture(root);
    let root=&fixture.0;
    let source= "第1章 Harbor\n\nPublic opening.[^7] Originally unresolved.[^9]\n\n[^7]: Local note.\n\nWITHHELD_BOOK_BODY_LONG_MARKER_WILL_NOT_APPEAR_IN_THE_SMALL_PUBLISHED_TRIAL_COPY.\n";
    fs::write(root.join("draft.txt"), source).unwrap();
    let run=|args:&[&str]|Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root).args(args).output().unwrap();
    let held=run(&["convert","draft.txt","--out","held","--sample-percent","38"]);
    assert!(!held.status.success(), "unexpected cut artifact");
    assert!(String::from_utf8_lossy(&held.stderr).contains("leave a retained numeric note"));
    assert!(!root.join("held").exists());

    let success=run(&["convert","draft.txt","--out","safe","--sample-percent","65"]);
    assert!(success.status.success(), "{}",String::from_utf8_lossy(&success.stderr));
    let path=fs::read_dir(root.join("safe")).unwrap().filter_map(Result::ok)
        .map(|e|e.path()).find(|p|p.extension().is_some_and(|x|x=="epub")).unwrap();
    let report=abf_ingest::epub::inspect_accessibility_bytes(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(report.noterefs_resolved_to_notes,1);
    assert_eq!(report.note_backlinks_reciprocal,1);
    let preview=abf_ingest::ingest(&path).unwrap().book;
    let text=preview.chapters.iter().flat_map(|c| c.blocks.iter()).map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
    assert!(text.contains("Local note."));
    assert!(text.contains("[^9]"));
    assert!(!text.contains("WITHHELD_BOOK_BODY"));
    assert_eq!(fs::read_to_string(root.join("draft.txt")).unwrap(),source);
}
