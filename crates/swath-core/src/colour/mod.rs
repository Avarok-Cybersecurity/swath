//! Colour: `colourspace` between sRGB, b-w, rgb16, grey16, scRGB, XYZ (D65), L*a*b*, LCh and
//! HSV, compatible in behaviour with libvips 8.19 (docs/spec/04-behaviour-ops.md), built on
//! IEC 61966-2-1 and CIE 15.
//!
//! Extra bands (alpha) pass through, rescaled from the source's alpha range to the target's
//! (255, 65535 for 16-bit, 1.0 for scRGB); between sRGB and rgb16 they are shifted like the
//! colour bands.
mod convert;
pub mod hsv;
pub mod lab;
mod space;
pub mod transfer;

use alloc::vec;
use alloc::vec::Vec;

pub(crate) use convert::Converter;
pub(crate) use space::{no_route, source_kind, Space};

use crate::exec::for_each_band;
use crate::ops::sample::{dims, rebuild, Sample};
use crate::{Error, Executor, Image, Interpretation, Pixels};

/// Converts `img`, read as `source`, to `target`.
///
/// Routes as the reference (measured): sRGB ↔ rgb16 shift bits (`x << 8` with the low byte
/// 0xFF for odd x; `x >> 8` back, also from grey16); b-w → sRGB copies the grey; b-w is luminance
/// (Y = 0.2126 R + 0.7152 G + 0.0722 B in linear light) re-encoded with the sRGB curve; grey16
/// likewise at 16 bits; HSV goes through 8-bit sRGB. `Multiband` and `Rgb` sources are read as
/// sRGB (b-w below three bands).
///
/// Errors: `vips_colourspace: no known route from 'a' to 'b'` for multiband, matrix, rgb, cmyk
/// targets and labs, cmyk, matrix sources; LabS targets need signed short samples, which swath
/// does not store.
pub fn colourspace<E: Executor + ?Sized>(
    img: &Image,
    target: Interpretation,
    source: Interpretation,
    exec: &E,
) -> Result<Image, Error> {
    let (w, h, b) = dims(img);
    let src = source_kind(source, b, target)?;
    let dst = space::target_kind(source, target)?;
    if src == dst {
        let mut out = img.clone();
        out.interpretation = dst.interpretation();
        return Ok(out);
    }
    let conv = Converter::new(src, dst, source);
    let out_b = dst.bands() + b.saturating_sub(src.bands());
    let job = Job {
        conv: &conv,
        w,
        in_b: b,
        out_b,
    };
    let pixels = match (img.pixels(), dst.space) {
        (Pixels::U8(v), s) => job.dispatch(exec, v, s),
        (Pixels::U16(v), s) => job.dispatch(exec, v, s),
        (Pixels::F32(v), s) => job.dispatch(exec, v, s),
        (Pixels::F64(v), s) => job.dispatch(exec, v, s),
    };
    rebuild(img, w, h, out_b, dst.interpretation(), pixels)
}

struct Job<'a> {
    conv: &'a Converter,
    w: usize,
    in_b: usize,
    out_b: usize,
}

impl Job<'_> {
    fn dispatch<T: Sample, E: Executor + ?Sized>(
        &self,
        exec: &E,
        src: &[T],
        space: Space,
    ) -> Pixels {
        match space {
            Space::Srgb | Space::Hsv => Pixels::U8(self.run(exec, src)),
            Space::Srgb16 => Pixels::U16(self.run(exec, src)),
            _ => Pixels::F32(self.run(exec, src)),
        }
    }

    fn run<T: Sample, U: Sample, E: Executor + ?Sized>(&self, exec: &E, src: &[T]) -> Vec<U> {
        let (in_b, out_b) = (self.in_b, self.out_b);
        let (cin, cout) = (self.conv.src.bands(), self.conv.dst.bands());
        let mut out = vec![U::default(); src.len() / in_b * out_b];
        let parts = (exec.workers() * 4).max(1);
        for_each_band(exec, &mut out, self.w * out_b, parts, &|first, rows| {
            let base = first * self.w;
            let (mut inp, mut res) = ([0.0f64; 3], [0.0f64; 3]);
            for (i, opx) in rows.chunks_exact_mut(out_b).enumerate() {
                let ipx = &src[(base + i) * in_b..(base + i + 1) * in_b];
                for (d, s) in inp.iter_mut().zip(&ipx[..cin]) {
                    *d = s.to_f64();
                }
                self.conv.colour(&inp[..cin], &mut res[..cout]);
                for (o, &r) in opx[..cout].iter_mut().zip(&res) {
                    *o = U::cast(r);
                }
                for (o, s) in opx[cout..].iter_mut().zip(&ipx[cin..]) {
                    *o = U::cast(self.conv.extra(s.to_f64()));
                }
            }
        });
        out
    }
}
