//! Converting an image's samples to the 8- or 16-bit range a file stores, by the reference
//! library's measured rules (probes recorded in `tests/png_save.rs` and
//! `tests/differential.rs`). "Grey" means 1 or 2 bands, "colour" 3 or 4; for ushort the
//! interpretation decides whether values are 16-bit-range (`wide`) or 8-bit-range:
//!
//! | ushort, interpretation | wide? |
//! |---|---|
//! | grey, `b-w` | no |
//! | grey, anything else | yes |
//! | colour, `rgb16` / `grey16` / `multiband` | yes |
//! | colour, anything else | no |
//!
//! - to 8 bits: uchar as is; wide ushort shifted right by 8; other ushort clipped to 255;
//!   float and double truncated toward zero and clipped to 0..=255.
//! - to 16 bits: grey wide ushort and colour `rgb16` or `b-w` ushort as is; everything else is first
//!   taken to 8 bits as above, then widened: grey `v × 257`, colour `v × 256 + 255·(v & 1)`
//!   (measured over 0..=255: 1 → 511, 2 → 512, 255 → 65535).
//!
//! Work is split into row bands on the executor; every sample maps independently.
use swath_core::exec::for_each_band;
use swath_core::{Executor, Image, Interpretation, Pixels};

fn is_grey(image: &Image) -> bool {
    image.bands() < 3
}

fn is_wide(image: &Image) -> bool {
    use Interpretation::{Grey16, Multiband, Rgb16, BW};
    match (is_grey(image), image.interpretation) {
        (true, BW) => false,
        (true, _) => true,
        (false, Rgb16 | Grey16 | Multiband) => true,
        (false, _) => false,
    }
}

fn float_to_u8(v: f64) -> u8 {
    if v.is_nan() || v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v as u8
    }
}

fn map_into<S: Sync, T: Send + Copy + Default>(
    src: &[S],
    exec: &dyn Executor,
    row_len: usize,
    f: &(dyn Fn(&S) -> T + Sync),
) -> Vec<T> {
    let mut out = vec![T::default(); src.len()];
    let parts = exec.workers();
    for_each_band(exec, &mut out, row_len, parts, &|first_row, rows| {
        let start = first_row * row_len;
        let n = rows.len();
        for (o, s) in rows.iter_mut().zip(&src[start..start + n]) {
            *o = f(s);
        }
    });
    out
}

/// The image's samples in 0..=255.
pub(crate) fn to_u8(image: &Image, exec: &dyn Executor) -> Vec<u8> {
    let row = image.row_len();
    match image.pixels() {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) if is_wide(image) => map_into(v, exec, row, &|s| (s >> 8) as u8),
        Pixels::U16(v) => map_into(v, exec, row, &|s| (*s).min(255) as u8),
        Pixels::F32(v) => map_into(v, exec, row, &|s| float_to_u8(f64::from(*s))),
        Pixels::F64(v) => map_into(v, exec, row, &|s| float_to_u8(*s)),
    }
}

/// The image's samples in 0..=65535.
pub(crate) fn to_u16(image: &Image, exec: &dyn Executor) -> Vec<u16> {
    let keep = match image.pixels() {
        Pixels::U16(v) if is_grey(image) && is_wide(image) => Some(v),
        Pixels::U16(v)
            if !is_grey(image)
                && matches!(
                    image.interpretation,
                    Interpretation::Rgb16 | Interpretation::BW
                ) =>
        {
            Some(v)
        }
        _ => None,
    };
    if let Some(v) = keep {
        return v.clone();
    }
    let eight = to_u8(image, exec);
    let widen: fn(&u8) -> u16 = if is_grey(image) {
        |&v| u16::from(v) * 257
    } else {
        |&v| u16::from(v) * 256 + 255 * u16::from(v & 1)
    };
    map_into(&eight, exec, image.row_len(), &widen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use swath_core::Sequential;

    fn img(bands: u32, interp: Interpretation, px: Pixels) -> Image {
        let n = px.len() as u32 / bands;
        Image::new(n, 1, bands, interp, px).unwrap()
    }

    #[test]
    fn eight_bit_rules() {
        let rgb16 = img(3, Interpretation::Rgb16, Pixels::U16(vec![300, 65535, 0]));
        assert_eq!(to_u8(&rgb16, &Sequential), [1, 255, 0]);
        let srgb16 = img(3, Interpretation::Srgb, Pixels::U16(vec![300, 7, 0]));
        assert_eq!(to_u8(&srgb16, &Sequential), [255, 7, 0]);
        let grey = img(1, Interpretation::Srgb, Pixels::U16(vec![301]));
        assert_eq!(to_u8(&grey, &Sequential), [1]);
        let bw = img(1, Interpretation::BW, Pixels::U16(vec![301]));
        assert_eq!(to_u8(&bw, &Sequential), [255]);
        let f = img(
            1,
            Interpretation::BW,
            Pixels::F32(vec![100.6, -3.0, 300.0, f32::NAN]),
        );
        assert_eq!(to_u8(&f, &Sequential), [100, 0, 255, 0]);
    }

    #[test]
    fn sixteen_bit_rules() {
        let srgb = img(4, Interpretation::Srgb, Pixels::U8(vec![200, 201, 1, 255]));
        assert_eq!(to_u16(&srgb, &Sequential), [51200, 51711, 511, 65535]);
        let bw = img(2, Interpretation::BW, Pixels::U8(vec![201, 255]));
        assert_eq!(to_u16(&bw, &Sequential), [51657, 65535]);
        let srgb16 = img(3, Interpretation::Srgb, Pixels::U16(vec![300, 241, 28]));
        assert_eq!(to_u16(&srgb16, &Sequential), [65535, 61951, 7168]);
        let multi = img(4, Interpretation::Multiband, Pixels::U16(vec![301; 4]));
        assert_eq!(to_u16(&multi, &Sequential), [511; 4]);
        let grey = img(1, Interpretation::Srgb, Pixels::U16(vec![301]));
        assert_eq!(to_u16(&grey, &Sequential), [301]);
    }
}
