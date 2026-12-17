//! 性能基线占位：章节级指纹计算。
//!
//! M1 仅建立 criterion 基线入口，后续引擎 worker 可在此基础上扩展 IR 相关基准。
//! 运行：`cargo bench -p abf-ir`。

use criterion::{criterion_group, criterion_main, Criterion};

use abf_ir::text_fingerprint;

fn bench_chapter_fingerprint(c: &mut Criterion) {
    let sample = "第一章 测试正文内容。".repeat(2000);
    c.bench_function("chapter_fingerprint", |b| b.iter(|| text_fingerprint(&sample)));
}

criterion_group!(benches, bench_chapter_fingerprint);
criterion_main!(benches);
