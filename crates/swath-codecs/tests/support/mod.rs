//! Shared helpers of the codec tests: executors, option sets, synthetic images, a hand-rolled
//! PNG writer (for files the encoder under test would never produce) and the `vips` oracle.
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

use swath_codecs::{
    FailOn, Keep, PngBitDepth, PngFilter, PngloadOptions, PngsaveOptions, WebpPreset,
    WebploadOptions, WebpsaveOptions,
};
use swath_core::{Executor, Image, Interpretation, Job, Pixels};

pub mod vips_io;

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

/// Reports `n` workers but runs jobs in reverse order, so order dependence would show.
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

pub const KEEP_ALL: Keep = Keep {
    exif: true,
    xmp: true,
    icc: true,
};
pub const KEEP_NONE: Keep = Keep {
    exif: false,
    xmp: false,
    icc: false,
};

/// Test default: the reference library's loader defaults (fail_on none) with a 100 Mpx limit
/// and 64 MiB of metadata, generous for every test file.
pub fn png_load_opts(fail_on: FailOn) -> PngloadOptions {
    PngloadOptions {
        fail_on,
        max_pixels: 100_000_000,
        max_metadata_bytes: 64 << 20,
    }
}

/// Test default: the reference library's `pngsave` defaults with the depth taken from the image
/// (plain `pngsave`, not the crate's `_with_opts`, which forces 8) and no profile.
pub fn png_save_opts() -> PngsaveOptions {
    PngsaveOptions {
        compression: 6,
        interlace: false,
        filter: PngFilter::None,
        palette: false,
        q: 100,
        dither: 1.0,
        bitdepth: PngBitDepth::FromImage,
        effort: 7,
        keep: KEEP_ALL,
        profile: None,
    }
}

/// Test default: the reference library's `webpload` defaults with a 100 Mpx limit.
pub fn webp_load_opts() -> WebploadOptions {
    WebploadOptions {
        page: 0,
        n: 1,
        scale: 1.0,
        max_pixels: 100_000_000,
    }
}

/// Test default: the reference library's `webpsave` defaults, with `lossless` chosen per test.
pub fn webp_save_opts(lossless: bool) -> WebpsaveOptions {
    WebpsaveOptions {
        q: 75,
        lossless,
        near_lossless: false,
        exact: false,
        preset: WebpPreset::Default,
        smart_subsample: false,
        smart_deblock: false,
        alpha_q: 100,
        min_size: false,
        mixed: false,
        effort: 4,
        target_size: 0,
        passes: 1,
        keep: KEEP_ALL,
        profile: None,
    }
}

/// A deterministic pseudo-random sequence (xorshift), so tests need no RNG dependency.
pub fn noise(n: usize, seed: u32) -> impl Iterator<Item = u32> {
    let mut x = seed.wrapping_mul(2_654_435_761).max(1);
    (0..n).map(move |_| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    })
}

/// A gradient-plus-noise image, compressible but not trivially so.
pub fn image_u8(w: u32, h: u32, bands: u32, interp: Interpretation, seed: u32) -> Image {
    let n = (w * h * bands) as usize;
    let px: Vec<u8> = noise(n, seed)
        .enumerate()
        .map(|(i, r)| ((i / bands as usize) as u32 % w * 3 + (r & 15)) as u8)
        .collect();
    Image::new(w, h, bands, interp, Pixels::U8(px)).unwrap()
}

pub fn image_u16(w: u32, h: u32, bands: u32, interp: Interpretation, seed: u32) -> Image {
    let n = (w * h * bands) as usize;
    let px: Vec<u16> = noise(n, seed).map(|r| r as u16).collect();
    Image::new(w, h, bands, interp, Pixels::U16(px)).unwrap()
}

/// One PNG chunk: length, type, data, CRC-32 (ISO 3309, as the PNG spec defines it).
pub fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend(crc32(&body).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

pub fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

/// A non-interlaced PNG from packed rows (filter type 0 is prepended to each), with `pre`
/// chunks before IDAT and `post` chunks after it.
pub fn png(
    w: u32,
    h: u32,
    depth: u8,
    colour: u8,
    rows: &[Vec<u8>],
    pre: &[u8],
    post: &[u8],
) -> Vec<u8> {
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([depth, colour, 0, 0, 0]);
    let raw: Vec<u8> = rows
        .iter()
        .flat_map(|r| std::iter::once(0).chain(r.iter().copied()))
        .collect();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend_from_slice(pre);
    out.extend(chunk(b"IDAT", &zlib(&raw)));
    out.extend_from_slice(post);
    out.extend(chunk(b"IEND", &[]));
    out
}

/// The chunks of a PNG file as (type, data).
pub fn chunks(file: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = Vec::new();
    let mut i = 8;
    while i + 8 <= file.len() {
        let len = u32::from_be_bytes(file[i..i + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = file[i + 4..i + 8].try_into().unwrap();
        out.push((kind, file[i + 8..i + 8 + len].to_vec()));
        i += 12 + len;
    }
    out
}

/// A scratch directory for oracle files under the target dir.
pub fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("swath-codecs")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// True when the `vips` oracle is on PATH; prints a notice otherwise.
pub fn vips_available() -> bool {
    let ok = Command::new("vips")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("notice: `vips` not on PATH; differential test skipped");
    }
    ok
}

/// Runs `vips` (or `vipsheader`) with `args`, panicking with its stderr on failure.
pub fn run(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
