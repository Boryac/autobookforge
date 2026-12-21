#![cfg(windows)]
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

struct Fixture { parent:PathBuf, root:PathBuf }
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.root.parent()==Some(&self.parent)
            && self.root.file_name().and_then(|n|n.to_str()).is_some_and(|s|s.starts_with("abf-reviewed-cohort-"))
            && self.root.canonicalize().as_ref().ok()==Some(&self.root)
        { let _=fs::remove_dir_all(&self.root); }
    }
}

#[test]
fn reviewed_current_cohort_checks_all_inputs_before_writing_any_outputs() {
    let parent=std::env::temp_dir().canonicalize().unwrap();
    let root=parent.join(format!("abf-reviewed-cohort-{}",std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture=Fixture{parent,root};
    let root=&fixture.root;
    for id in ["alpha","beta","unselected"] { fs::create_dir(root.join(id)).unwrap(); }
    for id in ["alpha","beta"] {
        fs::write(root.join(id).join("Bookfile.toml"),format!("[book]\ntitle='{id} synthetic review'\n[[chapters]]\nsource='draft.md'\n")).unwrap();
    }
    fs::write(root.join("unselected/Bookfile.toml"),"unselected: secret malformed fixture").unwrap();
    let original="# Volume\n\nSynthetic reviewed prose A.";
    fs::write(root.join("alpha/draft.md"), original).unwrap();
    fs::write(root.join("beta/draft.md"), original).unwrap();
    let run=|args:&[&str]|Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(root).args(args).output().unwrap();
    let scoped=|extra:&[&str]| {
       let mut args=vec!["batch",".","--content-gate","--json","--review-project","beta","--review-project","alpha"];
       args.extend_from_slice(extra);run(&args)
    };
    let plan=scoped(&["--dry-run"]);
    assert!(plan.status.success(),"{}",String::from_utf8_lossy(&plan.stderr));
    let reviewed:Value=serde_json::from_slice(&plan.stdout).unwrap();
    let rows=reviewed["jobs"].as_array().unwrap();
    assert_eq!(rows.len(),2);
    assert_eq!(rows[0]["project_id"],"alpha");
    assert_eq!(rows[1]["project_id"],"beta");
    assert_eq!(rows[0]["outcome"],"ready");
    assert_eq!(rows[1]["outcome"],"ready");
    assert!(!reviewed.to_string().contains("unselected"));
    assert!(!reviewed.to_string().contains("Bookfile.toml"));
    let a=format!("alpha={}",rows[0]["inputs_blake3"].as_str().unwrap());
    let b=format!("beta={}",rows[1]["inputs_blake3"].as_str().unwrap());
    assert!(!scoped(&["--review-input",&a]).status.success());
    assert!(!scoped(&["--review-input",&a,"--review-input",&a]).status.success());
    assert!(!scoped(&["--review-input",&a,"--review-input",&b,"--review-input",&format!("unselected={}","0".repeat(64))]).status.success());
    let build=||scoped(&["--review-input",&a,"--review-input",&b]);
    fs::write(root.join("beta/draft.md"), original.replace("prose A","prose B")).unwrap();
    let blocked=build();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("no builds started"));
    for id in ["alpha","beta","unselected"] { assert!(!root.join(id).join("output").exists()); }
    fs::write(root.join("beta/draft.md"), original).unwrap();
    let result=build();
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let built:Value=serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(built["input_bindings_verified_before_build"],true);
    assert_eq!(built["transactional"],false);
    assert_eq!(built["publication_approved"],false);
    for (observed,actual) in rows.iter().zip(built["jobs"].as_array().unwrap()){
      assert_eq!(observed["inputs_blake3"], actual["inputs_blake3"]);
      assert_eq!(actual["outcome"],"built");
      assert!(actual["run_id"].as_str().is_some_and(|x|x.starts_with("run-")));
      assert_eq!(actual["receipt_blake3"].as_str().unwrap().len(),64);
    }
    assert!(root.join("alpha/output").exists());
    assert!(root.join("beta/output").exists());
    assert!(!root.join("unselected/output").exists());
    assert_eq!(fs::read_to_string(root.join("beta/draft.md")).unwrap(),original);
}
