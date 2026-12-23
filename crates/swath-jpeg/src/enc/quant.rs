//! Quantisation (T.81 A.3.4) with the Annex K example tables scaled by quality, and the AAN
//! output scale folded into the divisors.
use crate::tables::{CHROMA_QUANT, LUMA_QUANT, ZIGZAG};

use super::blocks::Block;
use super::fdct;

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

/// Divisors of both table sets, ready for the coefficient loop.
pub(crate) struct Quant {
    /// DQT payloads: the tables in zig-zag order.
    pub(crate) zigzag: [[u8; 64]; 2],
    /// `1 / (Q[k] · AAN scale[k])`, zig-zag order.
    recip: [[f32; 64]; 2],
}

impl Quant {
    /// The tables for `quality` 1..=100: set 0 luminance (K.1), set 1 chrominance (K.2).
    pub(crate) fn new(quality: u32) -> Self {
        let natural = [scaled(&LUMA_QUANT, quality), scaled(&CHROMA_QUANT, quality)];
        let zigzag = natural.map(|t| core::array::from_fn(|z| t[ZIGZAG[z] as usize]));
        let recip = natural.map(|t| {
            core::array::from_fn(|z| {
                let n = ZIGZAG[z] as usize;
                1.0 / (f32::from(t[n]) * fdct::scale(n / 8, n % 8))
            })
        });
        Self { zigzag, recip }
    }

    /// Quantises the AAN output `dct` (natural order) into `out` (zig-zag order), rounding
    /// half away from zero. Values are clamped to the 8-bit baseline ranges (DC ±2047 after
    /// differencing is guaranteed by |DC| ≤ 1024, AC ±1023).
    #[inline(always)]
    pub(crate) fn quantise(&self, set: usize, dct: &[f32; 64], out: &mut Block) {
        let recip = &self.recip[set];
        for z in 0..64 {
            let x = dct[ZIGZAG[z] as usize] * recip[z];
            let r = if x >= 0.0 { x + 0.5 } else { x - 0.5 };
            out[z] = (r as i32).clamp(-1023, 1023) as i16;
        }
        let x = dct[0] * recip[0];
        out[0] = ((if x >= 0.0 { x + 0.5 } else { x - 0.5 }) as i32).clamp(-1024, 1024) as i16;
    }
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
    fn dqt_tables_are_in_zigzag_order() {
        let q = Quant::new(50);
        assert_eq!(q.zigzag[0][..6], [16, 11, 12, 14, 12, 10]);
    }

    #[test]
    fn quantises_a_flat_block_to_its_dc_only() {
        let q = Quant::new(100);
        let mut block = [50.0f32; 64];
        fdct::forward(&mut block);
        let mut out = [0i16; 64];
        q.quantise(0, &block, &mut out);
        assert_eq!(out[0], 400);
        assert!(out[1..].iter().all(|&c| c == 0));
        let mut neg = [-128.0f32; 64];
        fdct::forward(&mut neg);
        q.quantise(0, &neg, &mut out);
        assert_eq!(out[0], -1024);
    }

    #[test]
    fn rounds_half_away_from_zero() {
        let q = Quant::new(50);
        let mut out = [0i16; 64];
        let s = fdct::scale(0, 0) * 16.0;
        q.quantise(
            0,
            &core::array::from_fn(|i| if i == 0 { 2.5 * s } else { 0.0 }),
            &mut out,
        );
        assert_eq!(out[0], 3);
        q.quantise(
            0,
            &core::array::from_fn(|i| if i == 0 { -2.5 * s } else { 0.0 }),
            &mut out,
        );
        assert_eq!(out[0], -3);
    }
}
