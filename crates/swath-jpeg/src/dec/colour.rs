//! Colour models of the stored components and their conversion to the output bands.
//! YCbCr → RGB per JFIF 1.02 (CCIR 601 with full-range 8-bit samples), in 16.16 fixed point.
use super::frame::Frame;

/// How the stored components are to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourModel {
    /// One grey component.
    Grey,
    /// JFIF YCbCr, output as RGB.
    YCbCr,
    /// RGB stored as is (Adobe transform 0, or component ids `R`, `G`, `B`).
    Rgb,
    /// CMYK stored as is (Adobe transform 0 or no Adobe marker).
    Cmyk,
    /// YCCK (Adobe transform 2): YCbCr-coded inverse CMY plus K.
    Ycck,
}

impl ColourModel {
    /// The model T.81's companions define for `frame`: JFIF for 1 and 3 components, the Adobe
    /// APP14 transform flag, and component ids `RGB` when neither marker says otherwise.
    pub(crate) fn of(frame: &Frame, jfif: bool, adobe: Option<u8>) -> Self {
        match frame.comps.len() {
            1 => Self::Grey,
            3 if jfif => Self::YCbCr,
            3 => match adobe {
                Some(0) => Self::Rgb,
                Some(_) => Self::YCbCr,
                None if frame.comps.iter().map(|c| c.id).eq(*b"RGB") => Self::Rgb,
                None => Self::YCbCr,
            },
            _ if adobe == Some(2) => Self::Ycck,
            _ => Self::Cmyk,
        }
    }

    /// Output bands.
    pub(crate) fn bands(self) -> usize {
        match self {
            Self::Grey => 1,
            Self::YCbCr | Self::Rgb => 3,
            Self::Cmyk | Self::Ycck => 4,
        }
    }
}

const ONE_HALF: i32 = 1 << 15;
const CR_R: i32 = 91_881; // 1.402
const CB_G: i32 = 22_554; // 0.344136
const CR_G: i32 = 46_802; // 0.714136
const CB_B: i32 = 116_130; // 1.772

#[inline(always)]
fn clamp(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// One pixel; `cb` and `cr` are samples (0..=255).
#[inline(always)]
fn ycc(y: u8, cb: i32, cr: i32) -> [u8; 3] {
    let (y, cb, cr) = (y as i32, cb - 128, cr - 128);
    [
        clamp(y + ((CR_R * cr + ONE_HALF) >> 16)),
        clamp(y + ((-CB_G * cb - CR_G * cr + ONE_HALF) >> 16)),
        clamp(y + ((CB_B * cb + ONE_HALF) >> 16)),
    ]
}

/// Pixels per step of the vectorised conversions.
const L: usize = 16;

/// `L` pixels of YCbCr → interleaved RGB (`out` is `3 · L` long), exactly [`ycc`]: each factor
/// is split into a multiple of 2¹⁶ and a remainder below 2¹⁵ (1.402 = 1 + 26345/2¹⁶,
/// 1.772 = 2 − 14942/2¹⁶, 0.714136 = 1 − 18734/2¹⁶), so the products fit 16 × 16 → 32-bit
/// multiplies and the sums 16-bit lanes; then one interleaving store.
#[inline(always)]
fn ycc_lanes(y: &[u8; L], cb: &[u8; L], cr: &[u8; L], out: &mut [u8]) {
    let (mut r, mut g, mut b) = ([0u8; L], [0u8; L], [0u8; L]);
    for i in 0..L {
        let (yy, u, v) = (y[i] as i16, cb[i] as i16 - 128, cr[i] as i16 - 128);
        let tr = ((CR_R - (1 << 16)) * v as i32 + ONE_HALF) >> 16;
        let tg = (((1 << 16) - CR_G) * v as i32 - CB_G * u as i32 + ONE_HALF) >> 16;
        let tb = ((CB_B - (2 << 16)) * u as i32 + ONE_HALF) >> 16;
        r[i] = (yy + v + tr as i16).clamp(0, 255) as u8;
        g[i] = (yy - v + tg as i16).clamp(0, 255) as u8;
        b[i] = (yy + 2 * u + tb as i16).clamp(0, 255) as u8;
    }
    for (i, o) in out.chunks_exact_mut(3).take(L).enumerate() {
        o.copy_from_slice(&[r[i], g[i], b[i]]);
    }
}

/// YCbCr → interleaved RGB.
pub(crate) fn ycc_row(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
    let n = (out.len() / 3).min(y.len()).min(cb.len()).min(cr.len());
    let (y, cb, cr, out) = (&y[..n], &cb[..n], &cr[..n], &mut out[..3 * n]);
    let groups = out
        .chunks_exact_mut(3 * L)
        .zip(y.chunks_exact(L))
        .zip(cb.chunks_exact(L).zip(cr.chunks_exact(L)));
    for ((o, y), (b, r)) in groups {
        if let (Ok(y), Ok(b), Ok(r)) = (y.try_into(), b.try_into(), r.try_into()) {
            ycc_lanes(y, b, r, o);
        }
    }
    let full = n / L * L;
    for (i, o) in out[full * 3..].chunks_exact_mut(3).enumerate() {
        o.copy_from_slice(&ycc(y[full + i], cb[full + i] as i32, cr[full + i] as i32));
    }
}

/// Converts one row. `rows[c]` is component `c`'s upsampled row; `out` holds `bands` samples
/// per pixel. `invert` flips every CMYK/YCCK output sample (Adobe writes CMYK inverted, and
/// libvips inverts every 4-component JPEG on load).
pub(crate) fn convert(model: ColourModel, rows: &[&[u8]], out: &mut [u8], invert: bool) {
    match model {
        ColourModel::Grey => out.copy_from_slice(&rows[0][..out.len()]),
        ColourModel::YCbCr => ycc_row(rows[0], rows[1], rows[2], out),
        ColourModel::Rgb => {
            for (((o, &r), &g), &b) in out
                .chunks_exact_mut(3)
                .zip(rows[0])
                .zip(rows[1])
                .zip(rows[2])
            {
                o.copy_from_slice(&[r, g, b]);
            }
        }
        ColourModel::Cmyk | ColourModel::Ycck => {
            let flip = if invert { 0xFF } else { 0 };
            let it = out
                .chunks_exact_mut(4)
                .zip(rows[0])
                .zip(rows[1])
                .zip(rows[2])
                .zip(rows[3]);
            for ((((o, &a), &b), &c), &k) in it {
                let cmy = if model == ColourModel::Ycck {
                    let [r, g, b] = ycc(a, b as i32, c as i32);
                    [255 - r, 255 - g, 255 - b]
                } else {
                    [a, b, c]
                };
                o.copy_from_slice(&[cmy[0] ^ flip, cmy[1] ^ flip, cmy[2] ^ flip, k ^ flip]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ycc_matches_the_jfif_equations() {
        for (y, cb, cr) in [
            (0u8, 128u8, 128u8),
            (255, 128, 128),
            (100, 30, 200),
            (200, 250, 10),
            (81, 90, 240),
        ] {
            let got = ycc(y, cb as i32, cr as i32);
            let (yf, cbf, crf) = (y as f64, cb as f64 - 128.0, cr as f64 - 128.0);
            let want = [
                yf + 1.402 * crf,
                yf - 0.344136 * cbf - 0.714136 * crf,
                yf + 1.772 * cbf,
            ];
            for (g, w) in got.iter().zip(want) {
                let w = w.clamp(0.0, 255.0);
                assert!(
                    (*g as f64 - w).abs() <= 0.5 + 1e-9,
                    "{y} {cb} {cr}: {got:?} vs {want:?}"
                );
            }
        }
    }

    #[test]
    fn sixteen_lane_conversion_equals_the_pixel_formula() {
        let mut out = [0u8; 3 * L];
        for y in [0u8, 1, 77, 128, 200, 254, 255] {
            for cb in 0..=255u8 {
                let crs: [u8; L] = core::array::from_fn(|i| i as u8);
                for hi in 0..16u8 {
                    let cr = crs.map(|c| c + 16 * hi);
                    ycc_lanes(&[y; L], &[cb; L], &cr, &mut out);
                    for (px, &c) in out.chunks_exact(3).zip(&cr) {
                        assert_eq!(px, ycc(y, cb as i32, c as i32), "{y} {cb} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn rows_interleave_and_cmyk_inverts_on_request() {
        let (a, b, c, d) = ([1u8, 2], [3u8, 4], [5u8, 6], [7u8, 8]);
        let mut out = [0u8; 6];
        convert(ColourModel::Rgb, &[&a, &b, &c], &mut out, false);
        assert_eq!(out, [1, 3, 5, 2, 4, 6]);
        let mut out = [0u8; 8];
        convert(ColourModel::Cmyk, &[&a, &b, &c, &d], &mut out, true);
        assert_eq!(out, [254, 252, 250, 248, 253, 251, 249, 247]);
        convert(
            ColourModel::Ycck,
            &[&[255, 255], &[128, 128], &[128, 128], &d],
            &mut out,
            false,
        );
        assert_eq!(&out[..4], &[0, 0, 0, 7]);
    }
}
