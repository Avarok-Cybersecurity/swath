//! Any bytes: `read_header` and `decode` return or fail, never panic, and a decode that splits
//! the entropy-coded data (claimed workers, run in order) gives the same bytes as one that
//! does not. The first byte picks the scale and failure policy.
#![no_main]

use libfuzzer_sys::fuzz_target;
use swath_core::{Executor, Job, Sequential};
use swath_jpeg::{decode, read_header, DecodeOptions, FailOn};

/// Claims `n` workers but runs jobs in order, so the split paths run under the fuzzer.
struct Pretend(usize);

impl Executor for Pretend {
    fn workers(&self) -> usize {
        self.0
    }

    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        jobs.into_iter().for_each(|job| job());
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&sel, jpeg)) = data.split_first() else {
        return;
    };
    let fail_on = [
        FailOn::None,
        FailOn::Truncated,
        FailOn::Error,
        FailOn::Warning,
    ][(sel >> 2) as usize & 3];
    // A small limit keeps the fuzzer fast: it is about parsing, not allocation.
    let opts = DecodeOptions {
        scale_denom: 1 << (sel & 3),
        pixel_limit: 1 << 22,
        fail_on,
    };
    let _ = read_header(jpeg);
    let seq = decode(jpeg, &opts, &Sequential);
    let par = decode(jpeg, &opts, &Pretend(1 + (sel as usize >> 4)));
    match (seq, par) {
        (Ok(a), Ok(b)) => assert_eq!((a.pixels, a.truncated), (b.pixels, b.truncated)),
        (Err(a), Err(b)) => assert_eq!(a, b),
        (a, b) => panic!(
            "sequential {:?} vs parallel {:?}",
            a.map(|d| d.truncated),
            b.map(|d| d.truncated)
        ),
    }
});
