//! Per-pixel conversion between two [`Kind`]s, through sRGB codes or linear light.
use alloc::vec::Vec;

use super::hsv::{hsv_to_rgb, rgb_to_hsv};
use super::lab::{invert, lab_to_lch, lab_to_xyz, lch_to_lab, mul, xyz_to_lab, RGB_TO_XYZ};
use super::space::{Kind, Space};
use super::transfer::{decode_table, srgb_to_linear, Encoder};
use crate::ops::pixel::default_max_alpha;
use crate::Interpretation;

/// A pixel in transit: either sRGB 8-bit codes or linear light; `grey` when all three are one
/// grey value.
#[derive(Clone, Copy)]
struct Mid {
    codes: bool,
    v: [f64; 3],
    grey: bool,
}

/// How extra (alpha) bands are carried.
#[derive(Clone, Copy, PartialEq)]
enum AlphaRule {
    /// Multiply by the ratio of the two interpretations' alpha maxima.
    Scale(f64),
    /// 8 → 16 bits by the reference's shift (`x << 8`, low byte 0xFF for odd x).
    Widen,
    /// 16 → 8 bits by `x >> 8`.
    Narrow,
}

/// Converts pixels from one kind to another. Tables are built once per conversion.
pub(crate) struct Converter {
    pub src: Kind,
    pub dst: Kind,
    dec8: Vec<f64>,
    dec16: Vec<f64>,
    enc8: Option<Encoder>,
    enc16: Option<Encoder>,
    xyz_to_rgb: [[f64; 3]; 3],
    alpha: AlphaRule,
}

impl Converter {
    /// A converter from `src` (whose image is interpreted as `src_interp`) to `dst`.
    pub(crate) fn new(src: Kind, dst: Kind, src_interp: Interpretation) -> Self {
        let wide_dst = dst.space == Space::Srgb16;
        let alpha = match (src.space, dst.space) {
            (Space::Srgb, Space::Srgb16) if !dst.grey => AlphaRule::Widen,
            (Space::Srgb16, Space::Srgb | Space::Hsv) if !dst.grey => AlphaRule::Narrow,
            _ => AlphaRule::Scale(
                default_max_alpha(dst.interpretation()) / default_max_alpha(src_interp),
            ),
        };
        let needs8 = matches!(dst.space, Space::Srgb | Space::Hsv);
        Self {
            src,
            dst,
            dec8: if src.space == Space::Srgb || src.space == Space::Hsv {
                decode_table(255)
            } else {
                Vec::new()
            },
            dec16: if src.space == Space::Srgb16 {
                decode_table(65535)
            } else {
                Vec::new()
            },
            enc8: needs8.then(|| Encoder::new(255)),
            enc16: wide_dst.then(|| Encoder::new(65535)),
            xyz_to_rgb: invert(&RGB_TO_XYZ),
            alpha,
        }
    }

    /// Converts one pixel's colour bands `inp` into `out` (1 or 3 values in output units).
    #[inline]
    pub(crate) fn colour(&self, inp: &[f64], out: &mut [f64]) {
        let mid = self.decode(inp);
        self.encode(mid, out);
    }

    /// One extra band, already widened to `f64`.
    #[inline]
    pub(crate) fn extra(&self, v: f64) -> f64 {
        match self.alpha {
            AlphaRule::Scale(s) => v * s,
            AlphaRule::Widen => crate::ops::pixel::widen_shift(v as u8) as f64,
            AlphaRule::Narrow => libm::floor(v / 256.0),
        }
    }

    /// The source pixel as L*a*b*.
    #[inline]
    pub(crate) fn to_lab(&self, inp: &[f64]) -> [f64; 3] {
        let lin = self.linear(self.decode(inp));
        xyz_to_lab(mul(&RGB_TO_XYZ, lin.v).map(|c| c * 100.0))
    }

    /// L* of the source pixel (the first component of [`Self::to_lab`], computed alone).
    #[inline]
    pub(crate) fn l_star(&self, inp: &[f64]) -> f64 {
        let lin = self.linear(self.decode(inp));
        super::lab::y_to_l(mul(&RGB_TO_XYZ, lin.v)[1] * 100.0)
    }

    /// Encodes an L*a*b* value into the destination kind.
    #[inline]
    pub(crate) fn encode_lab(&self, lab: [f64; 3], out: &mut [f64]) {
        let rgb = mul(&self.xyz_to_rgb, lab_to_xyz(lab).map(|c| c / 100.0));
        self.encode(
            Mid {
                codes: false,
                v: rgb,
                grey: false,
            },
            out,
        );
    }

    fn decode(&self, p: &[f64]) -> Mid {
        let grey = self.src.grey;
        let v = if grey { [p[0]; 3] } else { [p[0], p[1], p[2]] };
        let lin = |v: [f64; 3]| Mid {
            codes: false,
            v,
            grey,
        };
        match self.src.space {
            Space::Srgb => Mid {
                codes: true,
                v,
                grey,
            },
            Space::Srgb16
                if matches!(self.dst.space, Space::Srgb | Space::Hsv) && !self.dst.grey =>
            {
                Mid {
                    codes: true,
                    v: v.map(|c| libm::floor(c / 256.0)),
                    grey,
                }
            }
            Space::Srgb16 => lin(v.map(|c| lookup(&self.dec16, c, 65535.0))),
            Space::Linear => lin(v),
            Space::Xyz => lin(mul(&self.xyz_to_rgb, v.map(|c| c / 100.0))),
            Space::Lab => lin(mul(&self.xyz_to_rgb, lab_to_xyz(v).map(|c| c / 100.0))),
            Space::Lch => lin(mul(
                &self.xyz_to_rgb,
                lab_to_xyz(lch_to_lab(v)).map(|c| c / 100.0),
            )),
            Space::Hsv => Mid {
                codes: true,
                v: hsv_to_rgb(v).map(libm::trunc),
                grey: false,
            },
        }
    }

    fn linear(&self, m: Mid) -> Mid {
        if m.codes {
            Mid {
                codes: false,
                v: m.v.map(|c| lookup(&self.dec8, c, 255.0)),
                grey: m.grey,
            }
        } else {
            m
        }
    }

    fn encode(&self, m: Mid, out: &mut [f64]) {
        let (enc8, enc16) = (self.enc8.as_ref(), self.enc16.as_ref());
        match (self.dst.space, self.dst.grey) {
            (Space::Srgb, false) if m.codes => out[..3].copy_from_slice(&m.v),
            (Space::Srgb16, false) if m.codes => {
                for (o, &c) in out.iter_mut().zip(&m.v) {
                    *o = crate::ops::pixel::widen_shift(c as u8) as f64;
                }
            }
            (Space::Hsv, _) if m.codes => {
                out[..3].copy_from_slice(&rgb_to_hsv(m.v).map(libm::trunc))
            }
            (Space::Hsv, _) => {
                let codes = self.linear(m).v.map(|c| enc8.map_or(0.0, |e| e.encode(c)));
                out[..3].copy_from_slice(&rgb_to_hsv(codes).map(libm::trunc));
            }
            _ => {
                let l = self.linear(m);
                let y = if l.grey {
                    l.v[0]
                } else {
                    mul(&RGB_TO_XYZ, l.v)[1]
                };
                match (self.dst.space, self.dst.grey) {
                    (Space::Srgb, true) => out[0] = enc8.map_or(0.0, |e| e.encode(y)),
                    (Space::Srgb, false) => {
                        fill(out, l.v.map(|c| enc8.map_or(0.0, |e| e.encode(c))))
                    }
                    (Space::Srgb16, true) => out[0] = enc16.map_or(0.0, |e| e.encode(y)),
                    (Space::Srgb16, false) => {
                        fill(out, l.v.map(|c| enc16.map_or(0.0, |e| e.encode(c))))
                    }
                    (Space::Linear, _) => fill(out, l.v),
                    (space, _) => {
                        let xyz = mul(&RGB_TO_XYZ, l.v).map(|c| c * 100.0);
                        fill(
                            out,
                            match space {
                                Space::Xyz => xyz,
                                Space::Lab => xyz_to_lab(xyz),
                                _ => lab_to_lch(xyz_to_lab(xyz)),
                            },
                        );
                    }
                }
            }
        }
    }
}

#[inline]
fn fill(out: &mut [f64], v: [f64; 3]) {
    out[..3].copy_from_slice(&v);
}

/// Table lookup for whole codes, the exact curve otherwise (float images in a code space).
#[inline]
fn lookup(table: &[f64], c: f64, max: f64) -> f64 {
    match table.get(c as usize) {
        Some(&v) if c >= 0.0 && c == libm::floor(c) => v,
        _ => srgb_to_linear(c / max),
    }
}
