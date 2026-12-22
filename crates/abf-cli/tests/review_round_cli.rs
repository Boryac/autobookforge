#![cfg(windows)]
use std::{fs, path::Path, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};
use serde_json::Value;

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root).arg("review-round").args(args).output().unwrap()
}
fn result(out: Output, ok: bool) -> Value {
    assert_eq!(out.status.success(),ok,"{}",String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}
fn make_epub(out: &Path, paragraph: &str) {
    let mut chapter=abf_ir::Chapter::new("opening","Exact opening");
    chapter.push(abf_ir::Block::paragraph(paragraph));
    let mut book=abf_ir::Book::new(abf_ir::BookMeta {
        title:"Review demonstration".into(), language:Some("en".into()), ..Default::default()
    });
    book.push(chapter);
    abf_export::EpubExporter::new("", "abf", abf_layout::LayoutSettings::default(), "en")
        .export(&book,None,out).unwrap();
}
#[test]
fn offline_role_review_round_keeps_current_and_stale_unverified_and_never_changes_source() {
    let root=std::env::temp_dir().join(format!("abf-review-round-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    make_epub(&root.join("first.epub"),"Exact evidence sentence.");
    make_epub(&root.join("revision.epub"),"A revised sentence of a different edition.");
    let first=fs::read(root.join("first.epub")).unwrap();
    let source_time=fs::metadata(root.join("first.epub")).unwrap().modified().unwrap();

    let request = |round: &str, out: &str| run(&root,&["request","--epub","first.epub","--round",round,
        "--scope","proofreading","--out",out]);
    let pending=result(request("copyedit-1","request.json"),true);
    let approved_request=pending["request_blake3"].as_str().unwrap();
    let card=fs::read(root.join("request.json")).unwrap();
    assert_eq!(approved_request,abf_ir::content_fingerprint(&card));
    assert!(!String::from_utf8_lossy(&card).contains("Exact evidence sentence."));
    assert!(!String::from_utf8_lossy(&card).contains(".epub"));
    assert!(!request("copyedit-1","request.json").status.success());
    assert_eq!(fs::read(root.join("request.json")).unwrap(),card);

    let respond = |selected_epub: &str, digest: &str, action: &str, reason: &str, out: &str| run(&root,&[
        "respond","--epub",selected_epub,"--request","request.json","--request-blake3",digest,
        "--decision",action,"--reason",reason,"--out",out]);
    let inspect = |selected_epub: &str, request: &str, digest: &str, response: &str| run(&root,&[
        "inspect","--epub",selected_epub,"--request",request,"--request-blake3",digest,"--response",response]);
    let reject=result(respond("first.epub",approved_request,"changes-requested","Please check the folio.","changes.json"),true);
    assert_eq!(reject["reviewer_identity_verified"],false);
    let decision=result(inspect("first.epub","request.json",approved_request,"changes.json"),true);
    assert_eq!(decision["decision"],"changes_requested");
    assert_eq!(decision["unverified_reason"],"Please check the folio.");
    assert_eq!(decision["authority_to_finalize"],false);
    assert_eq!(decision["publication_approved"],false);
    let advise=result(respond("first.epub",approved_request,"recommend-finalize","Ready in this limited review.","recommend.json"),true);
    let decision=result(inspect("first.epub","request.json",approved_request,"recommend.json"),true);
    assert_eq!(decision["response_blake3"],advise["response_blake3"]);
    assert_eq!(decision["decision"],"recommend_finalize");
    assert_eq!(decision["authority_to_finalize"],false);
    assert_eq!(decision["reviewer_identity_verified"],false);
    assert_eq!(decision["read_only"],true);

    let stale=result(inspect("revision.epub","request.json",approved_request,"recommend.json"),false);
    assert_eq!(stale["status"],"stale");
    assert!(stale["decision"].is_null() && stale["unverified_reason"].is_null());
    let replay_request=result(request("copyedit-2","fresh-round.json"),true);
    let newest=replay_request["request_blake3"].as_str().unwrap();
    let replay=result(inspect("first.epub","fresh-round.json",newest,"recommend.json"),false);
    assert_eq!(replay["status"],"stale");
    for (path,digest,reason,out) in [
        ("revision.epub",approved_request,"Requested earlier.","wrong-edition.json"),
        ("first.epub",newest,"Wrong round.","wrong-round.json"),
        ("first.epub",approved_request,"invalid \u{202e} direction","invalid-note.json"),
        ("first.epub",approved_request,"   ","empty-note.json"),
    ] {
        assert!(!respond(path,digest,"recommend-finalize",reason,out).status.success());
        assert!(!root.join(out).exists());
    }

    let note=fs::read(root.join("recommend.json")).unwrap();
    assert!(!respond("first.epub",approved_request,"changes-requested","Attempted overwrite","recommend.json").status.success());
    let mut reformatted=card.clone();
    reformatted.insert(0,b' ');
    fs::write(root.join("reformatted.json"),&reformatted).unwrap();
    assert!(!inspect("first.epub","reformatted.json",&abf_ir::content_fingerprint(&reformatted),"recommend.json").status.success());
    assert_eq!(fs::read(root.join("first.epub")).unwrap(),first);
    assert_eq!(fs::metadata(root.join("first.epub")).unwrap().modified().unwrap(),source_time);
    assert_eq!(fs::read(root.join("request.json")).unwrap(),card);
    assert_eq!(fs::read(root.join("recommend.json")).unwrap(),note);
    assert_eq!(fs::read_dir(&root).unwrap().count(),7);
    eprintln!("P83 exact local editorial round fixture: {}",root.display());
}
