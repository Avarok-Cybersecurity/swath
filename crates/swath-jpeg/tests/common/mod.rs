//! Shared test plumbing: executors, synthetic images, the `vips` black-box oracle, PSNR.
#![allow(dead_code)]

pub mod threads;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use swath_jpeg::{DecodeOptions, FailOn};

/// Options for a full-size, lenient decode. The pixel limit is far above anything the tests
/// build (rationale: tests exercise decoding, not the limit, which has its own test).
pub fn opts(scale_denom: u8) -> DecodeOptions {
    DecodeOptions {
        scale_denom,
        pixel_limit: 1 << 32,
        fail_on: FailOn::None,
    }
}

/// True when the `vips` CLI is on PATH; prints a notice otherwise.
pub fn have_vips() -> bool {
    let ok = Command::new("vips")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("NOTICE: `vips` not on PATH; skipping differential test");
    }
    ok
}

/// A fresh scratch path under the test target directory.
pub fn scratch(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("swath-jpeg-dec");
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let n = N.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("{}-{}-{name}", std::process::id(), n))
}

/// Deterministic xorshift.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// A photograph-like test image: gradients, a few hard edges and noise.
pub fn synthetic(w: usize, h: usize, bands: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng(seed | 1);
    let (cx, cy) = (
        (rng.next() % w as u64) as f64,
        (rng.next() % h as u64) as f64,
    );
    let mut out = Vec::with_capacity(w * h * bands);
    for y in 0..h {
        for x in 0..w {
            for b in 0..bands {
                let g = (x * (b + 1) * 255 / w.max(1) + y * 255 / h.max(1)) as f64 / 2.0;
                let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                let ring = if (d as usize / 9 + b) % 3 == 0 {
                    60.0
                } else {
                    0.0
                };
                let noise = (rng.next() % 24) as f64;
                out.push((g + ring + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

/// Runs `vips` with `args`, panicking with its stderr on failure.
pub fn vips(args: &[&str]) {
    let o = Command::new("vips").args(args).output().expect("run vips");
    assert!(
        o.status.success(),
        "vips {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// Encodes raw interleaved pixels with `vips` (PNM in, JPEG out with `save_opts`, e.g.
/// `"Q=75,subsample_mode=on"`). 4 bands are loaded raw (multiband), which libvips saves as CMYK.
pub fn vips_jpeg(px: &[u8], w: usize, h: usize, bands: usize, save_opts: &str) -> Vec<u8> {
    let src = scratch("in");
    let jpg = scratch("out.jpg");
    let src = if bands == 4 {
        let p = src.with_extension("raw");
        std::fs::write(&p, px).expect("write raw");
        let v = src.with_extension("v");
        vips(&[
            "rawload",
            p.to_str().unwrap(),
            v.to_str().unwrap(),
            &w.to_string(),
            &h.to_string(),
            "4",
        ]);
        v
    } else {
        let p = src.with_extension(if bands == 1 { "pgm" } else { "ppm" });
        let magic = if bands == 1 { "P5" } else { "P6" };
        let mut data = format!("{magic}\n{w} {h}\n255\n").into_bytes();
        data.extend_from_slice(px);
        std::fs::write(&p, data).expect("write pnm");
        p
    };
    let target = format!("{}[{save_opts}]", jpg.display());
    vips(&["copy", src.to_str().unwrap(), &target]);
    std::fs::read(&jpg).expect("read jpeg")
}

/// True when libjpeg-turbo's `cjpeg` CLI is on PATH (used as a black-box encoder for sampling
/// factors and colour models `vips` cannot write); prints a notice otherwise.
pub fn have_cjpeg() -> bool {
    let ok = Command::new("cjpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("NOTICE: `cjpeg` not on PATH; skipping its differential cases");
    }
    ok
}

/// Encodes 3-band pixels with `cjpeg ARGS` (PPM in).
pub fn cjpeg(px: &[u8], w: usize, h: usize, args: &[&str]) -> Vec<u8> {
    let src = scratch("in.ppm");
    let mut data = format!("P6\n{w} {h}\n255\n").into_bytes();
    data.extend_from_slice(px);
    std::fs::write(&src, data).expect("write ppm");
    let o = Command::new("cjpeg")
        .args(args)
        .arg(&src)
        .output()
        .expect("run cjpeg");
    assert!(
        o.status.success(),
        "cjpeg {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}

/// Decodes `jpeg` with `vips jpegload … --shrink s` and returns the raw samples (rawsave).
pub fn vips_decode(jpeg: &[u8], shrink: u8) -> Vec<u8> {
    let src = scratch("ref.jpg");
    std::fs::write(&src, jpeg).expect("write jpeg");
    let out = scratch("ref.raw");
    vips(&[
        "jpegload",
        src.to_str().unwrap(),
        out.to_str().unwrap(),
        "--shrink",
        &shrink.to_string(),
    ]);
    std::fs::read(&out).expect("read raw")
}

/// Peak signal-to-noise ratio in dB (infinite when identical).
pub fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len(), "sample counts differ");
    let se: f64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (x as f64 - y as f64).powi(2))
        .sum();
    if se == 0.0 {
        return f64::INFINITY;
    }
    10.0 * (255.0f64 * 255.0 / (se / a.len() as f64)).log10()
}

/// The benchmark photographs, when present (`node bench/fetch-fixtures.mjs`).
pub fn fixtures() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/fixtures");
    ["car-5472", "square-5664", "phone-4032"]
        .iter()
        .filter_map(|n| {
            std::fs::read(dir.join(format!("{n}.jpg")))
                .ok()
                .map(|d| (n.to_string(), d))
        })
        .collect()
}
