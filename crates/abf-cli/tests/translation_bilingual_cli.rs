use abf_ir::{Block, Book, BookMeta, Chapter};
use serde_json::json;
use std::{fs, path::PathBuf, process::{Command, Output}, sync::atomic::{AtomicU64, Ordering}};

#[test]
fn current_reviewed_translation_creates_exact_local_epub_without_touching_source() {
    static NEXT: AtomicU64=AtomicU64::new(0);
    let prefix=std::env::temp_dir();
    let root:PathBuf=(0..32).find_map(|_| {
        let dir=prefix.join(format!("abf-bilingual-cli-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        match fs::create_dir(&dir) {
            Ok(())=>Some(dir),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>None,
            Err(e)=>panic!("{e}"),
        }
    }).expect("cannot reserve local fixture directory");
    fs::write(root.join("Bookfile.toml"),"[book]\ntitle = 'Local bilingual fixture'\n").unwrap();
    let mut book=Book::new(BookMeta{title:"Local bilingual fixture".into(),language:Some("en-GB".into()),isbn:Some("9780306406157".into()),..BookMeta::default()});
    let mut opening=Chapter::new("opening","Opening");
    opening.push(Block::heading(1,"Opening"));
    opening.push(Block::paragraph("First excerpt[^1]."));
    opening.push(Block::paragraph("Middle paragraph stays untranslated."));
    opening.push(Block::paragraph("[^1]: Exact authored note."));
    book.push(opening);
    let mut next=Chapter::new("second","Second chapter");
    next.push(Block::heading(1,"Second chapter"));
    next.push(Block::paragraph("Second excerpt."));
    book.push(next);
    let source=serde_json::to_vec(&book).unwrap();
    fs::write(root.join("book.json"),&source).unwrap();
    let write=|name,v:&serde_json::Value|fs::write(root.join(name),serde_json::to_vec(v).unwrap()).unwrap();
    write("import.json",&json!({"schema_version":1,"sources":[
        {"id":"tm-first","language":"en-GB","revision":3,"text":"First excerpt[^1]."},
        {"id":"tm-second","language":"en-GB","revision":5,"text":"Second excerpt."}],
        "drafts":[{"id":"tm-first","target":"fr-FR","revision":3,"text":"Premier & <texte>."},
            {"id":"tm-second","target":"fr-FR","revision":5,"text":"Deuxieme extrait."}]}));
    let run=|args:&[&str]|Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&root)
        .args(["translation","."]).args(args).output().unwrap();
    let check=|p:Output|assert!(p.status.success(),"{}",String::from_utf8_lossy(&p.stderr));
    check(run(&["import","import.json"]));
    let select=json!({"schema_version":1,"source_language":"en-GB","target_language":"fr-FR","units":[
        {"chapter_id":"opening","block":1,"paragraph_id":"tm-first","source_revision":3},
        {"chapter_id":"second","block":1,"paragraph_id":"tm-second","source_revision":5}]});
    write("selection.json",&select);
    let project=|s,o|run(&["project-bilingual","--input","book.json",s,"--out",o]);
    assert!(!project("selection.json","draft.epub").status.success());
    assert!(!root.join("draft.epub").exists());
    fs::write(root.join("first.txt"),"Premier & <texte>.").unwrap();
    fs::write(root.join("second.txt"),"Deuxieme extrait.").unwrap();
    check(run(&["review","tm-first","--target","fr-FR","--revision","3","--expected-text","first.txt"]));
    check(run(&["review","tm-second","--target","fr-FR","--revision","5","--expected-text","second.txt"]));
    let sidecar=root.join(".abf-translation-memory.json");
    let memory=fs::read(&sidecar).unwrap();
    let mut stale=select.clone();stale["units"][1]["source_revision"]=json!(4);
    write("stale.json",&stale);
    assert!(!project("stale.json","stale.epub").status.success());
    assert!(!root.join("stale.epub").exists());
    check(project("selection.json","review.epub"));
    let target=root.join("review.epub");
    let native=fs::read(&target).unwrap();
    assert!(!project("selection.json","review.epub").status.success());
    assert_eq!(fs::read(&target).unwrap(),native);
    assert_eq!(fs::read(root.join("book.json")).unwrap(),source);
    assert_eq!(fs::read(sidecar).unwrap(),memory);

    let publication=abf_ingest::epub::normalize_epub(&target).unwrap();
    let joined=publication.chapters.iter().flat_map(|c| &c.blocks)
        .map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
    for exact in ["First excerpt","Premier & <texte>.","Middle paragraph stays untranslated.","Exact authored note.","Second excerpt.","Deuxieme extrait."] {
        assert!(joined.contains(exact),"retained publication text missing: {exact}");
    }
    eprintln!("P83 local bilingual synthetic fixture: {}",target.display());
    check(project("selection.json","legacy-repeat.epub"));
    assert_eq!(fs::read(root.join("legacy-repeat.epub")).unwrap(),native);
    let build_direction=|selection,direction,out|run(&[
        "project-bilingual","--input","book.json",selection,"--out",out,"--target-direction",direction,
    ]);
    assert!(!build_direction("selection.json","auto","invalid-direction.epub").status.success());
    assert!(!root.join("invalid-direction.epub").exists());
    let receipt=build_direction("selection.json","ltr","fr-ltr.epub");
    assert!(receipt.status.success(),"{}",String::from_utf8_lossy(&receipt.stderr));
    let receipt:serde_json::Value=serde_json::from_slice(&receipt.stdout).unwrap();
    assert_eq!(receipt["target_direction"],"ltr");
    assert_eq!(receipt["per_span_language_metadata"],true);

    let ar_first="مقدمة (ABF 21) ثم & <ملاحظة>.";
    let ar_second="الفصل الثاني (2026): النص.";
    write("import-ar.json",&json!({"schema_version":1,"sources":[],"drafts":[
        {"id":"tm-first","target":"ar","revision":3,"text":ar_first},
        {"id":"tm-second","target":"ar","revision":5,"text":ar_second}]}));
    check(run(&["import","import-ar.json"]));
    fs::write(root.join("first-ar.txt"),ar_first).unwrap();
    fs::write(root.join("second-ar.txt"),ar_second).unwrap();
    check(run(&["review","tm-first","--target","ar","--revision","3","--expected-text","first-ar.txt"]));
    check(run(&["review","tm-second","--target","ar","--revision","5","--expected-text","second-ar.txt"]));
    let mut ar=select.clone(); ar["target_language"]=json!("ar");
    write("selection-ar.json",&ar);
    let approved=fs::read(root.join(".abf-translation-memory.json")).unwrap();
    let receipt=build_direction("selection-ar.json","rtl","ar-rtl.epub");
    assert!(receipt.status.success(),"{}",String::from_utf8_lossy(&receipt.stderr));
    let receipt:serde_json::Value=serde_json::from_slice(&receipt.stdout).unwrap();
    assert_eq!(receipt["target_direction"],"rtl");
    assert_eq!(receipt["source_language"],"en-GB");
    assert_eq!(receipt["publication_approved"],false);
    let rendered=abf_ingest::epub::normalize_epub(&root.join("ar-rtl.epub")).unwrap();
    let text=rendered.chapters.iter().flat_map(|c| &c.blocks)
        .map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
    assert!(text.contains(ar_first));
    assert!(text.contains(ar_second));
    assert!(text.contains("Exact authored note."));
    assert_eq!(fs::read(root.join("book.json")).unwrap(),source);
    assert_eq!(fs::read(root.join(".abf-translation-memory.json")).unwrap(),approved);
    eprintln!("P84 local bilingual direction variants: {}",root.display());

}

