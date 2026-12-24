//! The uchar kernel against the general engine it bypasses: same bytes for `i16` and `i32`
//! lanes, the exact 3×3 instance and the bounded ones, shift and division rounding, offsets,
//! partial 32-sample runs, edge rows, and any split of the rows into bands.
use alloc::vec::Vec;

use super::arith::ExactU8;
use super::conv_u8::conv_u8;
use super::engine::{conv2d, Geom};
use crate::exec::{Executor, Job, Sequential};

/// Runs jobs last to first and claims 7 workers: another band split, another order.
struct Reverse;

impl Executor for Reverse {
    fn workers(&self) -> usize {
        7
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        for job in jobs.into_iter().rev() {
            job();
        }
    }
}

fn image(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            if s % 4 == 0 {
                255
            } else {
                s as u8
            }
        })
        .collect()
}

#[test]
fn kernel_matches_the_general_engine() {
    let masks: [(usize, Vec<i64>, i64, i64); 7] = [
        (3, [-1, -1, -1, -1, 16, -1, -1, -1, -1].into(), 8, 0), // the benchmark's sharpen
        (3, [1, 2, 1, 2, 4, 2, 1, 2, 1].into(), 16, 3),
        (3, [0, -1, 0, -1, 5, -1, 0, -1, 0].into(), 3, -7), // division rounding
        (5, [1, 4, 6, 4, 1].into(), 16, 0),                 // one row: 5 taps, bounded
        (1, [1, -2, 1].into(), 1, 128),                     // one column
        (5, (0..25).map(|i| (i % 7) - 3).collect(), 4, 1),
        (
            3,
            [-200, 300, -200, 300, 9, 300, -200, 300, -200].into(),
            64,
            0,
        ), // i32 lanes
    ];
    let mut lanes16 = 0;
    for (w, h) in [(1, 1), (7, 3), (33, 5), (70, 40)] {
        for b in 1..=4 {
            let src = image(w * h * b, (w * 13 + h * 5 + b) as u32);
            let g = Geom { w, h, b };
            for (mw, coeffs, scale, offset) in &masks {
                let arith = ExactU8::fits(coeffs, *scale, *offset).unwrap();
                lanes16 += usize::from(arith.reach <= i16::MAX as i64);
                let c32: Vec<i32> = coeffs.iter().map(|&c| c as i32).collect();
                let want = conv2d(&Sequential, &src, g, *mw, &c32, &arith);
                for exec in [&Sequential as &dyn Executor, &Reverse] {
                    let got = conv_u8(exec, &src, g, *mw, &c32, &arith).unwrap();
                    assert_eq!(got, want, "{w}x{h}x{b} mask {coeffs:?}");
                }
            }
        }
    }
    assert!(lanes16 > 0 && lanes16 < 16 * masks.len());
}

#[test]
fn masks_wider_than_the_bound_are_declined() {
    let coeffs = [1i64; 81];
    let arith = ExactU8::fits(&coeffs, 81, 0).unwrap();
    let src = image(20 * 20, 3);
    let g = Geom { w: 20, h: 20, b: 1 };
    assert!(conv_u8(&Sequential, &src, g, 9, &[1; 81], &arith).is_none());
}
