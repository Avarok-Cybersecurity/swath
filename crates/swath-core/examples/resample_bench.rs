//! Speed of swath's resampler against fast_image_resize (public API only), release build,
//! median of 5. Run: `cargo run --release -p swath-core --example resample_bench`.
//! The threaded executor here is example code: the library itself never spawns threads.
use std::time::Instant;

use fast_image_resize as fr;
use swath_core::resample::{reduce, resize, shrink, Kernel, Resize};
use swath_core::{Executor, Image, Interpretation, Job, Pixels, Sequential};

/// Runs each batch of jobs on scoped std threads.
struct Scoped(usize);

impl Executor for Scoped {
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

fn synthetic(w: u32, h: u32) -> Image {
    let mut v = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let n = x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503);
            v.extend([
                (x / 7 + y / 5) as u8,
                (n >> 13) as u8,
                ((x ^ y) & 255) as u8,
            ]);
        }
    }
    Image::new(w, h, 3, Interpretation::Srgb, Pixels::U8(v)).unwrap()
}

fn median_ms(mut f: impl FnMut()) -> f64 {
    let mut t: Vec<f64> = (0..5)
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    t[2]
}

fn fir(img: &Image, w: u32, h: u32, alg: fr::ResizeAlg, threads: usize) -> f64 {
    let Pixels::U8(px) = img.pixels() else {
        unreachable!()
    };
    let src =
        fr::images::Image::from_vec_u8(img.width(), img.height(), px.clone(), fr::PixelType::U8x3)
            .unwrap();
    let mut dst = fr::images::Image::new(w, h, fr::PixelType::U8x3);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    let opts = fr::ResizeOptions::new().resize_alg(alg);
    let mut r = fr::Resizer::new();
    pool.install(|| median_ms(|| r.resize(&src, &mut dst, &opts).unwrap()))
}

fn main() {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mt = Scoped(threads);
    println!("threads for the multi-threaded rows: {threads}");
    println!(
        "{:<44} {:>10} {:>10} {:>10} {:>10}",
        "case", "swath 1T", "swath MT", "fir 1T", "fir MT"
    );
    let photo = synthetic(5472, 3648);
    for scale in [0.25, 0.9] {
        let o = Resize {
            scale,
            vscale: scale,
            kernel: Kernel::Lanczos3,
            gap: 2.0,
            max_pixels: 1 << 28,
        };
        let out = resize(&photo, &o, &Sequential).unwrap();
        let st = median_ms(|| drop(resize(&photo, &o, &Sequential).unwrap()));
        let par = median_ms(|| drop(resize(&photo, &o, &mt).unwrap()));
        let lz = fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3);
        let (f1, fm) = (
            fir(&photo, out.width(), out.height(), lz, 1),
            fir(&photo, out.width(), out.height(), lz, threads),
        );
        println!(
            "{:<44} {st:>9.1}ms {par:>9.1}ms {f1:>9.1}ms {fm:>9.1}ms",
            format!("resize lanczos3 {scale} 5472x3648 RGB")
        );
    }
    let st = median_ms(|| drop(shrink(&photo, 2.0, 2.0, false, &Sequential).unwrap()));
    let par = median_ms(|| drop(shrink(&photo, 2.0, 2.0, false, &mt).unwrap()));
    println!(
        "{:<44} {st:>9.1}ms {par:>9.1}ms",
        "shrink 2 2 (box only) 5472x3648 RGB"
    );
    let o = Resize {
        scale: 0.25,
        vscale: 0.25,
        kernel: Kernel::Lanczos3,
        gap: 0.0,
        max_pixels: 1 << 28,
    };
    let st = median_ms(|| drop(resize(&photo, &o, &Sequential).unwrap()));
    let par = median_ms(|| drop(resize(&photo, &o, &mt).unwrap()));
    println!(
        "{:<44} {st:>9.1}ms {par:>9.1}ms",
        "resize lanczos3 0.25 gap 0 (no box)"
    );
    let big = synthetic(9800, 9800);
    let out = reduce(&big, 1.111, 1.111, Kernel::Linear, 0.0, &Sequential).unwrap();
    let st =
        median_ms(|| drop(reduce(&big, 1.111, 1.111, Kernel::Linear, 0.0, &Sequential).unwrap()));
    let par = median_ms(|| drop(reduce(&big, 1.111, 1.111, Kernel::Linear, 0.0, &mt).unwrap()));
    let bl = fr::ResizeAlg::Convolution(fr::FilterType::Bilinear);
    let (f1, fm) = (
        fir(&big, out.width(), out.height(), bl, 1),
        fir(&big, out.width(), out.height(), bl, threads),
    );
    println!(
        "{:<44} {st:>9.1}ms {par:>9.1}ms {f1:>9.1}ms {fm:>9.1}ms",
        "reduce 1.111 linear 9800x9800 RGB"
    );
}
