//! Timings of the filters (release, median of 5):
//! `cargo run --release -p swath-core --example ops_bench -- <threads>`.
//!
//! gaussblur σ 2 and sharpen (defaults) on a 5472×3648 RGB uchar image, and the vips-bench
//! 3×3 integer convolution (centre 16, neighbours −1, scale 8) on 8820×8820 RGB uchar; each
//! single-threaded and on a `std::thread::scope` executor with `<threads>` workers.
use std::sync::Mutex;
use std::time::Instant;

use swath_core::ops::{conv, gaussblur, sharpen, Mask, Precision, Sharpen};
use swath_core::{Executor, Image, Interpretation, Job, Pixels, Sequential};

/// One timed workload, run on the executor it is given.
type Bench<'a> = Box<dyn Fn(&dyn Executor) + 'a>;

/// Runs jobs on scoped threads pulling from a shared queue.
struct Threads(usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        let queue = Mutex::new(jobs);
        std::thread::scope(|s| {
            for _ in 0..self.0 {
                s.spawn(|| {
                    while let Some(job) = {
                        let j = queue.lock().unwrap().pop();
                        j
                    } {
                        job()
                    }
                });
            }
        });
    }
}

/// A photo-like test image: smooth gradients plus mild noise and some hard edges.
fn photo(w: u32, h: u32) -> Image {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut v = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let n = (s >> 60) as u32;
            let edge = if (x / 97 + y / 61) % 2 == 0 { 40 } else { 0 };
            v.push(((x * 255 / w + n + edge) % 256) as u8);
            v.push(((y * 255 / h + n) % 256) as u8);
            v.push((((x + y) * 128 / (w + h) + n + edge) % 256) as u8);
        }
    }
    Image::new(w, h, 3, Interpretation::Srgb, Pixels::U8(v)).unwrap()
}

fn median_ms(mut f: impl FnMut()) -> f64 {
    let mut t: Vec<f64> = (0..5)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[2]
}

fn main() {
    let threads: usize = std::env::args()
        .nth(1)
        .expect("usage: ops_bench <threads>")
        .parse()
        .expect("thread count");
    let pool = Threads(threads);
    bench_photo(threads, &pool);
    let big = photo(8820, 8820);
    let mask = Mask::new(
        3,
        3,
        8.0,
        0.0,
        vec![-1., -1., -1., -1., 16., -1., -1., -1., -1.],
    )
    .unwrap();
    let one = median_ms(|| drop(conv(&big, &mask, Precision::Integer, &Sequential).unwrap()));
    let many = median_ms(|| drop(conv(&big, &mask, Precision::Integer, &pool).unwrap()));
    println!(
        "conv 3×3 integer, 8820×8820 RGB: {one:.1} ms single, {many:.1} ms on {threads} threads"
    );
}

fn bench_photo(threads: usize, pool: &Threads) {
    let img = photo(5472, 3648);
    let p = Sharpen {
        sigma: 0.5,
        x1: 2.0,
        y2: 10.0,
        y3: 20.0,
        m1: 0.0,
        m2: 3.0,
    };
    let rows: [(&str, Bench); 2] = [
        (
            "gaussblur σ2, 5472×3648 RGB",
            Box::new(|e: &dyn Executor| {
                drop(gaussblur(&img, 2.0, 0.2, Precision::Integer, e).unwrap())
            }),
        ),
        (
            "sharpen defaults, 5472×3648 RGB",
            Box::new(|e: &dyn Executor| drop(sharpen(&img, &p, e).unwrap())),
        ),
    ];
    for (name, f) in &rows {
        let one = median_ms(|| f(&Sequential));
        let many = median_ms(|| f(pool));
        println!("{name}: {one:.1} ms single, {many:.1} ms on {threads} threads");
    }
}
