//! `cast` between the stored band formats.
use alloc::vec::Vec;

use crate::ops::sample::{dims, rebuild, Sample};
use crate::{BandFormat, Error, Image, Pixels};

/// Converts to `format`. Toward an integer format values truncate toward zero and clamp
/// (NaN → 0); toward a float format they convert exactly (or round to nearest `f32`).
///
/// `shift` rescales between integer depths by bit shifts, as the reference does (measured):
/// uchar → ushort is `x << 8`, with the low byte set to 0xFF when `x` is odd
/// (0, 1, 128, 255 → 0, 511, 32768, 65535); ushort → uchar is `x >> 8`. It has no effect when a
/// float format is involved.
pub fn cast(img: &Image, format: BandFormat, shift: bool) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    let pixels = match (img.pixels(), format, shift) {
        (Pixels::U8(v), BandFormat::Ushort, true) => {
            Pixels::U16(v.iter().map(|&x| widen_shift(x)).collect())
        }
        (Pixels::U16(v), BandFormat::Uchar, true) => {
            Pixels::U8(v.iter().map(|&x| (x >> 8) as u8).collect())
        }
        (Pixels::U8(v), f, _) => to(v, f),
        (Pixels::U16(v), f, _) => to(v, f),
        (Pixels::F32(v), f, _) => to(v, f),
        (Pixels::F64(v), f, _) => to(v, f),
    };
    rebuild(img, w, h, b, img.interpretation, pixels)
}

/// uchar → ushort with `shift`.
pub(crate) fn widen_shift(x: u8) -> u16 {
    ((x as u16) << 8) | if x & 1 == 1 { 0xFF } else { 0 }
}

fn to<T: Sample>(src: &[T], format: BandFormat) -> Pixels {
    fn conv<T: Sample, U: Sample>(src: &[T]) -> Vec<U> {
        src.iter().map(|&x| U::cast(x.to_f64())).collect()
    }
    match format {
        BandFormat::Uchar => Pixels::U8(conv(src)),
        BandFormat::Ushort => Pixels::U16(conv(src)),
        BandFormat::Float => Pixels::F32(conv(src)),
        BandFormat::Double => Pixels::F64(conv(src)),
    }
}
