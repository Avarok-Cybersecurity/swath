//! Fuzzes the PNG loader at both ends of the `fail_on` range, plus sniffing.
#![no_main]
use libfuzzer_sys::fuzz_target;
use swath_codecs::{png_load, sniff, FailOn, PngloadOptions};

fuzz_target!(|data: &[u8]| {
    let _ = sniff(data);
    for fail_on in [FailOn::None, FailOn::Warning] {
        // 16 Mpx and 16 MiB of metadata keep each run's memory bounded.
        let o = PngloadOptions { fail_on, max_pixels: 1 << 24, max_metadata_bytes: 16 << 20 };
        let _ = png_load(data, &o);
    }
});
