#![cfg(windows)]
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};

struct Fixture { parent: PathBuf, root: PathBuf }
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = parent.join(format!("abf-release-review-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { parent, root }
    }
    fn run(&self, args: &[&str]) -> Output {
        self.run_in(&self.root,args)
    }
    fn run_in(&self, dir: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(dir).args(args).output().unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.root.parent() == Some(self.parent.as_path())
            && self.root.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("abf-release-review-"))
            && self.root.canonicalize().as_ref().ok() == Some(&self.root)
        { let _ = fs::remove_dir_all(&self.root); }
    }
}

fn parse(out: Output, success: bool) -> Value {
    assert_eq!(out.status.success(), success, "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[derive(Debug, Eq, PartialEq)]
enum EntryState {
    Directory,
    File { bytes: u64, written: SystemTime, blake3: String },
}

fn tree(path: &Path) -> Vec<(PathBuf, EntryState)> {
    let mut output = Vec::new();
    fn visit(path: &Path, output: &mut Vec<(PathBuf, EntryState)>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let info = fs::symlink_metadata(&path).unwrap();
            if info.is_dir() {
                // NTFS directory write times may have cached observations after
                // the earlier build; paths and type still detect every leaf.
                output.push((path.clone(), EntryState::Directory));
                visit(&path, output);
            } else {
                assert!(info.is_file(), "unexpected fixture entry: {path:?}");
                let contents = fs::read(&path).unwrap();
                assert_eq!(contents.len() as u64, info.len());
                output.push((path, EntryState::File {
                    bytes: info.len(), written: info.modified().unwrap(),
                    blake3: abf_ir::content_fingerprint(&contents),
                }));
            }
        }
    }
    visit(path, &mut output);
    output.sort_by(|a, b| a.0.cmp(&b.0));
    output
}

#[test]
fn two_sealed_projects_review_in_author_order_without_creating_a_package() {
    let f = Fixture::new();
    let member_root = f.root.join("release-root");
    fs::create_dir(&member_root).unwrap();
    let mut rows = Vec::new();
    let mut sealed = Vec::new();
    for (id,title,language) in [("zeta","First planned release","en-GB"),("alpha","Second planned release","en-US")] {
        fs::create_dir(member_root.join(id)).unwrap();
        fs::write(member_root.join(id).join("Bookfile.toml"), format!(
            "[book]\ntitle='{title}'\nauthor='Review author'\nlanguage='{language}'\n[[chapters]]\nsource='draft.md'\n"
        )).unwrap();
        let draft=member_root.join(id).join("draft.md");
        fs::write(&draft,"# Volume\n\nOriginal passage already reviewed and sealed.").unwrap();
        let result=parse(f.run_in(&member_root,&["batch",id,"--content-gate","--json"]),true);
        let job=&result["jobs"][0];
        let attempt=&job["attempt_receipt"];
        let path=PathBuf::from(job["artifacts"][0].as_str().unwrap());
        let bytes=fs::read(&path).unwrap();
        sealed.push((path,bytes,attempt["receipt"]["artifact"]["blake3"].clone()));
        rows.push(json!({"project_id":id,"run_id":attempt["receipt"]["run_id"],"receipt_blake3":attempt["receipt_blake3"],
            "metadata":{"title":title,"author":"Review author","language":language}}));
        fs::write(&draft,"This working manuscript changed after the explicit sealed attempt.").unwrap();
    }
    let mut plan=json!({"schema_version":1,"members":rows});
    let write_plan=|p:&Value| {
        let data=serde_json::to_vec(p).unwrap();
        fs::write(f.root.join("review.json"), &data).unwrap();
        abf_ir::content_fingerprint(&data)
    };
    let call=|| f.run(&["channel-pack","--channel","apple-books","--review-release","review.json","--review-root","release-root","--json"]);
    let fingerprint=write_plan(&plan);
    let before=tree(&f.root);
    let report=parse(call(), true);
    assert_eq!(report["operation"],"sealed_epub_handoff_preflight");
    assert_eq!(report["plan_blake3"],fingerprint);
    assert_eq!(report["publication_approved"],false);
    assert_eq!(report["read_only"],true);
    assert_eq!(report["ready"],true);
    assert_eq!(report["members"][0]["project_id"],"zeta");
    assert_eq!(report["members"][1]["project_id"],"alpha");
    assert_eq!(report["members"][0]["epub_blake3"],sealed[0].2);
    assert_eq!(report["members"][1]["epub_blake3"],sealed[1].2);
    assert_eq!(report["budget_reserved_bytes"].as_u64(),Some((sealed[0].1.len()+sealed[1].1.len()) as u64));
    assert_eq!(tree(&f.root), before);

    let prior_seal=plan["members"][0]["receipt_blake3"].clone();
    plan["members"][0]["receipt_blake3"]=json!("0".repeat(64));
    plan["members"][1]["metadata"]["title"]=json!("Not the title in the sealed book");
    write_plan(&plan);
    let before=tree(&f.root);
    let blocked=parse(call(), false);
    assert_eq!(blocked["ready"],false);
    assert_eq!(blocked["members"][0]["outcome"],"blocked");
    assert_eq!(blocked["members"][1]["outcome"],"blocked");
    assert!(blocked["members"][1]["message"].as_str().unwrap().contains("does not match"));
    assert_eq!(tree(&f.root), before);

    plan["members"][0]["receipt_blake3"]=prior_seal;
    write_plan(&plan);
    let before=tree(&f.root);
    let partial=parse(call(),false);
    assert_eq!(partial["members"][0]["outcome"],"ready");
    assert_eq!(partial["members"][1]["outcome"],"blocked");
    assert_eq!(partial["ready"],false);
    assert_eq!(tree(&f.root), before);
    for (path,bytes,_) in &sealed { assert_eq!(fs::read(path).unwrap(),*bytes); }

    // The reviewed plan lives inside the fixture, but the release root and
    // the destination are disjoint siblings. No project is accessed by alias.
    let reread = partial;
    assert_eq!(reread["members"][0]["outcome"],"ready");
    assert_eq!(reread["members"][1]["outcome"],"blocked");
    let binding = reread["handoff_binding_blake3"].as_str().unwrap();
    let handoff = |member: &str, review_root: &str, channel: &str, expected: &str, out: &str| f.run(&[
        "channel-pack","--channel",channel,"--review-release","review.json",
        "--review-root",review_root,"--json","--handoff-member",member,
        "--expected-handoff-binding-blake3",expected,"--out",out,
    ]);
    let original_projects=tree(&member_root);
    let wrong_binding = "0".repeat(64);
    for (member, review_root, channel, expected, out) in [
        ("zeta","release-root","apple-books",wrong_binding.as_str(),"wrong-digest"),
        ("zeta",".","apple-books",binding,"wrong-root"),
        ("zeta","release-root","wechat-read",binding,"wrong-channel"),
        ("Zeta","release-root","apple-books",binding,"wrong-case"),
        ("missing","release-root","apple-books",binding,"missing-member"),
        ("alpha","release-root","apple-books",binding,"blocked-member"),
        ("zeta","release-root","apple-books",binding,"release-root/inside"),
    ] {
        assert!(!handoff(member,review_root,channel,expected,out).status.success());
        assert!(!f.root.join(out).exists());
        assert_eq!(tree(&member_root), original_projects);
    }
    let package = parse(handoff("zeta","release-root","apple-books",binding,"package"),true);
    assert_eq!(package["release_selection"]["project_id"],"zeta");
    assert_eq!(package["release_selection"]["handoff_binding_blake3"],binding);
    assert_eq!(package["publication_approved"],false);
    assert_eq!(fs::read(f.root.join("package/publication.epub")).unwrap(),sealed[0].1);
    let digest=package["manifest_blake3"].as_str().unwrap();
    assert!(f.run(&["channel-pack","--channel","apple-books","--verify-dir","package",
        "--manifest-blake3",digest]).status.success());
    let old_package=tree(&f.root.join("package"));
    assert!(!handoff("zeta","release-root","apple-books",binding,"package").status.success());
    assert_eq!(tree(&f.root.join("package")), old_package);
    plan["members"][0]["metadata"]["description"]=json!("Changed after retaining the review.");
    write_plan(&plan);
    assert!(!handoff("zeta","release-root","apple-books",binding,"stale-plan").status.success());
    assert!(!f.root.join("stale-plan").exists());
    assert_eq!(tree(&member_root), original_projects);
    let forbidden=f.run(&["channel-pack","--channel","apple-books","--review-release","review.json","--review-root",".","--out","should-not-exist","--json"]);
    assert!(!forbidden.status.success() && !f.root.join("should-not-exist").exists());
}
