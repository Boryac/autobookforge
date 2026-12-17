//! 性能基线：百万字 TXT → EPUB。
//!
//! 运行：`cargo bench -p abf-pipeline`。
//! 目标：百万字（约 1,000,000 字符）纯文本构建 EPUB 的端到端耗时 < 1.5s。

use std::time::Duration;

use criterion::{criterion_group, criterion_main, Criterion, Throughput};

use abf_export::EpubExporter;
use abf_ingest::structure::reconstruct;
use abf_layout::{DesignTokens, LayoutSettings, StyleCompiler};

fn gen_text(target_chars: usize) -> String {
    let para = "这是一段用于性能基线测试的中文正文内容，包含标点、数字123与常见符号。";
    let mut s = String::with_capacity(target_chars * 3 + 1024);
    let mut ch = 1;
    while s.chars().count() < target_chars {
        s.push_str(&format!("第{ch}章 测试章节\n"));
        for _ in 0..200 {
            s.push_str(para);
            s.push('\n');
        }
        ch += 1;
        if ch > 5000 {
            break;
        }
    }
    s
}

fn bench_million_char(c: &mut Criterion) {
    let text = gen_text(1_000_000);
    let mut group = c.benchmark_group("million_char");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(15));

    group.bench_function("txt_to_epub", |b| {
        b.iter(|| {
            let (book, _stats) = reconstruct(&text, "百万字测试");
            let tokens = DesignTokens::default_simple();
            let settings = LayoutSettings::default();
            let compiled = StyleCompiler.compile(&tokens, &settings).unwrap();
            let exp = EpubExporter::new(
                compiled.css,
                compiled.body_class,
                settings,
                "zh-CN",
            );
            let mut p = std::env::temp_dir();
            p.push(format!("abf_bench_{}.epub", std::process::id()));
            let report = exp.export(&book, None, &p).expect("导出");
            assert!(report.bytes > 0);
        })
    });
    group.finish();
}

criterion_group!(benches, bench_million_char);
criterion_main!(benches);
