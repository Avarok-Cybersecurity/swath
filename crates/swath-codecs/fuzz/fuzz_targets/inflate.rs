//! Fuzzes the inflater: never panics; cutting the input into ranges and stopping at arbitrary
//! output positions never changes the result; and it agrees with zlib-rs (through flate2) on
//! which streams decode and to what.
#![no_main]
use std::io::Read;

use libfuzzer_sys::fuzz_target;
use swath_codecs::inflate::{zlib_decompress, Inflater, Progress};

const MAX: usize = 1 << 20;

fn chunked(z: &[u8], seed: u8) -> Option<Vec<u8>> {
    let step = usize::from(seed % 23) + 1;
    let ranges: Vec<_> = (0..z.len())
        .step_by(step)
        .map(|s| s..(s + step).min(z.len()))
        .collect();
    let mut inf = Inflater::new(z, &ranges).ok()?;
    let mut out = vec![0u8; MAX];
    let mut stop = 0;
    loop {
        stop += usize::from(seed) * 97 + 1;
        if let Progress::Done { adler, .. } = inf.run(&mut out, stop).ok()? {
            out.truncate(inf.position());
            return (simd_adler32::adler32(&out.as_slice()) == adler).then_some(out);
        }
    }
}

fuzz_target!(|input: &[u8]| {
    let Some((&seed, z)) = input.split_first() else {
        return;
    };
    let whole = zlib_decompress(z, MAX).ok();
    assert_eq!(chunked(z, seed), whole);
    let mut reference = Vec::new();
    let ok = flate2::read::ZlibDecoder::new(z)
        .take(MAX as u64 + 1)
        .read_to_end(&mut reference)
        .is_ok();
    if let Some(ours) = &whole {
        assert!(
            ok && &reference == ours,
            "zlib-rs disagrees with a stream we accept"
        );
    } else if ok && reference.len() <= MAX {
        panic!("zlib-rs accepts a stream we refuse");
    }
});
