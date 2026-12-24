//! `conv` on uchar with a whole-number mask whose sums fit [`ExactU8`]: each output row is the
//! mask's taps over source rows padded once into a ring of `mask height` rows, 32 samples at a
//! time in registers, in `i16` lanes when no partial sum can leave `i16` (twice the lanes of
//! `i32`), else `i32`. The sums are exact integers and the rounding is [`ExactU8::finish`], so
//! the bytes are the general engine's.
use alloc::boxed::Box;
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
    let k = kernel(g, mw, coeffs, *arith)?;
    let row = g.w * g.b;
    let mut out = vec![0u8; src.len()];
    for_each_band(exec, &mut out, row, parts(exec, g.h), &|first, rows| {
        let mut ring = k.ring();
        k.rows(&mut ring, first, &|sy| &src[sy * row..(sy + 1) * row], rows);
    });
    Some(out)
}

/// Padded source rows, `mask height` of them, each in the slot of its row number modulo that.
pub(crate) struct Ring {
    lines: Vec<Vec<u8>>,
    held: Vec<usize>,
}

/// A uchar convolution computed one output row at a time from source rows a getter gives.
pub(crate) trait RowKernel: Send + Sync {
    /// An empty ring for [`RowKernel::rows`], kept across calls by one reader.
    fn ring(&self) -> Ring;
    /// Output rows `first ..` into `out` (whole rows); `get(y)` is source row `y`.
    fn rows<'s>(
        &self,
        ring: &mut Ring,
        first: usize,
        get: &dyn Fn(usize) -> &'s [u8],
        out: &mut [u8],
    );
}

/// The kernel for the `mw`-wide mask `coeffs`; `None` for masks wider than [`MAX_TAPS`] taps.
pub(crate) fn kernel(
    g: Geom,
    mw: usize,
    coeffs: &[i32],
    arith: ExactU8,
) -> Option<Box<dyn RowKernel>> {
    if coeffs.len() > MAX_TAPS {
        return None;
    }
    // `reach` bounds every partial sum, product and coefficient (times 255) at once.
    Some(if arith.reach <= i16::MAX as i64 {
        by_taps::<i16>(g, mw, coeffs, arith)
    } else {
        by_taps::<i32>(g, mw, coeffs, arith)
    })
}

fn by_taps<A: Lane + 'static>(g: Geom, mw: usize, c: &[i32], a: ExactU8) -> Box<dyn RowKernel> {
    match c.len() {
        9 => Box::new(Taps::<A, 9, true>::new(g, mw, c, a)),
        0..=16 => Box::new(Taps::<A, 16, false>::new(g, mw, c, a)),
        17..=32 => Box::new(Taps::<A, 32, false>::new(g, mw, c, a)),
        _ => Box::new(Taps::<A, MAX_TAPS, false>::new(g, mw, c, a)),
    }
}

/// `N` taps exactly when `EXACT`, else at most `N`.
struct Taps<A, const N: usize, const EXACT: bool> {
    cs: [A; N],
    taps: usize,
    g: Geom,
    mw: usize,
    arith: ExactU8,
}

impl<A: Lane, const N: usize, const EXACT: bool> Taps<A, N, EXACT> {
    fn new(g: Geom, mw: usize, coeffs: &[i32], arith: ExactU8) -> Self {
        Self {
            cs: from_fn(|t| coeffs.get(t).map_or(A::ZERO, |&c| A::coeff(c))),
            taps: if EXACT { N } else { coeffs.len() },
            g,
            mw,
            arith,
        }
    }
}

impl<A: Lane, const N: usize, const EXACT: bool> RowKernel for Taps<A, N, EXACT> {
    fn ring(&self) -> Ring {
        let (row, mh) = (self.g.w * self.g.b, self.taps / self.mw);
        Ring {
            lines: vec![Vec::with_capacity(row + (self.mw - 1) * self.g.b); mh],
            held: vec![usize::MAX; mh],
        }
    }

    fn rows<'s>(
        &self,
        ring: &mut Ring,
        first: usize,
        get: &dyn Fn(usize) -> &'s [u8],
        out: &mut [u8],
    ) {
        let (g, mw, taps) = (self.g, self.mw, self.taps);
        let row = g.w * g.b;
        let mh = taps / mw;
        let (cx, cy) = (mw / 2, mh / 2);
        for (i, dst) in out.chunks_exact_mut(row).enumerate() {
            let y = first + i;
            for j in 0..mh {
                let sy = src_row(y, j, cy, g.h);
                if ring.held[sy % mh] != sy {
                    pad_row(get(sy), g.b, cx, mw - 1 - cx, &mut ring.lines[sy % mh]);
                    ring.held[sy % mh] = sy;
                }
            }
            let lines: [&[u8]; N] = from_fn(|t| {
                let (j, k) = (t.min(taps - 1) / mw, t.min(taps - 1) % mw);
                &ring.lines[src_row(y, j, cy, g.h) % mh][k * g.b..k * g.b + row]
            });
            row_out(&lines, &self.cs, taps, &self.arith, dst);
        }
    }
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
