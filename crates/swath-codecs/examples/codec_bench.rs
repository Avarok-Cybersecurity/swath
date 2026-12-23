//! Release timings (median of 5) of PNG and WebP encode/decode on a decoded JPEG fixture.
//! `cargo run --release -p swath-codecs --example codec_bench -- bench/fixtures/car-5472.jpg`
use std::time::Instant;

use swath_codecs::*;
use swath_core::{Executor, Image, Interpretation, Job, Pixels, Sequential};

struct Threads(usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        std::thread::scope(|s| jobs.into_iter().for_each(|j| drop(s.spawn(j))));
    }
}

fn median(mut f: impl FnMut()) -> f64 {
    let mut t: Vec<f64> = (0..5)
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64()
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[2]
}

fn main() {
    let path = std::env::args().nth(1).expect("path to a JPEG");
    let mut dec = jpeg_decoder::Decoder::new(std::fs::File::open(path).unwrap());
    let px = dec.decode().unwrap();
    let info = dec.info().unwrap();
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    let img = Image::new(w, h, 3, Interpretation::Srgb, Pixels::U8(px)).unwrap();
    let keep = Keep {
        exif: true,
        xmp: true,
        icc: true,
    };
    let po = PngsaveOptions {
        compression: 6,
        interlace: false,
        filter: PngFilter::None,
        palette: false,
        q: 100,
        dither: 1.0,
        bitdepth: PngBitDepth::FromImage,
        effort: 7,
        keep,
        profile: None,
    };
    let lo = PngloadOptions {
        fail_on: FailOn::None,
        max_pixels: 1 << 28,
        max_metadata_bytes: 1 << 26,
    };
    let threads = Threads(std::thread::available_parallelism().map_or(1, |n| n.get()));
    println!("{w}x{h} RGB, {} worker threads", threads.0);
    for (name, exec) in [
        ("sequential", &Sequential as &dyn Executor),
        ("threads", &threads),
    ] {
        let mut file = Vec::new();
        let enc = median(|| file = png_save(&img, &po, exec).unwrap());
        println!(
            "png encode c6 filter none ({name}): {enc:.3} s, {} bytes",
            file.len()
        );
        let mut pa = po.clone();
        pa.filter = PngFilter::All;
        let mut fa = Vec::new();
        let enc = median(|| fa = png_save(&img, &pa, exec).unwrap());
        println!(
            "png encode c6 filter all  ({name}): {enc:.3} s, {} bytes",
            fa.len()
        );
        if name == "sequential" {
            let dec = median(|| drop(png_load(&file, &lo).unwrap()));
            println!("png decode: {dec:.3} s");
        }
    }
    let wo = WebpsaveOptions {
        q: 75,
        lossless: true,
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
        keep,
        profile: None,
    };
    let wl = WebploadOptions {
        page: 0,
        n: 1,
        scale: 1.0,
        max_pixels: 1 << 28,
    };
    for lossless in [true, false] {
        let mut o = wo.clone();
        o.lossless = lossless;
        let mut file = Vec::new();
        let enc = median(|| file = webp_save(&img, &o, &Sequential).unwrap());
        let dec = median(|| drop(webp_load(&file, &wl).unwrap()));
        println!(
            "webp lossless={lossless} q75: encode {enc:.3} s, decode {dec:.3} s, {} bytes",
            file.len()
        );
    }
}
