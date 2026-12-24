//! Single-thread encoder timing and parity against the reference library, on the bench
//! fixtures. Ignored by default (needs the fixtures and the `vips` binary):
//!
//! ```sh
//! SWATH_ENC_FIXTURES=bench/fixtures SWATH_ENC_SCRATCH=target/<tag>/scratch \
//!   cargo test --release -p swath-jpeg --test enc_speed -- --ignored --nocapture
//! ```
//!
//! Per fixture: swath decodes the JPEG; those pixels go to swath's encoder (Q75, the
//! reference library's save defaults) and, as a PPM, to `vips jpegsave <ppm> <out> --Q 75`.
//! Both outputs are decoded by `jpeg-decoder`; the line reports the median encode ms, the
//! PSNR of swath's output against the reference library's, the size ratio and whether the
//! entropy-coded data is identical.
mod enc_support;

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use enc_support::{decode, input, options, psnr};
use swath_core::image::Metadata;
use swath_core::Sequential;
use swath_jpeg::enc::{encode, InputColour, Subsample};
use swath_jpeg::{DecodeOptions, FailOn};

const FIXTURES: [&str; 3] = ["car-5472", "phone-4032", "square-5664"];
const REPS: usize = 7;

/// The entropy-coded data after SOS (to EOI).
fn scan_data(jpeg: &[u8]) -> &[u8] {
    let mut i = 2;
    loop {
        let len = usize::from(u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]));
        if jpeg[i + 1] == 0xDA {
            return &jpeg[i + 2 + len..];
        }
        i += 2 + len;
    }
}

#[test]
#[ignore = "needs SWATH_ENC_FIXTURES, SWATH_ENC_SCRATCH and the vips binary"]
fn encode_time_and_parity_on_the_bench_fixtures() {
    let fixtures = PathBuf::from(std::env::var("SWATH_ENC_FIXTURES").expect("fixture dir"));
    let scratch = PathBuf::from(std::env::var("SWATH_ENC_SCRATCH").expect("scratch dir"));
    std::fs::create_dir_all(&scratch).unwrap();
    for id in FIXTURES {
        let src = std::fs::read(fixtures.join(format!("{id}.jpg"))).unwrap();
        let dopts = DecodeOptions {
            scale_denom: 1,
            pixel_limit: 1 << 28,
            fail_on: FailOn::None,
        };
        let img = swath_jpeg::decode(&src, &dopts, &Sequential).unwrap();
        let (w, h) = (img.width as usize, img.height as usize);
        let meta = Metadata::default();
        let inp = input(w, h, InputColour::Rgb, &img.pixels, &meta);
        let opts = options(75, Subsample::Auto);
        let mut ms = Vec::with_capacity(REPS);
        let mut ours = Vec::new();
        for _ in 0..REPS {
            let t = Instant::now();
            ours = encode(&inp, &opts, &Sequential).unwrap();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        ms.sort_by(f64::total_cmp);

        let ppm = scratch.join(format!("{id}.ppm"));
        let mut file = format!("P6\n{w} {h}\n255\n").into_bytes();
        file.extend_from_slice(&img.pixels);
        std::fs::write(&ppm, file).unwrap();
        let theirs_path = scratch.join(format!("{id}-vips.jpg"));
        let status = Command::new("vips")
            .args([
                "jpegsave",
                ppm.to_str().unwrap(),
                theirs_path.to_str().unwrap(),
            ])
            .args(["--Q", "75", "--keep", "none"])
            .status()
            .unwrap();
        assert!(status.success());
        let theirs = std::fs::read(&theirs_path).unwrap();
        std::fs::remove_file(&ppm).unwrap();
        std::fs::remove_file(&theirs_path).unwrap();

        let (a, b) = (decode(&ours).2, decode(&theirs).2);
        println!(
            "{{\"fixture\":\"{id}\",\"encodeMs\":{:.2},\"minMs\":{:.2},\"psnrVsVips\":{:.3},\"sizeRatio\":{:.5},\"scanIdentical\":{},\"psnrVsInput\":{:.3}}}",
            ms[REPS / 2],
            ms[0],
            psnr(&a, &b),
            ours.len() as f64 / theirs.len() as f64,
            scan_data(&ours) == scan_data(&theirs),
            psnr(&a, &img.pixels),
        );
    }
}

/// Encodes one fixture `SWATH_ENC_REPS` times and prints the epoch-ms window of the loop on
/// stderr (`{"window":[a,b]}`), for sampling profilers (bench/split-profile.mjs).
#[test]
#[ignore = "needs SWATH_ENC_FIXTURES, SWATH_ENC_ID and SWATH_ENC_REPS"]
fn encode_one_fixture_repeatedly_for_profiling() {
    let fixtures = PathBuf::from(std::env::var("SWATH_ENC_FIXTURES").expect("fixture dir"));
    let id = std::env::var("SWATH_ENC_ID").expect("fixture id");
    let reps: usize = std::env::var("SWATH_ENC_REPS")
        .expect("reps")
        .parse()
        .unwrap();
    let src = std::fs::read(fixtures.join(format!("{id}.jpg"))).unwrap();
    let dopts = DecodeOptions {
        scale_denom: 1,
        pixel_limit: 1 << 28,
        fail_on: FailOn::None,
    };
    let img = swath_jpeg::decode(&src, &dopts, &Sequential).unwrap();
    let meta = Metadata::default();
    let (w, h) = (img.width as usize, img.height as usize);
    let inp = input(w, h, InputColour::Rgb, &img.pixels, &meta);
    let opts = options(75, Subsample::Auto);
    let epoch = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            * 1e3
    };
    let start = epoch();
    for _ in 0..reps {
        std::hint::black_box(encode(&inp, &opts, &Sequential).unwrap());
    }
    eprintln!("{{\"window\":[{:.1},{:.1}]}}", start, epoch());
}
