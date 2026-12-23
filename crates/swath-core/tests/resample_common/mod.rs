//! Shared helpers of the resample integration tests: synthetic inputs, a reverse-order
//! executor, and the black-box `vips` runner.
#![allow(dead_code)]
use std::path::PathBuf;
use std::process::Command;

use swath_core::{BandFormat, Executor, Image, Interpretation, Job, Pixels};

/// Runs jobs in reverse order: any dependence on job order shows up as a byte difference.
pub struct Reverse;

impl Executor for Reverse {
    fn workers(&self) -> usize {
        5
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        for job in jobs.into_iter().rev() {
            job();
        }
    }
}

/// Real threads, for the property tests.
pub struct Threads(pub usize);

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

/// `floor(128 + 100·sin(x/7 + k)·cos(y/5) + 0.5)` (the oracle "sin" generator).
pub fn sin_pattern(w: u32, h: u32, bands: u32) -> Image {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for k in 0..bands {
                let f = 128.0 + 100.0 * (x as f64 / 7.0 + k as f64).sin() * (y as f64 / 5.0).cos();
                v.push((f + 0.5).floor() as u8);
            }
        }
    }
    Image::new(w, h, bands, Interpretation::Srgb, Pixels::U8(v)).unwrap()
}

/// `(7x + 13y + 50k) mod 256` (the oracle "mod" generator).
pub fn mod_pattern(w: u32, h: u32, bands: u32) -> Image {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for k in 0..bands {
                v.push(((7 * x + 13 * y + 50 * k) % 256) as u8);
            }
        }
    }
    Image::new(w, h, bands, Interpretation::Srgb, Pixels::U8(v)).unwrap()
}

/// Every sample as f64.
pub fn samples(img: &Image) -> Vec<f64> {
    match img.pixels() {
        Pixels::U8(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::F32(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::F64(v) => v.clone(),
    }
}

/// Builds an image of `format` from f64 samples.
pub fn image_of(w: u32, h: u32, bands: u32, format: BandFormat, v: &[f64]) -> Image {
    let px = match format {
        BandFormat::Uchar => Pixels::U8(v.iter().map(|&x| x as u8).collect()),
        BandFormat::Ushort => Pixels::U16(v.iter().map(|&x| x as u16).collect()),
        BandFormat::Float => Pixels::F32(v.iter().map(|&x| x as f32).collect()),
        BandFormat::Double => Pixels::F64(v.to_vec()),
    };
    Image::new(w, h, bands, Interpretation::Multiband, px).unwrap()
}

fn format_name(f: BandFormat) -> &'static str {
    match f {
        BandFormat::Uchar => "uchar",
        BandFormat::Ushort => "ushort",
        BandFormat::Float => "float",
        BandFormat::Double => "double",
    }
}

fn raw_bytes(img: &Image) -> Vec<u8> {
    match img.pixels() {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) => v.iter().flat_map(|x| x.to_ne_bytes()).collect(),
        Pixels::F32(v) => v.iter().flat_map(|x| x.to_ne_bytes()).collect(),
        Pixels::F64(v) => v.iter().flat_map(|x| x.to_ne_bytes()).collect(),
    }
}

/// True when the black-box oracle binary is on PATH.
pub fn have_vips() -> bool {
    Command::new("vips")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn vips_ok(args: &[String]) -> Result<String, String> {
    let o = Command::new("vips")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}

fn header(path: &str, field: &str) -> String {
    let o = Command::new("vipsheader")
        .args(["-f", field, path])
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// Runs `vips <op> in.v out.v <args>` on `img` (loaded with `vips rawload`) and returns the
/// result in the same format. `tag` keeps concurrent tests apart.
pub fn vips(img: &Image, op: &str, args: &[&str], tag: &str) -> Result<Image, String> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("resample-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
    std::fs::write(p("in.raw"), raw_bytes(img)).unwrap();
    let dims = [img.width(), img.height(), img.bands()].map(|d| d.to_string());
    let mut load = vec!["rawload".into(), p("in.raw"), p("in.v")];
    load.extend(dims.iter().cloned());
    load.extend(["--format".into(), format_name(img.format()).into()]);
    load.extend(["--interpretation".into(), "multiband".into()]);
    vips_ok(&load)?;
    let mut run = vec![op.to_string(), p("in.v"), p("out.v")];
    run.extend(args.iter().map(|a| a.to_string()));
    vips_ok(&run)?;
    vips_ok(&["rawsave".into(), p("out.v"), p("out.raw")])?;
    let out = p("out.v");
    let num = |f: &str| header(&out, f).parse::<u32>().unwrap();
    let (w, h, b) = (num("width"), num("height"), num("bands"));
    let bytes = std::fs::read(p("out.raw")).unwrap();
    let px = match img.format() {
        BandFormat::Uchar => Pixels::U8(bytes),
        BandFormat::Ushort => Pixels::U16(
            bytes
                .chunks_exact(2)
                .map(|c| u16::from_ne_bytes([c[0], c[1]]))
                .collect(),
        ),
        BandFormat::Float => Pixels::F32(
            bytes
                .chunks_exact(4)
                .map(|c| f32::from_ne_bytes(c.try_into().unwrap()))
                .collect(),
        ),
        BandFormat::Double => Pixels::F64(
            bytes
                .chunks_exact(8)
                .map(|c| f64::from_ne_bytes(c.try_into().unwrap()))
                .collect(),
        ),
    };
    Image::new(w, h, b, img.interpretation, px).map_err(|e| e.to_string())
}

/// (exact, within ±tol, total) sample counts of `a` against `b`; panics on a size mismatch.
pub fn compare(a: &Image, b: &Image, tol: f64) -> (usize, usize, usize) {
    assert_eq!(
        (a.width(), a.height(), a.bands()),
        (b.width(), b.height(), b.bands()),
        "size"
    );
    let (x, y) = (samples(a), samples(b));
    let exact = x.iter().zip(&y).filter(|(p, q)| p == q).count();
    let close = x
        .iter()
        .zip(&y)
        .filter(|(p, q)| (*p - *q).abs() <= tol)
        .count();
    (exact, close, x.len())
}

pub mod differential;
pub mod oracle;
pub mod tables;
