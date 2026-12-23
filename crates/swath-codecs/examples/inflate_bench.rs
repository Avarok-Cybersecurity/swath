//! Release timings (median of 9, one thread) of inflating a PNG's IDAT stream: swath's
//! inflater reading the chunks in place, and zlib-rs (flate2) on the concatenated stream; and
//! of the whole `png_load`.
//! `cargo run --release -p swath-codecs --example inflate_bench -- bench/fixtures/car-5472.png`
use std::time::Instant;

use swath_codecs::inflate::{Inflater, Progress};

fn idat_ranges(png: &[u8]) -> Vec<std::ops::Range<usize>> {
    let (mut i, mut out) = (8, Vec::new());
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
        if &png[i + 4..i + 8] == b"IDAT" {
            out.push(i + 8..i + 8 + len);
        }
        i += 12 + len;
    }
    out
}

fn median(name: &str, mut f: impl FnMut() -> usize) {
    let size = f();
    let mut t: Vec<f64> = (0..9)
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    println!(
        "{{\"inflater\":\"{name}\",\"ms\":{:.2},\"outBytes\":{size}}}",
        t[4]
    );
}

fn main() {
    let png = std::fs::read(std::env::args().nth(1).expect("a PNG")).unwrap();
    let ranges = idat_ranges(&png);
    let (w, h) = (
        u32::from_be_bytes(png[16..20].try_into().unwrap()) as usize,
        u32::from_be_bytes(png[20..24].try_into().unwrap()) as usize,
    );
    let channels = [1, 0, 3, 1, 2, 0, 4][usize::from(png[25].min(6))];
    let size = h * (1 + w * channels);
    median("swath inflate", || {
        let mut out = vec![0u8; size];
        let mut inf = Inflater::new(&png, &ranges).unwrap();
        assert!(matches!(
            inf.run(&mut out, usize::MAX).unwrap(),
            Progress::Done { .. }
        ));
        inf.position()
    });
    let o = swath_codecs::PngloadOptions {
        fail_on: swath_codecs::FailOn::Error,
        max_pixels: 1 << 30,
        max_metadata_bytes: 1 << 26,
    };
    median("swath png_load", || {
        swath_codecs::png_load(&png, &o).unwrap().image.width() as usize
    });
    let z: Vec<u8> = ranges
        .iter()
        .flat_map(|r| png[r.clone()].to_vec())
        .collect();
    median("zlib-rs (flate2)", || {
        let mut d = flate2::Decompress::new(true);
        let mut out = Vec::with_capacity(size);
        d.decompress_vec(&z, &mut out, flate2::FlushDecompress::Finish)
            .unwrap();
        out.len()
    });
}
