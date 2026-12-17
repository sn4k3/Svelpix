//! Engine benchmarks on synthetic images (no personal photos needed).
//!
//! `cargo bench -p svelpix-core --bench engine`
use std::hint::black_box;
use std::sync::atomic::AtomicBool;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use svelpix_codecs::{
    ChromaSampling, JpegEncodeParams, QuantTables, butteraugli_distance, decode_jpeg, encode_jpeg,
    resize, synthetic,
};
use svelpix_core::{OptimizationPolicy, Profile, ResourceLimits, inspect, optimize};

fn sample(width: u16, height: u16, quality: u8) -> Vec<u8> {
    encode_jpeg(
        &synthetic::photo_like(width, height),
        &JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode")
}

fn codecs(c: &mut Criterion) {
    let jpeg = sample(1024, 768, 92);
    let img = decode_jpeg(&jpeg).expect("decode");
    let params = JpegEncodeParams {
        quality: 85,
        sampling: ChromaSampling { h: 2, v: 2 },
        tables: QuantTables::AnnexK,
        progressive: true,
    };
    let mut g = c.benchmark_group("codecs_1024x768");
    g.bench_function("decode", |b| b.iter(|| decode_jpeg(black_box(&jpeg))));
    g.bench_function("encode_q85_progressive", |b| {
        b.iter(|| encode_jpeg(black_box(&img), &params))
    });
    g.bench_function("resize_to_512", |b| {
        b.iter(|| resize(black_box(&img), 512, 384))
    });
    let other = decode_jpeg(&encode_jpeg(&img, &params).expect("encode")).expect("decode");
    g.sample_size(10);
    g.bench_function("butteraugli", |b| {
        b.iter(|| butteraugli_distance(black_box(&img), black_box(&other)))
    });
    g.finish();
}

fn engine(c: &mut Criterion) {
    let jpeg = sample(1024, 768, 95);
    let limits = ResourceLimits::default();
    c.bench_function("inspect_1024x768", |b| {
        b.iter(|| inspect(black_box(&jpeg), &limits))
    });
    let mut g = c.benchmark_group("optimize_1024x768");
    g.sample_size(10);
    for profile in [Profile::Lossless, Profile::Balanced] {
        let policy = OptimizationPolicy {
            profile,
            ..Default::default()
        };
        let cancel = AtomicBool::new(false);
        g.bench_with_input(
            BenchmarkId::from_parameter(profile.id()),
            &jpeg,
            |b, data| b.iter(|| optimize(black_box(data), &policy, &cancel)),
        );
    }
    g.finish();
}

criterion_group!(benches, codecs, engine);
criterion_main!(benches);
