use std::{fs,process::Command,sync::atomic::{AtomicU64,Ordering}};

#[test]
fn native_bi_report_cites_only_explicit_conflicting_event_dates() {
    static NEXT:AtomicU64=AtomicU64::new(0);
    let base=std::env::temp_dir();
    let root=(0..32).find_map(|_| {
        let p=base.join(format!("abf-bi-event-cli-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        match fs::create_dir(&p) {
            Ok(())=>Some(p),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>None,
            Err(e)=>panic!("{e}"),
        }
    }).expect("new synthetic BI directory");
    let first="【事件日期】gate-crossing | 1901-05-12";
    let second="【事件日期】gate-crossing | 1901-05-15";
    let manuscript=format!("# 第一章\n\n{first}\n\n{first}\n\n【时间】1901-06-03\n\n作者写下“【事件日期】gate-crossing | 1901-05-01”。\n\n# 第二章\n\n{second}\n\n【事件日期】gate-crossing | 1901-02-29\n\n【事件日期】other-event | 1901-05-12\n\n【时间】1901-05-28\n");
    let input=root.join("book.md");
    let output=root.join("review.md");
    fs::write(&input,&manuscript).unwrap();
    let native=Command::new(env!("CARGO_BIN_EXE_abf")).current_dir(&root)
        .args(["bi","book.md","--out","review.md"]).output().unwrap();
    assert!(native.status.success(),"{}",String::from_utf8_lossy(&native.stderr));
    let report=fs::read_to_string(&output).unwrap();
    let tail=report.split_once("### 作者标记的事件日期").unwrap().1;
    let events=tail.lines().take_while(|line| !line.starts_with("## ") && !line.starts_with("### "))
        .collect::<Vec<_>>().join("\n");
    assert!(events.contains("有效标记 4，未识别或无效 1，同一事件的日期冲突 1"),"{events}");
    assert_eq!(events.matches("日期冲突：gate-crossing").count(),1);
    assert_eq!(events.matches("无效或不完整的事件日期标记").count(),1);
    assert_eq!(events.matches("1901-05-12").count(),1);
    assert!(!events.contains("1901-05-01")&&!events.contains("1901-02-29")&&!events.contains("other-event"));
    for (line,date,chapter) in [(first,"1901-05-12",1),(second,"1901-05-15",2)] {
        let start=line.find(date).unwrap();
        let row=events.lines().find(|s|s.contains(date)).unwrap();
        assert!(row.contains(&format!("第 {chapter} 章"))&&row.contains(&format!("UTF-8 字节 {start}–{}",start+10)),"{row}");
    }
    assert!(report.contains("1901-06-03")&&report.contains("1901-05-28"));
    assert_eq!(fs::read(input).unwrap(),manuscript.as_bytes());
    eprintln!("P87 native BI exact fixture: {}",root.display());
}

