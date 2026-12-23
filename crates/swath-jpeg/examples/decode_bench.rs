//! Decode timings on the benchmark photographs: swath sequential, swath on threads, swath at
//! 1/8 scale, and the `zune-jpeg` and `jpeg-decoder` crates as yardsticks (public API only).
//! Median of 5 after one warm-up run.
//!
//! `CARGO_BUILD_JOBS=4 cargo run --release -p swath-jpeg --example decode_bench [threads]`
#[allow(dead_code)] // shared with the tests; the benchmark uses only `Threads`
#[path = "../tests/common/threads.rs"]
mod threads;

use std::path::Path;
use std::time::Instant;

use swath_core::Sequential;
use swath_jpeg::{decode, DecodeOptions, FailOn};
use threads::Threads;

fn median_ms(mut f: impl FnMut() -> usize) -> (f64, usize) {
    let check = f();
    let mut times: Vec<f64> = (0..5)
        .map(|_| {
            let t = Instant::now();
            assert_eq!(f(), check);
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[2], check)
}

fn main() {
    let workers: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    let threads = Threads(workers);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/fixtures");
    println!("threads = {workers}");
    println!("| image | swath seq | swath par | swath 1/8 par | swath 1/8 seq | zune-jpeg | jpeg-decoder | jpeg-decoder 1/8 |");
    println!("|---|---|---|---|---|---|---|---|");
    for name in ["car-5472", "square-5664", "phone-4032"] {
        let Ok(data) = std::fs::read(dir.join(format!("{name}.jpg"))) else {
            println!("| {name} | missing (node bench/fetch-fixtures.mjs) |");
            continue;
        };
        let opts = |s: u8| DecodeOptions {
            scale_denom: s,
            pixel_limit: 1 << 32,
            fail_on: FailOn::None,
        };
        let ours = |s: u8, par: bool| {
            let d = if par {
                decode(&data, &opts(s), &threads)
            } else {
                decode(&data, &opts(s), &Sequential)
            };
            d.expect("decode").pixels.len()
        };
        let (seq, _) = median_ms(|| ours(1, false));
        let (par, _) = median_ms(|| ours(1, true));
        let (s8, _) = median_ms(|| ours(8, true));
        let (s8seq, _) = median_ms(|| ours(8, false));
        let (zune, _) = median_ms(|| {
            let mut d = zune_jpeg::JpegDecoder::new(zune_core::bytestream::ZCursor::new(&data[..]));
            d.decode().expect("zune").len()
        });
        let (jd, _) = median_ms(|| {
            jpeg_decoder::Decoder::new(&data[..])
                .decode()
                .expect("jpeg-decoder")
                .len()
        });
        let (jd8, _) = median_ms(|| {
            let mut d = jpeg_decoder::Decoder::new(&data[..]);
            d.read_info().expect("info");
            let info = d.info().expect("info");
            d.scale(info.width / 8, info.height / 8).expect("scale");
            d.decode().expect("jpeg-decoder").len()
        });
        println!(
            "| {name} | {seq:.1} ms | {par:.1} ms | {s8:.1} ms | {s8seq:.1} ms | {zune:.1} ms | {jd:.1} ms | {jd8:.1} ms |"
        );
    }
}
