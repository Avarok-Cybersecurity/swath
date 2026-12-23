//! The sRGB transfer function (IEC 61966-2-1) and the lookup tables built from it.
//!
//! Decoding (code value → linear light) is exact and tabulated for 8 and 16 bits. Encoding
//! (linear → code) follows the reference's measured method: a table of the rounded code value
//! at each of the 256 (or 65536) evenly spaced linear values `i / max`, linearly interpolated,
//! then rounded half up. Fitted black-box against 10⁶ linear values: 4 mismatches at 8 bits
//! (float rounding), ±1 in 0.3% of cases at 16 bits.
use alloc::vec::Vec;

/// Code value in 0..=1 → linear light (IEC 61966-2-1, eq. for R'sRGB).
pub fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        libm::pow((v + 0.055) / 1.055, 2.4)
    }
}

/// Linear light → code value in 0..=1 (IEC 61966-2-1 inverse).
pub fn linear_to_srgb(v: f64) -> f64 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * libm::pow(v, 1.0 / 2.4) - 0.055
    }
}

/// Exact decode table for codes `0..=max`.
pub(crate) fn decode_table(max: u32) -> Vec<f64> {
    (0..=max)
        .map(|i| srgb_to_linear(i as f64 / max as f64))
        .collect()
}

/// Linear light → integer code, the reference's interpolated-table encoder.
pub(crate) struct Encoder {
    max: f64,
    table: Vec<f64>,
}

impl Encoder {
    /// Encoder for codes `0..=max` (255 or 65535).
    pub(crate) fn new(max: u32) -> Self {
        let m = max as f64;
        let table = (0..=max)
            .map(|i| libm::floor(linear_to_srgb(i as f64 / m) * m + 0.5))
            .collect();
        Self { max: m, table }
    }

    /// Encodes `v` (clipped to 0..=1) to a code in `0..=max`, as `f64`.
    #[inline]
    pub(crate) fn encode(&self, v: f64) -> f64 {
        let x = if v > 0.0 { v.min(1.0) * self.max } else { 0.0 };
        let i = (x as usize).min(self.table.len() - 2);
        let t = x - i as f64;
        libm::floor(self.table[i] * (1.0 - t) + self.table[i + 1] * t + 0.5)
    }
}
