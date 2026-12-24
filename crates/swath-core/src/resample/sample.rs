//! The per-format inner loops behind the pipeline. `u8` has its own tuned file (`fast_u8`);
//! `u16` and the float formats share the straightforward loops here.
use alloc::vec::Vec;

use crate::resample::bilinear::{float_row, int_row};
use crate::resample::table::{IntRule, Table, FIXED_HALF, FIXED_SHIFT};
use crate::Pixels;

/// A band sample type the resamplers understand.
pub(crate) trait Sample: Copy + Default + Send + Sync + 'static {
    /// Borrows the samples if `p` holds this type.
    fn slice(p: &Pixels) -> Option<&[Self]>;
    /// Wraps samples of this type.
    fn wrap(v: Vec<Self>) -> Pixels;
    /// Output row `j` of a vertical pass: `src` holds `t.taps` rows of `row_len` from row
    /// `t.start[j]` on.
    fn vpass(src: &[Self], row_len: usize, t: &Table, j: usize, out: &mut [Self]);
    /// One row of a horizontal pass.
    fn hpass(src: &[Self], bands: usize, t: &Table, out: &mut [Self]);
    /// Element-wise box average of `rows`.
    fn vbox(rows: &[&[Self]], out: &mut [Self]);
    /// Box average of blocks of `k` pixels; a partial last block repeats the last pixel.
    fn hbox(src: &[Self], k: usize, bands: usize, out: &mut [Self]);
    /// Whether a linear enlarge on both axes takes the joint 2D step. ushort keeps two
    /// separable passes: neither form explains its residuals (docs/design/resample-residuals.md),
    /// and the separable one is closer on mixed axes (2868 v. 1161 of 4320 exact).
    const JOINT_BILINEAR: bool;
    /// One output row of the joint bilinear enlarge ([`bilinear`](crate::resample::bilinear)).
    fn bilinear(rows: [&[Self]; 2], fy: &[f64], h: &Table, bands: usize, out: &mut [Self]);
    /// Whole output rows of a reduce at once (no enlarging stage); `false`, touching nothing,
    /// leaves them to [`vpass`](Sample::vpass) and [`hpass`](Sample::hpass) row by row, which
    /// is all formats without a block kernel do. `scratch` persists across the calls of a band.
    fn reduce_strip(
        _job: &StripIn<'_, Self>,
        _out: &mut [Self],
        _scratch: (&mut Vec<Self>, &mut Vec<usize>),
    ) -> bool {
        false
    }
}

/// The input of [`Sample::reduce_strip`]: `rows` hold input rows `first ..` of `row` samples,
/// each `stride` after the last and the first at `offset`; output rows start at `r0`.
pub(crate) struct StripIn<'a, S> {
    pub rows: &'a [S],
    pub first: usize,
    pub row: usize,
    pub stride: usize,
    pub offset: usize,
    pub bands: usize,
    pub v: Option<&'a Table>,
    pub h: Option<&'a Table>,
    pub r0: usize,
}

/// Index of the `i`-th pixel of block `b`, padded with the last pixel.
#[inline]
pub(crate) fn block_px(b: usize, k: usize, i: usize, width: usize) -> usize {
    (b * k + i).min(width - 1)
}

fn round_u16(acc: i64, n: i64) -> u16 {
    ((acc + n / 2) / n) as u16
}

/// One output sample of a ushort window (`px(tap)` reads the input).
#[inline]
fn u16_window(t: &Table, j: usize, px: impl Fn(usize) -> u16) -> u16 {
    let taps = j * t.taps..(j + 1) * t.taps;
    if t.rule == IntRule::FloatTruncate {
        let acc: f64 = t.wf[taps]
            .iter()
            .enumerate()
            .map(|(i, &w)| px(i) as f64 * w)
            .sum();
        return acc.clamp(0.0, u16::MAX as f64) as u16;
    }
    let acc = t.wi[taps]
        .iter()
        .enumerate()
        .fold(FIXED_HALF as i64, |a, (i, &w)| a + px(i) as i64 * w as i64);
    (acc >> FIXED_SHIFT).clamp(0, u16::MAX as i64) as u16
}

impl Sample for u16 {
    const JOINT_BILINEAR: bool = false;
    fn slice(p: &Pixels) -> Option<&[Self]> {
        if let Pixels::U16(v) = p {
            Some(v)
        } else {
            None
        }
    }
    fn wrap(v: Vec<Self>) -> Pixels {
        Pixels::U16(v)
    }
    fn vpass(src: &[Self], row_len: usize, t: &Table, j: usize, out: &mut [Self]) {
        for (x, o) in out.iter_mut().enumerate() {
            *o = u16_window(t, j, |tap| src[tap * row_len + x]);
        }
    }
    fn hpass(src: &[Self], bands: usize, t: &Table, out: &mut [Self]) {
        for (j, px) in out.chunks_exact_mut(bands).enumerate() {
            let base = t.start[j] * bands;
            for (b, o) in px.iter_mut().enumerate() {
                *o = u16_window(t, j, |tap| src[base + tap * bands + b]);
            }
        }
    }
    fn vbox(rows: &[&[Self]], out: &mut [Self]) {
        let n = rows.len() as i64;
        for (x, o) in out.iter_mut().enumerate() {
            *o = round_u16(rows.iter().map(|r| r[x] as i64).sum(), n);
        }
    }
    fn hbox(src: &[Self], k: usize, bands: usize, out: &mut [Self]) {
        let width = src.len() / bands;
        for (bk, px) in out.chunks_exact_mut(bands).enumerate() {
            for (b, o) in px.iter_mut().enumerate() {
                let sum = (0..k)
                    .map(|i| src[block_px(bk, k, i, width) * bands + b] as i64)
                    .sum();
                *o = round_u16(sum, k as i64);
            }
        }
    }
    fn bilinear(rows: [&[Self]; 2], fy: &[f64], h: &Table, bands: usize, out: &mut [Self]) {
        int_row(rows, fy, h, bands, out, |v| v as u16, u16::MAX as i64);
    }
}

/// Float formats: f64 weights and accumulators, no clamping (03 §5).
pub(crate) trait FloatSample: Copy + Default + Send + Sync + 'static {
    fn to(self) -> f64;
    fn from(v: f64) -> Self;
    fn slice(p: &Pixels) -> Option<&[Self]>;
    fn wrap(v: Vec<Self>) -> Pixels;
}

impl FloatSample for f32 {
    fn to(self) -> f64 {
        self as f64
    }
    fn from(v: f64) -> Self {
        v as f32
    }
    fn slice(p: &Pixels) -> Option<&[Self]> {
        if let Pixels::F32(v) = p {
            Some(v)
        } else {
            None
        }
    }
    fn wrap(v: Vec<Self>) -> Pixels {
        Pixels::F32(v)
    }
}

impl FloatSample for f64 {
    fn to(self) -> f64 {
        self
    }
    fn from(v: f64) -> Self {
        v
    }
    fn slice(p: &Pixels) -> Option<&[Self]> {
        if let Pixels::F64(v) = p {
            Some(v)
        } else {
            None
        }
    }
    fn wrap(v: Vec<Self>) -> Pixels {
        Pixels::F64(v)
    }
}

impl<F: FloatSample> Sample for F {
    const JOINT_BILINEAR: bool = true;
    fn slice(p: &Pixels) -> Option<&[Self]> {
        F::slice(p)
    }
    fn wrap(v: Vec<Self>) -> Pixels {
        F::wrap(v)
    }
    fn vpass(src: &[Self], row_len: usize, t: &Table, j: usize, out: &mut [Self]) {
        let w = &t.wf[j * t.taps..(j + 1) * t.taps];
        for (x, o) in out.iter_mut().enumerate() {
            let acc: f64 = w
                .iter()
                .enumerate()
                .map(|(tap, &wt)| src[tap * row_len + x].to() * wt)
                .sum();
            *o = F::from(acc);
        }
    }
    fn hpass(src: &[Self], bands: usize, t: &Table, out: &mut [Self]) {
        for (j, px) in out.chunks_exact_mut(bands).enumerate() {
            let w = &t.wf[j * t.taps..(j + 1) * t.taps];
            let base = t.start[j] * bands;
            for (b, o) in px.iter_mut().enumerate() {
                let acc: f64 = w
                    .iter()
                    .enumerate()
                    .map(|(tap, &wt)| src[base + tap * bands + b].to() * wt)
                    .sum();
                *o = F::from(acc);
            }
        }
    }
    fn vbox(rows: &[&[Self]], out: &mut [Self]) {
        let n = rows.len() as f64;
        for (x, o) in out.iter_mut().enumerate() {
            *o = F::from(rows.iter().map(|r| r[x].to()).sum::<f64>() / n);
        }
    }
    fn hbox(src: &[Self], k: usize, bands: usize, out: &mut [Self]) {
        let width = src.len() / bands;
        for (bk, px) in out.chunks_exact_mut(bands).enumerate() {
            for (b, o) in px.iter_mut().enumerate() {
                let sum: f64 = (0..k)
                    .map(|i| src[block_px(bk, k, i, width) * bands + b].to())
                    .sum();
                *o = F::from(sum / k as f64);
            }
        }
    }
    fn bilinear(rows: [&[Self]; 2], fy: &[f64], h: &Table, bands: usize, out: &mut [Self]) {
        float_row(rows, fy, h, bands, out, (F::to, F::from));
    }
}
