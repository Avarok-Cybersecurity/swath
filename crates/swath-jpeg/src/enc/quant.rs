//! Quantisation (T.81 A.3.4) with the Annex K example tables scaled by quality. The forward
//! DCT's factor 8 is folded into the divisors, and division is an exact reciprocal multiply.
use crate::tables::{CHROMA_QUANT, LUMA_QUANT, ZIGZAG};

use super::blocks::Block;

/// Quality scaling of a base table (the widely documented IJG rule): percentage `5000 / q`
/// below 50, else `200 − 2q`; entries rounded, clamped to 1..=255 for 8-bit baseline.
pub(crate) fn scaled(base: &[u8; 64], quality: u32) -> [u8; 64] {
    let pct = if quality < 50 {
        5000 / quality
    } else {
        200 - 2 * quality
    };
    core::array::from_fn(|i| ((u32::from(base[i]) * pct + 50) / 100).clamp(1, 255) as u8)
}

/// Largest magnitude written: DC ±1024 (|DC| ≤ 1024 keeps differences within ±2047), AC ±1023.
const LIMIT: [u16; 64] = {
    let mut l = [1023; 64];
    l[0] = 1024;
    l
};

/// Division of `n < 2^15` by `d = 8·Q` as `((n · mul) >> 16) >> shift`, exact for every
/// such `n` (Granlund & Montgomery 1994, Thm 4.2: `mul = ⌈2^(15+ℓ)/d⌉`, `ℓ = ⌈log2 d⌉`).
/// `2^15 ≤ mul < 2^16` and `ℓ ≥ 3`, so every step stays in 16-bit lanes but the product.
#[derive(Clone, Copy)]
struct Divisors {
    half: [u16; 64],
    mul: [u16; 64],
    shift: [u16; 64],
}

impl Divisors {
    fn new(table: &[u8; 64]) -> Self {
        let d = |n: usize| 8 * u32::from(table[n]);
        let l = |n: usize| 32 - (d(n) - 1).leading_zeros();
        Self {
            half: core::array::from_fn(|n| (d(n) / 2) as u16),
            mul: core::array::from_fn(|n| (1u32 << (15 + l(n))).div_ceil(d(n)) as u16),
            shift: core::array::from_fn(|n| (l(n) - 1) as u16),
        }
    }

    #[inline(always)]
    fn divide(&self, n: usize, x: u16) -> u16 {
        ((u32::from(x) * u32::from(self.mul[n])) >> 16) as u16 >> self.shift[n]
    }
}

/// Both table sets, ready for the coefficient loop.
pub(crate) struct Quant {
    /// DQT payloads: the tables in zig-zag order.
    pub(crate) zigzag: [[u8; 64]; 2],
    /// Natural order.
    div: [Divisors; 2],
}

impl Quant {
    /// The tables for `quality` 1..=100: set 0 luminance (K.1), set 1 chrominance (K.2).
    pub(crate) fn new(quality: u32) -> Self {
        let natural = [scaled(&LUMA_QUANT, quality), scaled(&CHROMA_QUANT, quality)];
        Self {
            zigzag: natural.map(|t| core::array::from_fn(|z| t[ZIGZAG[z] as usize])),
            div: natural.map(|t| Divisors::new(&t)),
        }
    }

    /// Quantises the DCT output `dct` (natural order, scaled by 8) into `out` (zig-zag
    /// order): `|x| / 8Q` rounded half away from zero, sign restored, clamped to [`LIMIT`].
    #[inline(always)]
    pub(crate) fn quantise(&self, set: usize, dct: &[[i16; 8]; 8], out: &mut Block) {
        let d = &self.div[set];
        let mut q = [0i16; 64];
        for (n, (q, &x)) in q.iter_mut().zip(dct.as_flattened()).enumerate() {
            let v = d.divide(n, x.unsigned_abs() + d.half[n]).min(LIMIT[n]) as i16;
            *q = if x < 0 { -v } else { v };
        }
        *out = zigzag(&q);
    }
}

/// `q` reordered by [`ZIGZAG`], spelt out so that the compiler sees a constant shuffle.
#[inline(always)]
#[rustfmt::skip]
fn zigzag(q: &[i16; 64]) -> Block {
    [
        q[0], q[1], q[8], q[16], q[9], q[2], q[3], q[10], q[17], q[24], q[32], q[25], q[18],
        q[11], q[4], q[5], q[12], q[19], q[26], q[33], q[40], q[48], q[41], q[34], q[27], q[20],
        q[13], q[6], q[7], q[14], q[21], q[28], q[35], q[42], q[49], q[56], q[57], q[50], q[43],
        q[36], q[29], q[22], q[15], q[23], q[30], q[37], q[44], q[51], q[58], q[59], q[52], q[45],
        q[38], q[31], q[39], q[46], q[53], q[60], q[61], q[54], q[47], q[55], q[62], q[63],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_50_is_the_annex_k_table() {
        assert_eq!(scaled(&LUMA_QUANT, 50), LUMA_QUANT);
        assert_eq!(scaled(&CHROMA_QUANT, 50), CHROMA_QUANT);
    }

    #[test]
    fn quality_scaling_follows_the_ijg_rule() {
        assert_eq!(scaled(&LUMA_QUANT, 100), [1; 64]);
        let q75 = scaled(&LUMA_QUANT, 75);
        assert_eq!(&q75[..4], &[8, 6, 5, 8]);
        let q10 = scaled(&LUMA_QUANT, 10);
        assert_eq!(q10[0], 80);
        assert_eq!(scaled(&LUMA_QUANT, 1), [255; 64]);
        let q25 = scaled(&CHROMA_QUANT, 25);
        assert_eq!(q25[0], 34);
    }

    #[test]
    fn the_spelt_out_zigzag_is_the_table() {
        let natural: [i16; 64] = core::array::from_fn(|n| n as i16);
        assert_eq!(zigzag(&natural), ZIGZAG.map(i16::from));
    }

    #[test]
    fn dqt_tables_are_in_zigzag_order() {
        let q = Quant::new(50);
        assert_eq!(q.zigzag[0][..6], [16, 11, 12, 14, 12, 10]);
    }

    #[test]
    fn the_reciprocal_is_exact_division_for_every_divisor_and_numerator() {
        for q in 1..=255u8 {
            let div = Divisors::new(&[q; 64]);
            let d = 8 * u16::from(q);
            for n in 0..1u16 << 15 {
                assert_eq!(div.divide(0, n), n / d, "{n} / {d}");
            }
        }
    }

    #[test]
    fn rounds_half_away_from_zero_and_clamps() {
        let q = Quant::new(50);
        let mut out = [0i16; 64];
        let dc = |x: i16| {
            core::array::from_fn(|v| core::array::from_fn(|u| if u + v == 0 { x } else { 0 }))
        };
        for (x, expect) in [
            (8 * 16 * 5 / 2, 3),
            (-8 * 16 * 5 / 2, -3),
            (8 * 16 * 5 / 2 - 1, 2),
        ] {
            q.quantise(0, &dc(x), &mut out);
            assert_eq!(out[0], expect, "{x}");
        }
        let q = Quant::new(100);
        q.quantise(0, &dc(-8 * 1100), &mut out);
        assert_eq!(out[0], -1024);
        let mut ac = [[0; 8]; 8];
        ac[7][7] = 8 * 2000;
        q.quantise(0, &ac, &mut out);
        assert_eq!((out[0], out[63]), (0, 1023));
    }
}
