#![cfg(windows)]
use serde_json::{Value,json};
use std::{fs, path::Path, process::{Command,Output}, time::{SystemTime, UNIX_EPOCH}};

// Two different correctly framed 1×1 PNG images of the same size.
const RED: &[u8] = &[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,2,0,0,0,144,119,83,222,0,0,0,12,73,68,65,84,120,156,99,72,73,77,3,0,2,96,1,48,172,235,209,109,0,0,0,0,73,69,78,68,174,66,96,130];
const BLUE: &[u8] = &[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,2,0,0,0,144,119,83,222,0,0,0,12,73,68,65,84,120,156,99,56,113,242,20,0,4,184,2,92,11,86,18,254,0,0,0,0,73,69,78,68,174,66,96,130];

fn run(project: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(project)
        .args(["package-assets","--selection","selected.json"]).args(options).output().unwrap()
}
fn observed(output: Output, success: bool) -> Value {
    assert_eq!(output.status.success(),success,"{}",String::from_utf8_lossy(&output.stderr));
    let result=serde_json::from_slice::<Value>(&output.stdout).unwrap();
    assert_eq!(result["ownership_or_license_verified"],false);
    assert_eq!(result["publication_approved"],false);
    let text=String::from_utf8(output.stdout).unwrap();
    for private in ["source-private-name.png","Declared attribution A","Credit Holder","art.example","private-unselected"] {
        assert!(!text.contains(private));
    }
    result
}

#[test]
fn exact_raster_bytes_and_attribution_are_independent_across_local_project_selections() {
    assert_eq!(RED.len(),BLUE.len());
    assert_ne!(RED,BLUE);
    let root=std::env::temp_dir().join(format!("abf-package-assets-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let a=root.join("project-a");
    let b=root.join("project-b");
    let make=|project:&Path,folder:&str| {
        let library=project.join(folder);
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("source-private-name.png"),RED).unwrap();
        fs::write(library.join("unselected.png"),b"private-unselected; not a raster").unwrap();
        fs::write(library.join("notice.txt"),"Declared attribution A").unwrap();
        fs::write(library.join("abf-package.json"),serde_json::to_vec(&json!({
            "schema_version":1,"id":"art","version":"1.2.0","kind":"asset","files":[
            {"id":"selected","path":"source-private-name.png","kind":"image","title":"Figure","creator":"Credit Holder",
             "source":"https://art.example/figure","license":"MIT","notice":"notice.txt"},
            {"id":"nc","path":"unselected.png","kind":"image","title":"Second figure","creator":"Other",
             "source":"https://art.example/other","license":"CC-BY-NC-4.0","notice":null}]})).unwrap()).unwrap();
        fs::write(project.join("selected.json"),serde_json::to_vec(&json!({"schema_version":1,"packages":[
            {"folder":folder,"id":"art","version":"1.2.0","files":["selected"]}]})).unwrap()).unwrap();
        library
    };
    let first=make(&a,"images-a");
    let second=make(&b,"images-b");
    let asset=second.join("source-private-name.png");
    let source_time=fs::metadata(&asset).unwrap().modified().unwrap();
    let retained=run(&a,&[]);
    let original=retained.stdout.clone();
    let info=observed(retained,true);
    let digest=abf_ir::content_fingerprint(&original);
    let receipt=b.join("retained.json");
    fs::write(&receipt,&original).unwrap();
    let same=||run(&b,&["--expect-receipt","retained.json","--expect-blake3",&digest]);
    let both=observed(same(),true);
    assert_eq!(info["evidence"],both["evidence"]);
    assert_eq!(both["comparison"],json!({"matches":true,"selection_matches":true,
        "payloads_match":true,"attribution_matches":true,"commercial_policy_matches":true}));
    assert_eq!(both["evidence"]["assets"][0]["payload_blake3"],abf_ir::content_fingerprint(RED));
    assert_eq!(fs::metadata(&asset).unwrap().modified().unwrap(),source_time);
    assert_eq!(fs::read(&asset).unwrap(),RED);

    fs::write(&asset,BLUE).unwrap();
    let changed=observed(same(),false);
    assert_eq!(changed["comparison"]["selection_matches"],true);
    assert_eq!(changed["comparison"]["payloads_match"],false);
    assert_eq!(changed["comparison"]["attribution_matches"],true);
    assert_eq!(changed["evidence"]["assets"][0]["bytes"],RED.len());
    assert_eq!(fs::read(&asset).unwrap(),BLUE);
    fs::write(&asset,RED).unwrap();
    fs::write(second.join("notice.txt"),"Declared attribution B").unwrap();
    let changed=observed(same(),false);
    assert_eq!(changed["comparison"]["payloads_match"],true);
    assert_eq!(changed["comparison"]["attribution_matches"],false);
    assert!(!run(&b,&["--expect-receipt","retained.json","--expect-blake3",&"0".repeat(64)]).status.success());

    // Selecting the NC image uses the normal explicit use policy before bytes.
    fs::write(second.join("unselected.png"),RED).unwrap();
    let mut selection: Value=serde_json::from_slice(&fs::read(b.join("selected.json")).unwrap()).unwrap();
    selection["packages"][0]["files"]=json!(["nc"]);
    fs::write(b.join("selected.json"),serde_json::to_vec(&selection).unwrap()).unwrap();
    let denied=run(&b,&[]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("attribution rules"));
    assert_eq!(observed(run(&b,&["--noncommercial"]),true)["evidence"]["commercial_policy"],false);
    assert_eq!(fs::read(&receipt).unwrap(),original);
    assert_eq!(fs::read(first.join("source-private-name.png")).unwrap(),RED);
    assert!(info.get("duplicate_review").is_none());
}

#[test]
fn duplicate_review_groups_only_exact_real_png_bytes_and_never_combines_credits() {
    let root=std::env::temp_dir().join(format!("abf-package-duplicate-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    for (id, creator, payload, leaf) in [
        ("first","Declared credit A",RED,"first.png"),
        ("second","Declared credit B",RED,"second.png"),
        ("different","Declared credit C",BLUE,"different.png"),
    ] {
        let folder=root.join(id);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(leaf), payload).unwrap();
        fs::write(folder.join("abf-package.json"),serde_json::to_vec(&json!({
            "schema_version":1,"id":id,"version":"1.0.0","kind":"asset","files":[{
            "id":"plate","path":leaf,"kind":"image","title":"Plate","creator":creator,
            "source":"https://images.example/plate","license":"CC0-1.0","notice":null
        }]})).unwrap()).unwrap();
    }
    let packages = ["second","different","first"].map(|id|
        json!({"folder":id,"id":id,"version":"1.0.0","files":["plate"]}));
    let selection = json!({"schema_version":1,"packages":packages});
    let selection_path=root.join("selected.json");
    let selected=serde_json::to_vec(&selection).unwrap();
    fs::write(&selection_path,&selected).unwrap();
    let plain=observed(run(&root,&[]),true);
    let report=observed(run(&root,&["--review-duplicates"]),true);
    assert_eq!(report["evidence"],plain["evidence"]);
    assert_eq!(report["duplicate_review"]["groups_with_distinct_attribution"],1);
    let groups=report["duplicate_review"]["groups"].as_array().unwrap();
    assert_eq!(groups.len(),1);
    let one=&groups[0];
    assert_eq!(one["bytes"],RED.len());
    assert_eq!(one["payload_blake3"],abf_ir::content_fingerprint(RED));
    assert_eq!(one["declared_attribution_matches"],false);
    let members=one["members"].as_array().unwrap();
    assert_eq!(members.len(),2);
    assert_eq!(members[0]["package"],"first");
    assert_eq!(members[1]["package"],"second");
    assert_ne!(members[0]["attribution_blake3"],members[1]["attribution_blake3"]);
    assert_eq!(report["evidence"]["assets"].as_array().unwrap().len(),3);
    assert_eq!(fs::read(&selection_path).unwrap(),selected);
    assert_eq!(fs::read(root.join("first/first.png")).unwrap(),RED);
    assert_eq!(fs::read(root.join("second/second.png")).unwrap(),RED);
    assert_eq!(fs::read(root.join("different/different.png")).unwrap(),BLUE);
    assert_eq!(fs::read_dir(&root).unwrap().count(),4);
}
