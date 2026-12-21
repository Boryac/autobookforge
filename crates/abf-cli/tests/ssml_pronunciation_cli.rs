use std::{fs, path::Path, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};
use serde_json::{Value, json};

fn invoke(source: &Path, output: &Path, options: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_abf"));
    command.args(["ssml", "--language", "zh-CN"]).arg(source).arg("--out").arg(output);
    for (flag, path) in options { command.arg(flag).arg(path); }
    command.output().unwrap()
}

#[test]
fn source_bound_pronunciation_is_exact_and_strict_before_new_bundle() {
    const SOURCE: &str = "# First\n\n先到重庆，然后去朝阳，再回到重庆。\n\n# Second\n\n这两行不需要发音提示。\n";
    let root = std::env::temp_dir().join(format!("abf-ssml-pronunciation-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let source = root.join("primary.md");
    let plan = root.join("original-pronunciation.json");
    let plain = root.join("plain");
    let spoken = root.join("phonemes");
    fs::write(&source,SOURCE).unwrap();
    let source_time = fs::metadata(&source).unwrap().modified().unwrap();
    let (book, _) = abf_ingest::structure::reconstruct(SOURCE,"primary");
    assert_eq!(book.chapters.len(),2);
    let (block_index, block) = book.chapters[0].blocks.iter().enumerate().find(|(_,b)| b.text.contains("重庆")).unwrap();
    assert_eq!(block.kind, abf_ir::BlockKind::Paragraph);
    let target = |expected: &str, kind: &str, value: &str| {
        let offset = block.text.find(expected).unwrap();
        json!({"chapter_id":book.chapters[0].id, "block":block_index, "start_byte":offset,
            "end_byte":offset+expected.len(), "expected":expected, "pronunciation":{"kind":kind,"value":value}})
    };
    let rows = vec![target("重庆","ipa","ʈʂʰʊŋ˧˥ tɕʰiŋ˥˩"),target("朝阳","alias","朝读 & <规范>")];
    let source_digest=abf_ir::content_fingerprint(SOURCE.as_bytes());
    let original=json!({"schema_version":1,"manuscript_blake3":source_digest,"hints":rows});
    let write_plan=|value: &Value| fs::write(&plan,serde_json::to_vec(value).unwrap()).unwrap();
    write_plan(&original);
    let baseline=invoke(&source,&plain,&[]);
    assert!(baseline.status.success(),"{}",String::from_utf8_lossy(&baseline.stderr));
    let annotation=invoke(&source,&spoken,&[("--pronunciation-plan",&plan)]);
    assert!(annotation.status.success(),"{}",String::from_utf8_lossy(&annotation.stderr));
    let script=fs::read_to_string(spoken.join("chapter-0001.ssml")).unwrap();
    assert!(script.contains("<phoneme alphabet=\"ipa\" ph=\"ʈʂʰʊŋ˧˥ tɕʰiŋ˥˩\">重庆</phoneme>"));
    assert!(script.contains("<sub alias=\"朝读 &amp; &lt;规范&gt;\">朝阳</sub>"));
    assert!(script.contains("再回到重庆。"));
    assert_eq!(script.matches("<phoneme ").count(),1);
    assert!(!script.contains("<audio"));
    assert_eq!(fs::read(spoken.join("chapter-0002.ssml")).unwrap(),fs::read(plain.join("chapter-0002.ssml")).unwrap());
    assert_eq!(fs::read(spoken.join("manifest.json")).unwrap(),fs::read(plain.join("manifest.json")).unwrap());
    assert_eq!(fs::read(&source).unwrap(),SOURCE.as_bytes());
    assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(), source_time);
    assert!(!invoke(&source,&spoken,&[("--pronunciation-plan",&plan)]).status.success());
    assert_eq!(fs::read_to_string(spoken.join("chapter-0001.ssml")).unwrap(),script);

    for (index,different) in [
        { let mut p=original.clone(); p["hints"][0]["start_byte"]=json!(p["hints"][0]["start_byte"].as_u64().unwrap()+1); p },
        { let mut p=original.clone(); let duplicate=p["hints"][0].clone(); p["hints"].as_array_mut().unwrap().push(duplicate); p },
        { let mut p=original.clone(); p["hints"][0]["pronunciation"]["value"]=json!("<audio/>"); p },
        { let mut p=original.clone(); p["hints"][1]["pronunciation"]["value"]=json!("control\u{000b}"); p },
        { let mut p=original.clone(); p["hints"][1]["pronunciation"]["kind"]=json!("voice"); p },
        { let mut p=original.clone(); p["manuscript_blake3"]=json!("0".repeat(64)); p },
        { let mut p=original.clone(); p["hints"]=json!([]); p },
    ].into_iter().enumerate() {
        write_plan(&different);
        let out=root.join(format!("denied-{index}"));
        assert!(!invoke(&source,&out,&[("--pronunciation-plan",&plan)]).status.success());
        assert!(!out.exists());
    }
    let out=root.join("denied-repeated-field");
    fs::write(&plan, format!("{{\"schema_version\":1,{}", &serde_json::to_string(&original).unwrap()[1..])).unwrap();
    assert!(!invoke(&source,&out,&[("--pronunciation-plan",&plan)]).status.success() && !out.exists());
    write_plan(&original);
    let out=root.join("denied-competing-mode");
    assert!(!invoke(&source,&out,&[("--pronunciation-plan",&plan),("--pacing-plan",&plan)]).status.success() && !out.exists());
    fs::write(&source,format!("{SOURCE}\n更改。")).unwrap();
    let out=root.join("denied-stale-source");
    assert!(!invoke(&source,&out,&[("--pronunciation-plan",&plan)]).status.success() && !out.exists());
    fs::write(&source,SOURCE).unwrap();
    eprintln!("P82 local SSML exact pronunciation fixture: {}",spoken.display());
}
