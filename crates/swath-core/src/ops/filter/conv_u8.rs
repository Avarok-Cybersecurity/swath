//! `conv` on uchar with a whole-number mask whose sums fit [`ExactU8`]: each output row is the
//! mask's taps over source rows padded once into a ring of `mask height` rows, 32 samples at a
//! time in registers, in `i16` lanes when no partial sum can leave `i16` (twice the lanes of
//! `i32`), else `i32`. The sums are exact integers and the rounding is [`ExactU8::finish`], so
//! the bytes are the general engine's.
use alloc::vec;
use alloc::vec::Vec;
use core::array::from_fn;
use core::ops::{Add, Mul, Shr};

use super::arith::{Arith, ExactU8};
use super::engine::{pad_row, parts, src_row, Geom};
use crate::exec::for_each_band;
use crate::Executor;

/// Output samples per register-held run.
const RUN: usize = 32;
/// Masks with more taps than this keep the general engine.
const MAX_TAPS: usize = 64;

/// An accumulator lane type.
trait Lane:
    Copy
    + Send
    + Sync
    + Add<Output = Self>
    + Mul<Output = Self>
    + Shr<u32, Output = Self>
    + Ord
    + From<u8>
    + Into<i32>
    + TryFrom<i32>
{
    const ZERO: Self;
    fn sample(v: u8) -> Self;
    /// A coefficient; the caller has checked that it fits.
    fn coeff(c: i32) -> Self;
    fn wide(self) -> i32;
}

impl Lane for i16 {
    const ZERO: i16 = 0;
    fn sample(v: u8) -> i16 {
        v as i16
    }
    fn coeff(c: i32) -> i16 {
        c as i16
    }
    fn wide(self) -> i32 {
        self as i32
    }
}

impl Lane for i32 {
    const ZERO: i32 = 0;
    fn sample(v: u8) -> i32 {
        v as i32
    }
    fn coeff(c: i32) -> i32 {
        c
    }
    fn wide(self) -> i32 {
        self
    }
}

/// Convolves `src` with the `mw`-wide mask `coeffs`; `None` for masks wider than
/// [`MAX_TAPS`] taps, which the general engine takes.
pub(super) fn conv_u8<E: Executor + ?Sized>(
    exec: &E,
    src: &[u8],
    g: Geom,
    mw: usize,
    coeffs: &[i32],
    arith: &ExactU8,
) -> Option<Vec<u8>> {
    let job = Job {
        src,
        g,
        mw,
        coeffs,
        arith,
    };
    if coeffs.len() > MAX_TAPS {
        return None;
    }
    // `reach` bounds every partial sum, product and coefficient (times 255) at once.
    Some(if arith.reach <= i16::MAX as i64 {
        by_taps::<i16, E>(exec, &job)
    } else {
        by_taps::<i32, E>(exec, &job)
    })
}

struct Job<'a> {
    src: &'a [u8],
    g: Geom,
    mw: usize,
    coeffs: &'a [i32],
    arith: &'a ExactU8,
}

fn by_taps<A: Lane, E: Executor + ?Sized>(exec: &E, job: &Job<'_>) -> Vec<u8> {
    match job.coeffs.len() {
        9 => run::<A, 9, true, E>(exec, job),
        0..=16 => run::<A, 16, false, E>(exec, job),
        17..=32 => run::<A, 32, false, E>(exec, job),
        _ => run::<A, MAX_TAPS, false, E>(exec, job),
    }
}

/// `N` taps exactly when `EXACT`, else at most `N`.
fn run<A: Lane, const N: usize, const EXACT: bool, E: Executor + ?Sized>(
    exec: &E,
    job: &Job<'_>,
) -> Vec<u8> {
    let Job {
        src,
        g,
        mw,
        coeffs,
        arith,
    } = *job;
    let taps = if EXACT { N } else { coeffs.len() };
    let row = g.w * g.b;
    let mh = taps / mw;
    let (cx, cy) = (mw / 2, mh / 2);
    let cs: [A; N] = from_fn(|t| coeffs.get(t).map_or(A::ZERO, |&c| A::coeff(c)));
    let mut out = vec![0u8; src.len()];
    for_each_band(exec, &mut out, row, parts(exec, g.h), &|first, rows| {
        let mut ring: Vec<Vec<u8>> = vec![Vec::with_capacity(row + (mw - 1) * g.b); mh];
        let mut held = vec![usize::MAX; mh];
        for (i, dst) in rows.chunks_exact_mut(row).enumerate() {
            let y = first + i;
            for j in 0..mh {
                let sy = src_row(y, j, cy, g.h);
                if held[sy % mh] != sy {
                    let line = &src[sy * row..(sy + 1) * row];
                    pad_row(line, g.b, cx, mw - 1 - cx, &mut ring[sy % mh]);
                    held[sy % mh] = sy;
                }
            }
            let lines: [&[u8]; N] = from_fn(|t| {
                let (j, k) = (t.min(taps - 1) / mw, t.min(taps - 1) % mw);
                &ring[src_row(y, j, cy, g.h) % mh][k * g.b..k * g.b + row]
            });
            row_out(&lines, &cs, taps, arith, dst);
        }
    });
    out
}

/// One output row from the tap-shifted source `lines`.
#[inline(always)]
fn row_out<A: Lane, const N: usize>(
    lines: &[&[u8]; N],
    cs: &[A; N],
    taps: usize,
    arith: &ExactU8,
    out: &mut [u8],
) {
    let full = out.len() / RUN * RUN;
    for (x, o) in out[..full].chunks_exact_mut(RUN).enumerate() {
        let x0 = x * RUN;
        let mut acc = [A::ZERO; RUN];
        // Taps past `taps` have weight zero: a fixed trip count LLVM unrolls.
        for (line, &c) in lines.iter().zip(cs) {
            let s: &[u8; RUN] = line[x0..x0 + RUN].try_into().unwrap_or(&[0; RUN]);
            for (a, &p) in acc.iter_mut().zip(s) {
                *a = *a + A::sample(p) * c;
            }
        }
        arith.finish_run(&acc, o);
    }
    for (x, o) in out.iter_mut().enumerate().skip(full) {
        let acc = (0..taps).fold(0, |a, t| a + lines[t][x] as i32 * cs[t].wide());
        *o = arith.finish(acc);
    }
}
