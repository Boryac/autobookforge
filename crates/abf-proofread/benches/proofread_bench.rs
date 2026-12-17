//! 四层漏斗（L1+L2）百万字级吞吐基线。

use criterion::{criterion_group, criterion_main, Criterion};

use abf_ir::AuthorSource;
use abf_proofread::{ProofreadConfig, ProofreadEngine};

fn sample_text(target_bytes: usize) -> String {
    let unit = "他迫不急待地推开门，山风裹着雾气涌了进来。这是是最后的机会。。道观的钟声在远处回荡，一如继往地沉稳。";
    let mut s = String::with_capacity(target_bytes + unit.len());
    while s.len() < target_bytes {
        s.push_str(unit);
        s.push('\n');
    }
    s
}

fn bench_proofread(c: &mut Criterion) {
    // 约 20 万汉字（≈600KB UTF-8），覆盖百万字级吞吐的量级。
    let text = sample_text(600_000);
    let src = AuthorSource::new(text);
    let cfg = ProofreadConfig::default();

    c.bench_function("proofread_l1_l2_600kb", |b| {
        b.iter(|| {
            let rep = ProofreadEngine::run(&src, &cfg, None, None);
            criterion::black_box(rep.patches.len());
        })
    });
}

criterion_group!(benches, bench_proofread);
criterion_main!(benches);
