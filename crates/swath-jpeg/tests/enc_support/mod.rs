//! Shared helpers of the encoder tests: images, options, executors, decoding, PSNR.
#![allow(dead_code)]

use swath_core::image::Metadata;
use swath_core::{Executor, Job, Sequential};
use swath_jpeg::enc::{encode, EncodeInput, EncodeOptions, InputColour, Jfif, Keep, Subsample};

/// Runs every job on its own scoped thread and reports `n` workers.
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

/// Reports `n` workers but runs jobs in reverse order on the calling thread, so that any
/// dependence on execution order would show.
pub struct Reversed(pub usize);

impl Executor for Reversed {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        for job in jobs.into_iter().rev() {
            job();
        }
    }
}

/// The reference library's save defaults, without metadata and without JFIF.
pub fn options(quality: u32, subsample: Subsample) -> EncodeOptions {
    EncodeOptions {
        quality,
        optimize_coding: false,
        interlace: false,
        trellis_quant: false,
        overshoot_deringing: false,
        optimize_scans: false,
        quant_table: 0,
        subsample,
        restart_interval: 0,
        keep: Keep {
            exif: false,
            xmp: false,
            icc: false,
        },
        jfif: Jfif::Omit,
    }
}

/// Metadata at 72 dpi with nothing embedded. 72 dpi is an arbitrary test choice.
pub fn meta_72dpi() -> Metadata {
    Metadata {
        xres: 72.0 / 25.4,
        yres: 72.0 / 25.4,
        ..Metadata::default()
    }
}

/// A smooth photographic-like test image: gradients of at most 2 levels per pixel, a disc
/// (a luma step), mild noise.
pub fn photo(width: usize, height: usize, bands: usize, seed: u32) -> Vec<u8> {
    let mut s = seed | 1;
    let mut out = Vec::with_capacity(width * height * bands);
    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - width as f32 / 2.0;
            let dy = y as f32 - height as f32 / 2.0;
            let disc = if dx * dx + dy * dy < (width.min(height) as f32 / 3.0).powi(2) {
                60.0
            } else {
                0.0
            };
            for b in 0..bands {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let noise = (s % 9) as f32 - 4.0;
                let base = match b {
                    0 => 255.0 * x as f32 / width.max(128) as f32,
                    1 => 255.0 * y as f32 / height.max(128) as f32,
                    _ => 128.0 + 100.0 * ((x + y) as f32 * 0.05).sin(),
                };
                out.push((base * 0.7 + disc + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

/// Pure noise: worst case for the entropy coder (many 0xFF bytes, long codes).
pub fn noise(len: usize, seed: u32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s >> 7) as u8
        })
        .collect()
}

/// Builds an input view.
pub fn input<'a>(
    w: usize,
    h: usize,
    colour: InputColour,
    px: &'a [u8],
    meta: &'a Metadata,
) -> EncodeInput<'a> {
    EncodeInput {
        width: w as u32,
        height: h as u32,
        colour,
        pixels: px,
        meta,
    }
}

/// Decodes with the `jpeg-decoder` crate: (width, height, samples).
pub fn decode(jpeg: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut d = jpeg_decoder::Decoder::new(jpeg);
    let px = d.decode().expect("jpeg-decoder accepts the file");
    let info = d.info().expect("info");
    (info.width as usize, info.height as usize, px)
}

/// Peak signal-to-noise ratio in dB of two equally long 8-bit sample buffers.
pub fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mse: f64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (x as f64 - y as f64).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    if mse == 0.0 {
        return f64::INFINITY;
    }
    10.0 * (255.0f64 * 255.0 / mse).log10()
}

/// The marker segments before SOS: (marker code, payload).
pub fn segments(jpeg: &[u8]) -> Vec<(u8, Vec<u8>)> {
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    let mut out = Vec::new();
    let mut i = 2;
    loop {
        assert_eq!(jpeg[i], 0xFF);
        let code = jpeg[i + 1];
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        out.push((code, jpeg[i + 4..i + 2 + len].to_vec()));
        i += 2 + len;
        if code == 0xDA {
            return out;
        }
    }
}

/// An RGB photo-like test image, encoded with `opts` and `meta`.
pub fn rgb(w: usize, h: usize, opts: &EncodeOptions, meta: &Metadata) -> Vec<u8> {
    let px = photo(w, h, 3, 3);
    encode(&input(w, h, InputColour::Rgb, &px, meta), opts, &Sequential).unwrap()
}

/// The payload of the SOF0 segment.
pub fn sof0(jpeg: &[u8]) -> Vec<u8> {
    segments(jpeg)
        .into_iter()
        .find(|s| s.0 == 0xC0)
        .expect("SOF0")
        .1
}
