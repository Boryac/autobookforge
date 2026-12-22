use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn cli_emits_filtered_bookfile_and_safe_percentage_sample() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "abf-publication-cli-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    let input = root.join("manuscript.txt");
    let bookfile = root.join("Bookfile.toml");
    let text = "第一章 开始\n\nShort public paragraph.\n\n【答案】unreleased-answer-marker-longer-than-preview.\n";
    std::fs::write(&input, text).unwrap();
    std::fs::write(
        &bookfile,
        "[book]\ntitle = \"StudyBook\"\n\n[[chapters]]\nsource = \"manuscript.txt\"\n",
    )
    .unwrap();

    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_abf"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let student = run(&[
        "build",
        "--bookfile",
        "Bookfile.toml",
        "--textbook-edition",
        "student",
    ]);
    assert!(
        student.status.success(),
        "{}",
        String::from_utf8_lossy(&student.stderr)
    );
    let book = abf_ingest::ingest(&root.join("output/textbook/student/StudyBook.epub"))
        .unwrap()
        .book;
    let all_text = |book: abf_ir::Book| {
        book.chapters
            .into_iter()
            .flat_map(|c| c.blocks.into_iter().map(|b| b.text))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let exported = all_text(book);
    assert!(exported.contains("Short public paragraph"));
    assert!(!exported.contains("unreleased-answer-marker"));

    let sample = run(&[
        "convert",
        "manuscript.txt",
        "--out",
        "preview",
        "--sample-percent",
        "70",
        "--purchase-url",
        "https://book.example/buy",
    ]);
    assert!(
        sample.status.success(),
        "{}",
        String::from_utf8_lossy(&sample.stderr)
    );
    let epub = std::fs::read_dir(root.join("preview"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("-sample.epub"))
        })
        .expect("a named sample EPUB");
    let preview = all_text(abf_ingest::ingest(&epub).unwrap().book);
    assert!(preview.contains("Short public paragraph"));
    assert!(!preview.contains("unreleased-answer-marker"));
    assert!(preview.contains("https://book.example/buy"));
    assert!(!run(&[
        "convert",
        "manuscript.txt",
        "--out",
        "rejected",
        "--sample",
        "100"
    ])
    .status
    .success());
    assert!(!Path::new(&root.join("rejected")).exists());
    assert_eq!(std::fs::read_to_string(input).unwrap(), text);

    // Remove only the unique test workspace, created above under the platform test temp folder.
    std::fs::remove_dir_all(root).unwrap();
}
