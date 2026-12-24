//! The convolution engine: separable (two fused passes) and general 2-D, over interleaved
//! bands, with copy-extended edges. Work is split into bands of output rows, one job each;
//! every band recomputes the rows it needs, so the result does not depend on the split.
use alloc::vec;
use alloc::vec::Vec;

use super::arith::{mac, Arith};
use crate::exec::for_each_band;
use crate::Executor;

/// Image geometry: width, height, bands.
#[derive(Clone, Copy)]
pub(crate) struct Geom {
    pub w: usize,
    pub h: usize,
    pub b: usize,
}

/// How many jobs to cut an image of `h` rows into.
pub(super) fn parts<E: Executor + ?Sized>(exec: &E, h: usize) -> usize {
    (exec.workers() * 4).clamp(1, h.max(1))
}

/// Copies `row` (w pixels of b bands) into `dst` with `left` and `right` pixels of edge copies.
pub(super) fn pad_row<T: Copy>(row: &[T], b: usize, left: usize, right: usize, dst: &mut Vec<T>) {
    dst.clear();
    let (first, last) = (&row[..b], &row[row.len() - b..]);
    for _ in 0..left {
        dst.extend_from_slice(first);
    }
    dst.extend_from_slice(row);
    for _ in 0..right {
        dst.extend_from_slice(last);
    }
}

/// Horizontal pass of `taps` over one row into `out`.
fn hpass<R: Arith>(
    row: &[R::In],
    g: Geom,
    taps: &[R::Acc],
    arith: &R,
    pad: &mut Vec<R::In>,
    acc: &mut [R::Acc],
    out: &mut [R::Out],
) {
    let r = taps.len() / 2;
    pad_row(row, g.b, r, taps.len() - 1 - r, pad);
    acc.fill(R::Acc::default());
    for (j, &c) in taps.iter().enumerate() {
        mac::<R>(acc, &pad[j * g.b..j * g.b + row.len()], c);
    }
    for (o, &a) in out.iter_mut().zip(acc.iter()) {
        *o = arith.finish(a);
    }
}

/// Source row for output row `y` and tap `j` of a mask with centre `c`, clamped to the image.
#[inline]
pub(super) fn src_row(y: usize, j: usize, c: usize, h: usize) -> usize {
    (y + j).saturating_sub(c).min(h - 1)
}

/// Two passes of the same 1-D `taps`, horizontal then vertical, the intermediate rounded to the
/// sample type (as the reference does).
pub(crate) fn separable<T, R, E>(exec: &E, src: &[T], g: Geom, taps: &[R::Acc], arith: &R) -> Vec<T>
where
    T: Copy + Send + Sync + Default,
    R: Arith<In = T, Out = T>,
    E: Executor + ?Sized,
{
    let row = g.w * g.b;
    let r = taps.len() / 2;
    let mut out = vec![T::default(); src.len()];
    for_each_band(exec, &mut out, row, parts(exec, g.h), &|first, rows| {
        let n = rows.len() / row;
        let lo = first.saturating_sub(r);
        let hi = (first + n + taps.len() - 1 - r).min(g.h);
        let mut mid = vec![T::default(); (hi - lo) * row];
        let (mut pad, mut acc) = (
            Vec::with_capacity(row + taps.len() * g.b),
            vec![R::Acc::default(); row],
        );
        for (y, dst) in (lo..hi).zip(mid.chunks_exact_mut(row)) {
            hpass(
                &src[y * row..(y + 1) * row],
                g,
                taps,
                arith,
                &mut pad,
                &mut acc,
                dst,
            );
        }
        for (i, dst) in rows.chunks_exact_mut(row).enumerate() {
            acc.fill(R::Acc::default());
            for (j, &c) in taps.iter().enumerate() {
                let sy = src_row(first + i, j, r, g.h) - lo;
                mac::<R>(&mut acc, &mid[sy * row..(sy + 1) * row], c);
            }
            for (o, &a) in dst.iter_mut().zip(acc.iter()) {
                *o = arith.finish(a);
            }
        }
    });
    out
}

/// A general `mw × mh` mask (row-major `coeffs`), centre at (mw / 2, mh / 2).
pub(crate) fn conv2d<R, E>(
    exec: &E,
    src: &[R::In],
    g: Geom,
    mw: usize,
    coeffs: &[R::Acc],
    arith: &R,
) -> Vec<R::Out>
where
    R: Arith,
    E: Executor + ?Sized,
{
    let row = g.w * g.b;
    let mh = coeffs.len() / mw;
    let (cx, cy) = (mw / 2, mh / 2);
    let mut out = vec![R::Out::default(); src.len()];
    for_each_band(exec, &mut out, row, parts(exec, g.h), &|first, rows| {
        let n = rows.len() / row;
        let lo = first.saturating_sub(cy);
        let hi = (first + n + mh - 1 - cy).min(g.h);
        let prow = row + (mw - 1) * g.b;
        let mut padded = Vec::with_capacity((hi - lo) * prow);
        let mut pad = Vec::with_capacity(prow);
        for y in lo..hi {
            pad_row(&src[y * row..(y + 1) * row], g.b, cx, mw - 1 - cx, &mut pad);
            padded.extend_from_slice(&pad);
        }
        let mut acc = vec![R::Acc::default(); row];
        for (i, dst) in rows.chunks_exact_mut(row).enumerate() {
            acc.fill(R::Acc::default());
            for (j, mrow) in coeffs.chunks_exact(mw).enumerate() {
                let sy = src_row(first + i, j, cy, g.h) - lo;
                let line = &padded[sy * prow..(sy + 1) * prow];
                for (k, &c) in mrow.iter().enumerate() {
                    mac::<R>(&mut acc, &line[k * g.b..k * g.b + row], c);
                }
            }
            for (o, &a) in dst.iter_mut().zip(acc.iter()) {
                *o = arith.finish(a);
            }
        }
    });
    out
}
