//! Parallel entropy decoding is bit-identical to sequential decoding: on random synthetic
//! JPEGs encoded by `vips` (sizes, Q, subsampling, restart intervals), on the fixtures, and on
//! damaged files. `Pretend(n)` drives the split paths in order; `Threads(n)` on real threads.
mod common;

use common::threads::{Pretend, Threads};
use common::*;
use proptest::prelude::*;
use swath_core::{Executor, Sequential};
use swath_jpeg::{decode, Decoded};

fn all_equal(jpeg: &[u8], scale: u8) -> (Decoded, u32) {
    let seq = decode(jpeg, &opts(scale), &Sequential).expect("sequential decode");
    let mut split = 0;
    let execs: [&dyn Executor; 5] = [
        &Pretend(2),
        &Pretend(3),
        &Pretend(7),
        &Pretend(16),
        &Threads(8),
    ];
    for (i, e) in execs.iter().enumerate() {
        let par = decode(jpeg, &opts(scale), *e).expect("parallel decode");
        assert_eq!(par.pixels, seq.pixels, "executor {i} differs");
        assert_eq!(
            par.truncated, seq.truncated,
            "executor {i} truncation differs"
        );
        split = split.max(par.parallel_scans);
    }
    (seq, split)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn random_vips_jpegs_decode_identically(
        w in 64usize..700,
        h in 64usize..500,
        q in 20u8..100,
        bands in prop::sample::select(vec![1usize, 3]),
        sub in prop::sample::select(vec!["on", "off"]),
        restart in prop::sample::select(vec![0u16, 0, 1, 5, 64]),
        seed in any::<u64>(),
    ) {
        if !have_vips() {
            return Ok(());
        }
        let px = synthetic(w, h, bands, seed);
        let mode = format!("Q={q},subsample_mode={sub},restart_interval={restart}");
        let jpeg = vips_jpeg(&px, w, h, bands, &mode);
        let (_, split) = all_equal(&jpeg, 1);
        all_equal(&jpeg, 8);
        // Large enough scans must really take a split path, or the comparison proves nothing.
        if jpeg.len() > 64 << 10 {
            prop_assert!(split > 0, "{w}x{h} {mode}: {} bytes never split", jpeg.len());
        }
    }
}

#[test]
fn fixtures_decode_identically_in_parallel() {
    for (name, data) in fixtures() {
        let (_, split) = all_equal(&data, 1);
        assert!(split > 0, "{name} was never split");
        // At 1/8 the split path scatters DC coefficients alone.
        let (_, split) = all_equal(&data, 8);
        assert!(split > 0, "{name} at 1/8 was never split");
        println!("{name}: split scans {split}");
    }
}

#[test]
fn damaged_files_decode_identically_and_never_panic() {
    if !have_vips() {
        return;
    }
    let px = synthetic(400, 300, 3, 7);
    for mode in [
        "Q=80,subsample_mode=on",
        "Q=95,subsample_mode=off,restart_interval=4",
    ] {
        let jpeg = vips_jpeg(&px, 400, 300, 3, mode);
        let mut rng = Rng(42);
        for round in 0..40 {
            let mut bad = jpeg.clone();
            match round % 3 {
                0 => bad.truncate(jpeg.len() * (10 + round) / 60),
                1 => {
                    for _ in 0..1 + round / 3 {
                        let at = 600 + (rng.next() as usize % (bad.len() - 600));
                        bad[at] ^= 1 << (rng.next() % 8);
                    }
                }
                _ => {
                    let at = 600 + (rng.next() as usize % (bad.len() - 700));
                    bad.drain(at..at + 1 + (rng.next() as usize % 64));
                }
            }
            for scale in [1, 8] {
                let Ok(seq) = decode(&bad, &opts(scale), &Sequential) else {
                    continue;
                };
                for e in [&Pretend(5) as &dyn Executor, &Threads(4)] {
                    let par =
                        decode(&bad, &opts(scale), e).expect("parallel decode of damaged file");
                    assert_eq!(par.pixels, seq.pixels, "{mode} 1/{scale} round {round}");
                    assert_eq!(
                        par.truncated, seq.truncated,
                        "{mode} 1/{scale} round {round}"
                    );
                }
            }
        }
    }
}
