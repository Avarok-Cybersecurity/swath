//! Encoder timing on a large photo: sequential, parallel (a scoped-thread executor defined
//! here, not in the library) and the `jpeg-encoder` crate as a yardstick; output size against
//! the reference CLI (`vips copy in.v 'out.jpg[Q=75,keep=none]'`) when `vips` is on PATH.
//!
//! `cargo run --release --example enc_bench [path.jpg] [quality]`
//! (default `bench/fixtures/car-5472.jpg`, Q75, 4:2:0, standard tables, median of 5).
use std::process::Command;
use std::time::Instant;

use swath_core::image::Metadata;
use swath_core::{Executor, Job, Sequential};
use swath_jpeg::enc::{encode, EncodeInput, EncodeOptions, InputColour, Jfif, Keep, Subsample};

struct Threads(usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        std::thread::scope(|s| {
            for job in jobs {
                s.spawn(job);
            }
        });
    }
}

fn median_ms(mut f: impl FnMut() -> usize) -> (f64, usize) {
    let mut times = Vec::new();
    let mut size = 0;
    for _ in 0..5 {
        let t = Instant::now();
        size = f();
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    (times[2], size)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../bench/fixtures/car-5472.jpg"
    );
    let path = args.get(1).map(String::as_str).unwrap_or(root);
    let quality: u32 = args
        .get(2)
        .map(|q| q.parse().expect("quality"))
        .unwrap_or(75);
    let data = std::fs::read(path).expect("fixture (run `node bench/fetch-fixtures.mjs`)");
    let mut dec = jpeg_decoder::Decoder::new(&data[..]);
    let px = dec.decode().expect("decode");
    let info = dec.info().expect("info");
    assert_eq!(info.pixel_format, jpeg_decoder::PixelFormat::RGB24);
    let (w, h) = (info.width as usize, info.height as usize);
    println!("{path}: {w}x{h} RGB, Q{quality} 4:2:0, standard Huffman tables");

    let meta = Metadata {
        xres: 1.0,
        yres: 1.0,
        ..Metadata::default()
    };
    let input = EncodeInput {
        width: w as u32,
        height: h as u32,
        colour: InputColour::Rgb,
        pixels: &px,
        meta: &meta,
    };
    let mut opts = EncodeOptions {
        quality,
        optimize_coding: false,
        interlace: false,
        trellis_quant: false,
        overshoot_deringing: false,
        optimize_scans: false,
        quant_table: 0,
        subsample: Subsample::On,
        restart_interval: 0,
        keep: Keep {
            exif: false,
            xmp: false,
            icc: false,
        },
        jfif: Jfif::Omit,
    };
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let exec = Threads(workers);

    let (seq, seq_size) = median_ms(|| encode(&input, &opts, &Sequential).unwrap().len());
    let (par, par_size) = median_ms(|| encode(&input, &opts, &exec).unwrap().len());
    let ours = encode(&input, &opts, &exec).unwrap();
    assert_eq!(
        ours,
        encode(&input, &opts, &Sequential).unwrap(),
        "parallel bytes differ"
    );
    let (yard, yard_size) = median_ms(|| {
        let mut buf = Vec::new();
        let mut e = jpeg_encoder::Encoder::new(&mut buf, quality as u8);
        e.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_2_0);
        e.encode(&px, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        buf.len()
    });
    opts.optimize_coding = true;
    let (opt, opt_size) = median_ms(|| encode(&input, &opts, &exec).unwrap().len());
    println!("swath sequential      {seq:8.1} ms  {seq_size} B");
    println!(
        "swath parallel ({workers:2})  {par:8.1} ms  {par_size} B  ({:.2}x)",
        seq / par
    );
    println!("swath parallel optim. {opt:8.1} ms  {opt_size} B");
    println!("jpeg-encoder 0.6      {yard:8.1} ms  {yard_size} B");
    compare_with_vips(&px, w, h, quality, ours.len());
}

fn compare_with_vips(px: &[u8], w: usize, h: usize, quality: u32, ours: usize) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/enc_bench");
    std::fs::create_dir_all(&dir).unwrap();
    let (raw, v, out) = (dir.join("in.raw"), dir.join("in.v"), dir.join("vips.jpg"));
    std::fs::write(&raw, px).unwrap();
    let ok = |args: &[&str]| {
        Command::new("vips")
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    };
    let (ws, hs) = (w.to_string(), h.to_string());
    if !ok(&[
        "rawload",
        raw.to_str().unwrap(),
        v.to_str().unwrap(),
        &ws,
        &hs,
        "3",
    ]) {
        println!("SKIP: vips not available, no size comparison");
        return;
    }
    let target = format!("{}[Q={quality},keep=none]", out.to_str().unwrap());
    let (cli, _) = median_ms(|| {
        assert!(ok(&["copy", v.to_str().unwrap(), &target]));
        0
    });
    let theirs = std::fs::metadata(&out).unwrap().len();
    println!("vips copy in.v (CLI)  {cli:8.1} ms  {theirs} B  (wall, incl. process start)");
    println!("size swath/vips = {:.3}", ours as f64 / theirs as f64);
    let _ = std::fs::remove_file(&raw);
    let _ = std::fs::remove_file(&v);
}
