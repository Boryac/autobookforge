use serde_json::{json,Value};
use std::{fs,process::{Command,Output},sync::atomic::{AtomicU64,Ordering}};

#[test]
fn exact_local_voice_plan_omits_only_selected_structured_cues() {
    static NEXT:AtomicU64=AtomicU64::new(0);
    let parent=std::env::temp_dir();
    let root=(0..32).find_map(|_|{
        let p=parent.join(format!("abf-ssml-voice-cli-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        match fs::create_dir(&p) {
            Ok(())=>Some(p),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>None,
            Err(e)=>panic!("{e}"),
        }
    }).expect("unable to create voice test directory");
    let content="# 第一章\n\n甲：快看 A & B。\n丙：我仍由默认旁白朗读。\n丁：我也未被选中。\n\n路人记下了甲的名字。\n\n甲：这是独立行，不作为台词分配。\n\n# 第二章\n\n乙：天已经亮了。\n甲：继续记录。\n戊：旁白保留这个角色提示。\n";
    fs::write(root.join("book.md"),content).unwrap();
    let plan=json!({"schema_version":1,"manuscript_blake3":abf_ir::content_fingerprint(content.as_bytes()),
        "speaker_cues":"speech_only","voices":[
            {"speaker":"甲","voice":"reader-a","expected_occurrences":2},
            {"speaker":"乙","voice":"reader-b","expected_occurrences":1}
        ]});
    let write=|name,p:&Value|fs::write(root.join(name),serde_json::to_vec(p).unwrap()).unwrap();
    write("voices.json",&plan);
    let run=|args:&[&str]|Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&root)
        .args(["ssml","book.md","--language","zh-CN"]).args(args).output().unwrap();
    let check=|out:Output|assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
    check(run(&["--out","plain"]));
    check(run(&["--out","voices","--voice-plan","voices.json"]));
    check(run(&["--out","plain-repeat"]));

    let plain=fs::read_to_string(root.join("plain/chapter-0001.ssml")).unwrap();
    let first=fs::read_to_string(root.join("voices/chapter-0001.ssml")).unwrap();
    let second=fs::read_to_string(root.join("voices/chapter-0002.ssml")).unwrap();
    assert!(plain.contains("甲：快看 A &amp; B。"));
    assert_eq!(fs::read(root.join("plain-repeat/chapter-0001.ssml")).unwrap(),plain.as_bytes());
    assert_eq!(fs::read(root.join("plain-repeat/chapter-0002.ssml")).unwrap(),fs::read(root.join("plain/chapter-0002.ssml")).unwrap());
    assert!(first.contains(r#"<voice name="reader-a">快看 A &amp; B。</voice>"#));
    assert!(!first.contains("甲：快看"));
    assert!(first.contains("路人记下了甲的名字。")&&first.contains("丙：我仍由默认旁白朗读。"));
    assert!(first.contains("甲：这是独立行，不作为台词分配。")&&first.matches("<voice ").count()==1);
    assert!(second.contains(r#"<voice name="reader-b">天已经亮了。</voice>"#));
    assert!(second.contains(r#"<voice name="reader-a">继续记录。</voice>"#));
    assert!(!second.contains("乙：")&&!second.contains("甲："));
    for (rel,alter) in [
        ("stale",0),("wrong-count",1),("wrong-voice",2),("unapproved-cue-policy",3),("duplicate-role",4),
    ] {
        let mut p=plan.clone();
        match alter {
            0=>p["manuscript_blake3"]=json!("0".repeat(64)),
            1=>p["voices"][0]["expected_occurrences"]=json!(3),
            2=>p["voices"][0]["voice"]=json!("https://invalid.example/voice"),
            3=>p["speaker_cues"]=json!("guess"),
            _=>p["voices"][1]=p["voices"][0].clone(),
        }
        write("invalid.json",&p);
        assert!(!run(&["--out",rel,"--voice-plan","invalid.json"]).status.success());
        assert!(!root.join(rel).exists());
    }
    assert!(!run(&["--out","mixed","--voice-plan","voices.json","--pacing-plan","voices.json"]).status.success());
    assert!(!root.join("mixed").exists());
    let read_manifest=|name|serde_json::from_slice::<Value>(&fs::read(root.join(name).join("manifest.json")).unwrap()).unwrap();
    assert_eq!(read_manifest("plain"),read_manifest("voices"));
    assert_eq!(fs::read(root.join("book.md")).unwrap(),content.as_bytes());
    eprintln!("P85 local SSML voice fixture: {}",root.display());
}

