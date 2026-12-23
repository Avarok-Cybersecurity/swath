//! Shared helpers of the ops/colour tests: oracle loading, image building, executors.
#![allow(dead_code)]
use std::sync::Mutex;

use serde_json::Value;
use swath_core::{Executor, Image, Interpretation, Job, Pixels};

/// The cases of `docs/spec/oracle/<file>`.
pub fn oracle(file: &str) -> Vec<Value> {
    let path = format!(
        "{}/../../docs/spec/oracle/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str::<Value>(&text)
        .expect("oracle json")
        .as_array()
        .expect("array")
        .clone()
}

/// CLI nickname (or oracle output spelling) → interpretation.
pub fn interp(s: &str) -> Interpretation {
    use Interpretation as I;
    match s.to_ascii_lowercase().as_str() {
        "b-w" | "b_w" => I::BW,
        "srgb" => I::Srgb,
        "scrgb" => I::Scrgb,
        "lab" => I::Lab,
        "labs" => I::Labs,
        "lch" => I::Lch,
        "xyz" => I::Xyz,
        "cmyk" => I::Cmyk,
        "hsv" => I::Hsv,
        "rgb16" => I::Rgb16,
        "grey16" => I::Grey16,
        "multiband" => I::Multiband,
        "rgb" => I::Rgb,
        "matrix" => I::Matrix,
        other => panic!("unknown interpretation {other}"),
    }
}

/// Interpretation → CLI nickname.
pub fn nickname(i: Interpretation) -> &'static str {
    use Interpretation as I;
    match i {
        I::BW => "b-w",
        I::Srgb => "srgb",
        I::Scrgb => "scrgb",
        I::Lab => "lab",
        I::Labs => "labs",
        I::Lch => "lch",
        I::Xyz => "xyz",
        I::Cmyk => "cmyk",
        I::Hsv => "hsv",
        I::Rgb16 => "rgb16",
        I::Grey16 => "grey16",
        I::Multiband => "multiband",
        I::Rgb => "rgb",
        I::Matrix => "matrix",
    }
}

/// `[row][column][band]` → (width, height, bands, samples).
pub fn flat(a: &Value) -> (u32, u32, u32, Vec<f64>) {
    let rows = a.as_array().expect("rows");
    let cols = rows[0].as_array().expect("cols");
    let bands = cols[0].as_array().expect("bands").len();
    let mut v = Vec::new();
    for r in rows {
        for c in r.as_array().unwrap() {
            for s in c.as_array().unwrap() {
                v.push(s.as_f64().unwrap());
            }
        }
    }
    (cols.len() as u32, rows.len() as u32, bands as u32, v)
}

/// Builds the oracle input image, or `None` for formats swath does not store.
pub fn input_image(input: &Value) -> Option<Image> {
    let (w, h, b, v) = flat(&input["array_hwc"]);
    let px = pixels(input["format"].as_str()?, &v)?;
    Some(Image::new(w, h, b, interp(input["interpretation"].as_str()?), px).expect("image"))
}

/// Samples in a format, or `None` for char/short/int.
pub fn pixels(format: &str, v: &[f64]) -> Option<Pixels> {
    Some(match format {
        "uchar" => Pixels::U8(v.iter().map(|&x| x as u8).collect()),
        "ushort" => Pixels::U16(v.iter().map(|&x| x as u16).collect()),
        "float" => Pixels::F32(v.iter().map(|&x| x as f32).collect()),
        "double" => Pixels::F64(v.to_vec()),
        _ => return None,
    })
}

/// Every sample as `f64`.
pub fn samples(img: &Image) -> Vec<f64> {
    match img.pixels() {
        Pixels::U8(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::U16(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::F32(v) => v.iter().map(|&x| x as f64).collect(),
        Pixels::F64(v) => v.clone(),
    }
}

/// The oracle's name of a band format.
pub fn format_name(img: &Image) -> &'static str {
    match img.pixels() {
        Pixels::U8(_) => "uchar",
        Pixels::U16(_) => "ushort",
        Pixels::F32(_) => "float",
        Pixels::F64(_) => "double",
    }
}

/// Runs jobs last to first, claiming many workers: a different split and order from
/// `Sequential`, so equal results show the split does not matter.
pub struct Reverse;

impl Executor for Reverse {
    fn workers(&self) -> usize {
        7
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        for job in jobs.into_iter().rev() {
            job();
        }
    }
}

/// Runs jobs on scoped threads.
pub struct Threads(pub usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        let queue = Mutex::new(jobs);
        std::thread::scope(|s| {
            for _ in 0..self.0 {
                s.spawn(|| loop {
                    let job = queue.lock().unwrap().pop();
                    match job {
                        Some(j) => j(),
                        None => break,
                    }
                });
            }
        });
    }
}

/// A deterministic pseudo-random byte stream (xorshift), for test images.
pub fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut s = seed.max(1);
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

pub mod dispatch;
pub mod random;
pub mod vips;
