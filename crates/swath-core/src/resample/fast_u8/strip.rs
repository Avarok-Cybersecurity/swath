//! uchar reduce by blocks of up to 16 output rows. The vertical pass writes its rows
//! transposed (one 16-byte column per input sample, a lane per row), so the horizontal pass is,
//! like the vertical one, a 16-lane multiply-add with one weight per tap; row by row it would
//! gather 3-byte pixels into part-used vectors. A second transpose restores row order. The sums
//! are the per-row passes' 12-bit fixed-point sums (integer addition, any order), so the bytes
//! are the same.
use alloc::vec::Vec;
use core::array::from_fn;

use super::clamp_u8;
use super::transpose::{transpose, Lanes};
use crate::resample::sample::StripIn;
use crate::resample::table::{Table, FIXED_HALF, FIXED_ONE};

/// Output rows per transposed block: one byte lane each.
const ROWS: usize = 16;
/// Tap counts up to this are compiled for exactly that many taps.
const EXACT: usize = 8;
/// Windows wider than this keep the per-row passes.
const MAX_TAPS: usize = 32;

/// Calls `f::<T>` with `T` the tap count when it is at most [`EXACT`], else a bound above it.
macro_rules! by_taps {
    ($taps:expr, $f:ident($($a:expr),*)) => {
        match $taps {
            1 => $f::<1>($($a),*),
            2 => $f::<2>($($a),*),
            3 => $f::<3>($($a),*),
            4 => $f::<4>($($a),*),
            5 => $f::<5>($($a),*),
            6 => $f::<6>($($a),*),
            7 => $f::<7>($($a),*),
            8 => $f::<8>($($a),*),
            9..=16 => $f::<16>($($a),*),
            _ => $f::<MAX_TAPS>($($a),*),
        }
    };
}

/// Reduces `out` (whole output rows from `job.r0` on) from `job.rows`; `false`, touching
/// nothing, when there is no horizontal table or a window is wider than [`MAX_TAPS`]. `tb` and
/// `cols` are scratch, kept across calls with the same tables.
pub(super) fn reduce_strip(
    job: &StripIn<'_, u8>,
    out: &mut [u8],
    tb: &mut Vec<u8>,
    cols: &mut Vec<usize>,
) -> bool {
    let Some(ht) = job.h.filter(|_| takes(job.v, job.h)) else {
        return false;
    };
    let vtaps = job.v.map_or(1, |t| t.taps);
    let out_row = ht.out_len * job.bands;
    if cols.len() != 2 * out_row {
        columns(ht, job.bands, cols);
    }
    tb.resize(job.row * ROWS, 0);
    for (c, block) in out.chunks_mut(ROWS * out_row).enumerate() {
        let (r0, nr) = (job.r0 + c * ROWS, block.len() / out_row);
        by_taps!(vtaps, vertical_block(job, r0, nr, tb));
        by_taps!(
            ht.taps,
            horizontal_block(tb, ht, job.bands, cols, block, nr)
        );
    }
    true
}

/// Whether [`reduce_strip`] takes these tables: a horizontal one, and no window wider than
/// [`MAX_TAPS`].
pub(crate) fn takes(v: Option<&Table>, h: Option<&Table>) -> bool {
    h.is_some_and(|h| h.taps <= MAX_TAPS) && v.is_none_or(|v| v.taps <= MAX_TAPS)
}

/// For each output sample: the input sample under its first tap, and where its weights start.
fn columns(ht: &Table, bands: usize, cols: &mut Vec<usize>) {
    cols.clear();
    for (j, &start) in ht.start.iter().enumerate() {
        for b in 0..bands {
            cols.extend_from_slice(&[start * bands + b, j * ht.taps]);
        }
    }
}

/// The 16 bytes at `at`.
#[inline(always)]
fn lanes(s: &[u8], at: usize) -> &Lanes {
    s[at..at + 16].try_into().unwrap_or(&[0; 16])
}

/// Rounds sums made from zero (a splat initial value is a memory fill in LLVM's eyes).
#[inline(always)]
fn finish(acc: [i32; 16]) -> Lanes {
    acc.map(|a| clamp_u8(a + FIXED_HALF))
}

#[inline(always)]
fn mac(acc: &mut [i32; 16], s: &Lanes, w: i32) {
    for (a, &p) in acc.iter_mut().zip(s) {
        *a += p as i32 * w;
    }
}

/// Output rows `r0 .. r0 + nr` of the vertical step, transposed into `tb` (sample `x` of row
/// `r` at `x * ROWS + r`). Lanes past `nr` repeat the last row and are never written out.
/// Without a vertical table the input rows pass through (one tap of weight one).
#[inline(never)]
fn vertical_block<const T: usize>(job: &StripIn<'_, u8>, r0: usize, nr: usize, tb: &mut [u8]) {
    let pick = |r: usize| r0 + r.min(nr - 1);
    let (taps, line, w) = match job.v {
        Some(vt) => {
            let taps = if T <= EXACT { T } else { vt.taps };
            let line: [[usize; T]; ROWS] = from_fn(|r| {
                from_fn(|t| {
                    (vt.start[pick(r)] - job.first + t.min(taps - 1)) * job.stride + job.offset
                })
            });
            let w = from_fn(|r| {
                from_fn(|t| {
                    if t < taps {
                        vt.wi[pick(r) * taps + t]
                    } else {
                        0
                    }
                })
            });
            (taps, line, w)
        }
        None => {
            let line = from_fn(|r| [(pick(r) - job.first) * job.stride + job.offset; T]);
            (1, line, [[FIXED_ONE as i32; T]; ROWS])
        }
    };
    let (rows, row) = (job.rows, job.row);
    let full = row / 16 * 16;
    for (x, dst) in tb[..full * ROWS].chunks_exact_mut(16 * ROWS).enumerate() {
        let x0 = x * 16;
        let block: [Lanes; ROWS] = from_fn(|r| {
            let mut acc = [0; 16];
            for t in 0..T {
                if t < taps {
                    mac(&mut acc, lanes(rows, line[r][t] + x0), w[r][t]);
                }
            }
            finish(acc)
        });
        for (d, col) in dst.chunks_exact_mut(16).zip(transpose(block)) {
            d.copy_from_slice(&col);
        }
    }
    for x in full..row {
        for r in 0..ROWS {
            let acc = (0..taps).fold(FIXED_HALF, |a, t| a + rows[line[r][t] + x] as i32 * w[r][t]);
            tb[x * ROWS + r] = clamp_u8(acc);
        }
    }
}

/// Output sample `k` of every row in the block: its window starts at input sample `first`,
/// its weights at `w[0]`; at most `T` taps.
#[inline(always)]
fn column<const T: usize>(tb: &[u8], first: usize, bands: usize, w: &[i32], taps: usize) -> Lanes {
    let mut acc = [0; 16];
    for (t, &wt) in w[..taps].iter().enumerate().take(T) {
        mac(&mut acc, lanes(tb, (first + t * bands) * ROWS), wt);
    }
    finish(acc)
}

/// The horizontal step from the transposed `tb` into the `nr` rows of `out`.
#[inline(never)]
fn horizontal_block<const T: usize>(
    tb: &[u8],
    ht: &Table,
    bands: usize,
    cols: &[usize],
    out: &mut [u8],
    nr: usize,
) {
    let taps = if T <= EXACT { T } else { ht.taps };
    let w = &ht.wi;
    let out_row = cols.len() / 2;
    let full = out_row / 16 * 16;
    for k0 in (0..full).step_by(16) {
        let block = transpose(from_fn(|q| {
            let (first, wo) = (cols[2 * (k0 + q)], cols[2 * (k0 + q) + 1]);
            column::<T>(tb, first, bands, &w[wo..], taps)
        }));
        for (r, line) in block.iter().enumerate().take(nr) {
            out[r * out_row + k0..r * out_row + k0 + 16].copy_from_slice(line);
        }
    }
    for k in full..out_row {
        let col = column::<T>(tb, cols[2 * k], bands, &w[cols[2 * k + 1]..], taps);
        for (r, &v) in col.iter().enumerate().take(nr) {
            out[r * out_row + k] = v;
        }
    }
}
