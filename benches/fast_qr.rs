//! Benchmarks of fast_qr's own code paths, used to measure optimizations.
//! Compare runs with `cargo bench --bench fast_qr -- --save-baseline before`
//! then `cargo bench --bench fast_qr -- --baseline before`.
#![allow(clippy::incompatible_msrv)] // benches use dev-dependencies needing a newer Rust

use std::hint::black_box;
use std::time::Duration;

use criterion::{criterion_group, criterion_main, Criterion};
use fast_qr::convert::{svg::SvgBuilder, Builder, Shape};
use fast_qr::{Mask, QRBuilder, Version, ECL};

/// 13 bytes: fits every version at ECL M (version 1-M holds 14 bytes)
const DATA: &str = "fast_qr bench";

const INPUTS: [(&str, Version); 3] = [
    ("V01", Version::V01),
    ("V10", Version::V10),
    ("V40", Version::V40),
];

fn build(c: &mut Criterion) {
    let mut group = c.benchmark_group("build");
    group.measurement_time(Duration::from_secs(3));
    for (name, version) in INPUTS {
        group.bench_function(format!("{name}/auto_mask"), |b| {
            b.iter(|| {
                QRBuilder::new(black_box(DATA))
                    .ecl(ECL::M)
                    .version(version)
                    .build()
                    .unwrap()
            })
        });
        group.bench_function(format!("{name}/forced_mask"), |b| {
            b.iter(|| {
                QRBuilder::new(black_box(DATA))
                    .ecl(ECL::M)
                    .version(version)
                    .mask(Mask::Checkerboard)
                    .build()
                    .unwrap()
            })
        });
    }
    // Full symbol: data fills the version
    group.bench_function("V40/full_data", |b| {
        let data = vec![b'a'; 2300];
        b.iter(|| {
            QRBuilder::new(black_box(data.clone()))
                .ecl(ECL::M)
                .build()
                .unwrap()
        })
    });
    group.finish();
}

fn render(c: &mut Criterion) {
    let mut group = c.benchmark_group("render");
    group.measurement_time(Duration::from_secs(3));
    let qr = QRBuilder::new("https://example.com/")
        .version(Version::V40)
        .build()
        .unwrap();
    group.bench_function("V40/svg_square", |b| {
        b.iter(|| SvgBuilder::default().to_str(black_box(&qr)))
    });
    group.bench_function("V40/svg_rounded_square", |b| {
        b.iter(|| {
            SvgBuilder::default()
                .shape(Shape::RoundedSquare)
                .to_str(black_box(&qr))
        })
    });
    group.bench_function("V40/terminal", |b| b.iter(|| black_box(&qr).to_str()));
    group.finish();
}

criterion_group!(benches, build, render);
criterion_main!(benches);
