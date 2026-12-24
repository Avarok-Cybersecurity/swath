//! The `u8` loops: 12-bit fixed-point weights accumulated in `i32`, written as straight
//! `chunks_exact` loops that LLVM vectorises (NEON, AVX2, simd128), with the horizontal pass
//! specialised for 1, 3 and 4 bands.
use alloc::vec::Vec;

use crate::resample::bilinear::int_row;
use crate::resample::sample::{Sample, StripIn};
use crate::resample::table::{Table, FIXED_HALF, FIXED_SHIFT};
use crate::Pixels;

mod boxes;
mod strip;
#[cfg(test)]
mod strip_tests;
mod transpose;

use boxes::{hbox_any, hbox_n, round_all, STRIP};
pub(crate) use strip::takes;

/// Samples per vertical-pass group: the accumulators stay in vector registers.
const LANES: usize = 32;

#[inline]
fn clamp_u8(acc: i32) -> u8 {
    (acc >> FIXED_SHIFT).clamp(0, 255) as u8
}

/// Horizontal pass for `B` bands. Pixels are read as `L`-lane groups (`L >= B`) so that every
/// tap is one widening multiply-add on a full vector; the lanes past `B` belong to the next
/// pixel and are discarded. Windows that would read past the row take the exact-width path.
fn hpass_n<const B: usize, const L: usize>(src: &[u8], t: &Table, out: &mut [u8]) {
    let taps = t.taps;
    for ((px, w), &start) in out
        .chunks_exact_mut(B)
        .zip(t.wi.chunks_exact(taps))
        .zip(&t.start)
    {
        let base = start * B;
        let mut acc = [FIXED_HALF; L];
        if base + (taps - 1) * B + L <= src.len() {
            for (tap, &wt) in w.iter().enumerate() {
                let p: &[u8; L] = src[base + tap * B..base + tap * B + L]
                    .try_into()
                    .unwrap_or(&[0; L]);
                for l in 0..L {
                    acc[l] += p[l] as i32 * wt;
                }
            }
        } else {
            for (p, &wt) in src[base..base + taps * B].chunks_exact(B).zip(w) {
                for b in 0..B {
                    acc[b] += p[b] as i32 * wt;
                }
            }
        }
        for b in 0..B {
            px[b] = clamp_u8(acc[b]);
        }
    }
}

/// One band: a dot product per output.
fn hpass_1(src: &[u8], t: &Table, out: &mut [u8]) {
    let taps = t.taps;
    for ((o, w), &start) in out.iter_mut().zip(t.wi.chunks_exact(taps)).zip(&t.start) {
        let acc: i32 = src[start..start + taps]
            .iter()
            .zip(w)
            .map(|(&p, &wt)| p as i32 * wt)
            .sum();
        *o = clamp_u8(acc + FIXED_HALF);
    }
}

fn hpass_any(src: &[u8], bands: usize, t: &Table, out: &mut [u8]) {
    let taps = t.taps;
    for ((px, w), &start) in out
        .chunks_exact_mut(bands)
        .zip(t.wi.chunks_exact(taps))
        .zip(&t.start)
    {
        for (b, o) in px.iter_mut().enumerate() {
            let mut acc = FIXED_HALF;
            for (tap, &wt) in w.iter().enumerate() {
                acc += src[(start + tap) * bands + b] as i32 * wt;
            }
            *o = clamp_u8(acc);
        }
    }
}

impl Sample for u8 {
    const JOINT_BILINEAR: bool = true;
    fn slice(p: &Pixels) -> Option<&[Self]> {
        if let Pixels::U8(v) = p {
            Some(v)
        } else {
            None
        }
    }
    fn wrap(v: Vec<Self>) -> Pixels {
        Pixels::U8(v)
    }
    fn vpass(src: &[Self], row_len: usize, t: &Table, j: usize, out: &mut [Self]) {
        let w = &t.wi[j * t.taps..(j + 1) * t.taps];
        let lanes = row_len / LANES * LANES;
        for x in (0..lanes).step_by(LANES) {
            // From zero, the rounding term added at the end: a splat start is a memory fill.
            let mut acc = [0; LANES];
            for (tap, &wt) in w.iter().enumerate() {
                let row: &[u8; LANES] = src[tap * row_len + x..tap * row_len + x + LANES]
                    .try_into()
                    .unwrap_or(&[0; LANES]);
                for i in 0..LANES {
                    acc[i] += row[i] as i32 * wt;
                }
            }
            for (o, a) in out[x..x + LANES].iter_mut().zip(acc) {
                *o = clamp_u8(a + FIXED_HALF);
            }
        }
        for x in lanes..row_len {
            let acc = w.iter().enumerate().fold(FIXED_HALF, |a, (tap, &wt)| {
                a + src[tap * row_len + x] as i32 * wt
            });
            out[x] = clamp_u8(acc);
        }
    }
    fn hpass(src: &[Self], bands: usize, t: &Table, out: &mut [Self]) {
        match bands {
            1 => hpass_1(src, t, out),
            3 => hpass_n::<3, 4>(src, t, out),
            4 => hpass_n::<4, 4>(src, t, out),
            _ => hpass_any(src, bands, t, out),
        }
    }
    fn vbox(rows: &[&[Self]], out: &mut [Self]) {
        let n = rows.len() as u32;
        // 16-bit sums while they cannot overflow: twice the lanes per vector.
        if n <= 257 {
            let mut acc = [0u16; STRIP];
            for x0 in (0..out.len()).step_by(STRIP) {
                let len = (out.len() - x0).min(STRIP);
                let acc = &mut acc[..len];
                acc.fill(0);
                for r in rows {
                    for (a, &p) in acc.iter_mut().zip(&r[x0..x0 + len]) {
                        *a += p as u16;
                    }
                }
                round_all(acc, n, &mut out[x0..x0 + len]);
            }
            return;
        }
        let mut acc = [0u32; STRIP];
        for x0 in (0..out.len()).step_by(STRIP) {
            let len = (out.len() - x0).min(STRIP);
            let acc = &mut acc[..len];
            acc.fill(0);
            for r in rows {
                for (a, &p) in acc.iter_mut().zip(&r[x0..x0 + len]) {
                    *a += p as u32;
                }
            }
            round_all(acc, n, &mut out[x0..x0 + len]);
        }
    }
    fn hbox(src: &[Self], k: usize, bands: usize, out: &mut [Self]) {
        match bands {
            1 => hbox_n::<1>(src, k, out),
            3 => hbox_n::<3>(src, k, out),
            4 => hbox_n::<4>(src, k, out),
            _ => hbox_any(src, k, bands, out),
        }
    }
    fn bilinear(rows: [&[Self]; 2], fy: &[f64], h: &Table, bands: usize, out: &mut [Self]) {
        int_row(rows, fy, h, bands, out, |v| v as u8, u8::MAX as i64);
    }
    fn reduce_strip(
        job: &StripIn<'_, Self>,
        out: &mut [Self],
        (tb, cols): (&mut Vec<Self>, &mut Vec<usize>),
    ) -> bool {
        strip::reduce_strip(job, out, tb, cols)
    }
}
