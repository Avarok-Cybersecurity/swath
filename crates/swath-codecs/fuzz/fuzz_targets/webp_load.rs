//! Fuzzes the WebP loader, including the scaled-size path.
#![no_main]
use libfuzzer_sys::fuzz_target;
use swath_codecs::{webp_load, WebploadOptions};

fuzz_target!(|data: &[u8]| {
    for scale in [1.0, 0.37] {
        // 16 Mpx keeps each run's memory bounded.
        let o = WebploadOptions { page: 0, n: 1, scale, max_pixels: 1 << 24 };
        let _ = webp_load(data, &o);
    }
});
