use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use std::time::Duration;

fn configured_criterion() -> Criterion {
    Criterion::default()
        .warm_up_time(Duration::from_secs(3))
        .measurement_time(Duration::from_secs(60))
        .sample_size(700)
        .noise_threshold(0.02)
}

fn bench_passes(c: &mut Criterion) {
    let source: String = include_str!("../tests/normaldoc.kd").to_string();
    let source_long: String = include_str!("../tests/normaldoc.kd").repeat(10).to_string();

    // let tokens = parser::lexer::tokenize(black_box(&source)).unwrap();

    c.bench_function("tokenize", |b| {
        b.iter(|| parser::lexer::tokenize(black_box(&source_long)).unwrap())
    });

    c.bench_function("parse", |b| {
        b.iter(|| parser::parser::parse(black_box(&source)).unwrap())
    });

    c.bench_function("lower", |b| {
        b.iter_batched(
            || parser::parser::parse(&source).unwrap(),
            parser::lower::lower_document,
            BatchSize::SmallInput,
        )
    });

    c.bench_function("resolve", |b| {
        b.iter_batched(
            || {
                let doc = parser::parser::parse(&source).unwrap();
                parser::lower::lower_document(doc).unwrap()
            },
            parser::semantic::resolve,
            BatchSize::SmallInput,
        )
    });
}

criterion_group! {
    name = normal_document_bench;
    config = configured_criterion();
    targets = bench_passes
}

criterion_main!(normal_document_bench);
