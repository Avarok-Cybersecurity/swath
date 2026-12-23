//! Per-output weight tables for one axis. Each output sample reads a window of `taps`
//! consecutive input samples; out-of-range taps have already been folded onto the edge sample
//! ("copy" extension, 03 §2), so every window lies inside the input.
use alloc::vec;
use alloc::vec::Vec;

use crate::Error;

/// Fixed-point scale of integer weights: 12 bits (03 §5).
pub(crate) const FIXED_ONE: f64 = 4096.0;
/// Rounding constant added before the 12-bit shift.
pub(crate) const FIXED_HALF: i32 = 2048;
/// Shift that undoes [`FIXED_ONE`].
pub(crate) const FIXED_SHIFT: u32 = 12;

/// How a sampling position is rounded before its weights are computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// To the nearest 1/64 pixel (integer and float images).
    Sixtyfourth,
    /// Exact (double images; bilinear upscaling of float images).
    Exact,
}

impl Phase {
    pub(crate) fn apply(self, c: f64) -> f64 {
        match self {
            Phase::Sixtyfourth => libm::floor(c * 64.0 + 0.5) / 64.0,
            Phase::Exact => c,
        }
    }
}

/// Arithmetic class of a band format: decides phase rounding and integer weights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Precision {
    /// uchar: 12-bit weights, 1/64 phase.
    Uchar,
    /// ushort: as uchar, except bicubic enlarging (float weights, truncated result).
    Ushort,
    /// float: float weights, 1/64 phase.
    Float,
    /// double: exact phase.
    Double,
}

impl Precision {
    /// Phase rounding of reduce and bicubic enlarging.
    pub(crate) fn phase(self) -> Phase {
        match self {
            Precision::Uchar | Precision::Ushort | Precision::Float => Phase::Sixtyfourth,
            Precision::Double => Phase::Exact,
        }
    }

    /// Integer weights of bicubic enlarging (black-box: ushort output is the float sum
    /// truncated, uchar uses truncated 12-bit weights, 03 §6).
    pub(crate) fn bicubic_rule(self) -> IntRule {
        match self {
            Precision::Ushort => IntRule::FloatTruncate,
            _ => IntRule::Truncate,
        }
    }
}

/// How integer formats turn a window's float weights into arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntRule {
    /// Each raw tap `trunc(w · 4096)`, output `(Σ + 2048) >> 12` (03 §5).
    Truncate,
    /// Two taps: the second `trunc(t · 4096)`, the first `4096 −` that (bilinear enlarging).
    Complement,
    /// Float weights, output truncated toward zero and clamped (ushort bicubic enlarging).
    FloatTruncate,
}

/// Weights of one axis: output `j` is `Σ_t w[j·taps + t] · in[start[j] + t]`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Table {
    /// Input length.
    pub in_len: usize,
    /// Output length.
    pub out_len: usize,
    /// Window length (≤ `in_len`).
    pub taps: usize,
    /// First input sample of each window.
    pub start: Vec<usize>,
    /// Float weights, normalised to sum 1.
    pub wf: Vec<f64>,
    /// 12-bit fixed-point weights, folded like `wf`, per [`IntRule`].
    pub wi: Vec<i32>,
    /// Integer arithmetic of this table.
    pub rule: IntRule,
}

impl Table {
    /// Builds a table from raw windows. `raw(j, buf)` fills `buf` (length `raw_taps`) with the
    /// normalised weights of inputs `lo .. lo + raw_taps` and returns `lo`, which may lie
    /// outside the input; such taps are folded onto the nearest edge sample.
    pub(crate) fn build(
        in_len: usize,
        out_len: usize,
        raw_taps: usize,
        rule: IntRule,
        mut raw: impl FnMut(usize, &mut [f64]) -> Result<i64, Error>,
    ) -> Result<Table, Error> {
        if in_len == 0 || out_len == 0 || raw_taps == 0 {
            return Err(Error::new("reduce", "empty axis"));
        }
        let taps = raw_taps.min(in_len);
        let cells = out_len
            .checked_mul(taps)
            .ok_or_else(|| Error::new("reduce", "weight table too large"))?;
        let mut t = Table {
            in_len,
            out_len,
            taps,
            start: Vec::with_capacity(out_len),
            wf: vec![0.0; cells],
            wi: vec![0; cells],
            rule,
        };
        let mut buf = vec![0.0f64; raw_taps];
        let last = in_len as i64 - 1;
        for j in 0..out_len {
            let lo = raw(j, &mut buf)?;
            let start = lo.clamp(0, in_len as i64 - taps as i64);
            t.start.push(start as usize);
            let row = j * taps;
            let second = (buf[raw_taps - 1] * FIXED_ONE) as i32;
            for (i, &w) in buf.iter().enumerate() {
                let p = (lo + i as i64).clamp(0, last);
                let at = row + (p - start) as usize;
                t.wf[at] += w;
                t.wi[at] += match (rule, raw_taps, i) {
                    (IntRule::Complement, 2, 0) => FIXED_ONE as i32 - second,
                    (IntRule::Complement, 2, _) => second,
                    _ => (w * FIXED_ONE) as i32,
                };
            }
        }
        Ok(t)
    }
}

/// Normalises `buf` to sum 1; a window whose weights cancel is an error, not a division by 0.
pub(crate) fn normalise(buf: &mut [f64]) -> Result<(), Error> {
    let sum: f64 = buf.iter().sum();
    if !sum.is_finite() || sum.abs() <= 1e-12 {
        return Err(Error::new("reduce", "degenerate kernel window"));
    }
    for w in buf.iter_mut() {
        *w /= sum;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_out_of_range_taps_onto_the_edge() {
        let t = Table::build(5, 1, 4, IntRule::Truncate, |_, b| {
            b.copy_from_slice(&[0.125, 0.375, 0.375, 0.125]);
            Ok(-1)
        })
        .unwrap();
        assert_eq!(t.start, [0]);
        assert_eq!(&t.wf[..], &[0.5, 0.375, 0.125, 0.0]);
        assert_eq!(&t.wi[..], &[2048, 1536, 512, 0]);
    }

    #[test]
    fn short_inputs_shrink_the_window() {
        let t = Table::build(2, 1, 4, IntRule::Truncate, |_, b| {
            b.copy_from_slice(&[0.25; 4]);
            Ok(-1)
        })
        .unwrap();
        assert_eq!(t.taps, 2);
        assert_eq!(&t.wf[..], &[0.5, 0.5]);
    }

    #[test]
    fn integer_weights_truncate_toward_zero() {
        let t = Table::build(3, 1, 3, IntRule::Truncate, |_, b| {
            b.copy_from_slice(&[0.27273, 0.63636, 0.09091]);
            Ok(0)
        })
        .unwrap();
        assert_eq!(&t.wi[..], &[1117, 2606, 372]);
        let neg = Table::build(1, 1, 1, IntRule::Truncate, |_, b| {
            b[0] = -0.0901;
            Ok(0)
        })
        .unwrap();
        assert_eq!(neg.wi[0], -369);
    }

    #[test]
    fn complement_rule_keeps_the_sum() {
        let t = Table::build(4, 1, 2, IntRule::Complement, |_, b| {
            b.copy_from_slice(&[0.34615, 0.65385]);
            Ok(1)
        })
        .unwrap();
        assert_eq!(&t.wi[..2], &[4096 - 2678, 2678]);
    }

    #[test]
    fn phase_rounds_to_sixty_fourths() {
        assert_eq!(Phase::Sixtyfourth.apply(1.0 / 6.0), 11.0 / 64.0);
        assert_eq!(Phase::Exact.apply(1.0 / 6.0), 1.0 / 6.0);
    }

    #[test]
    fn cancelling_window_is_an_error() {
        let mut b = [0.5, -0.5];
        assert!(normalise(&mut b).is_err());
    }
}
