//! Throwaway: inflate the IDAT stream of a PNG with three pure-Rust inflaters, one thread.
//! Usage: cargo run --release -- <file.png> <height * (1 + width * 3)>
use std::time::Instant;

fn idat(png: &[u8]) -> Vec<u8> {
    let (mut i, mut out) = (8, Vec::new());
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as usize;
        if &png[i + 4..i + 8] == b"IDAT" { out.extend_from_slice(&png[i + 8..i + 8 + len]); }
        i += 12 + len;
    }
    out
}

fn median(mut v: Vec<f64>) -> f64 { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] }

fn time(name: &str, n: usize, mut f: impl FnMut() -> usize) {
    let size = f();
    let v: Vec<f64> = (0..n).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).collect();
    println!("{{\"inflater\":\"{name}\",\"ms\":{:.3},\"outBytes\":{size}}}", median(v));
}

fn main() {
    let png = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let z = idat(&png);
    let cap = std::env::args().nth(2).unwrap().parse::<usize>().unwrap();
    time("fdeflate 0.3.7", 9, || {
        let mut d = fdeflate::Decompressor::new();
        let mut out = vec![0u8; cap];
        let (mut inp, mut pos) = (0, 0);
        while !d.is_done() {
            let (a, b) = d.read(&z[inp..], &mut out, pos, true).unwrap();
            inp += a; pos += b;
        }
        pos
    });
    time("zlib-rs 0.6.10 (flate2)", 9, || {
        let mut d = flate2::Decompress::new(true);
        let mut out = Vec::with_capacity(cap);
        d.decompress_vec(&z, &mut out, flate2::FlushDecompress::Finish).unwrap();
        out.len()
    });
    time("miniz_oxide 0.8.9", 9, || miniz_oxide::inflate::decompress_to_vec_zlib(&z).unwrap().len());
}
