//! `sharpen`: unsharp masking of L* in LabS, keeping format and interpretation.
use alloc::vec;
use alloc::vec::Vec;
use core::marker::PhantomData;

use super::arith::ExactInt;
use super::engine::{separable, Geom};
use super::gaussblur::MAX_TAPS;
use super::mask::gaussmat;
use super::sharpen_curve::{table, D_MIN};
use crate::colour::lab::{lab_to_labs, labs_to_lab};
use crate::colour::{no_route, source_kind, Converter, Space};
use crate::exec::for_each_band;
use crate::ops::sample::{dims, rebuild, Sample};
use crate::ops::Precision;
use crate::{Error, Executor, Image, Interpretation, Pixels};

/// Parameters of [`sharpen`]; the reference defaults are σ 0.5, x1 2, y2 10, y3 20, m1 0, m2 3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sharpen {
    /// Gaussian σ, 0.000001..=10.
    pub sigma: f64,
    /// Flat/jaggy threshold in L*, 0..=1e6.
    pub x1: f64,
    /// Largest brightening in L*, 0..=1e6.
    pub y2: f64,
    /// Largest darkening in L*, 0..=1e6.
    pub y3: f64,
    /// Slope for |d| ≤ x1, 0..=1e6.
    pub m1: f64,
    /// Slope for |d| > x1, 0..=1e6.
    pub m2: f64,
}

/// Sharpens L*: the image goes to LabS (L·327.67 truncated), L is blurred with an integer
/// Gaussian of `sigma` truncated at amplitude 0.1, `d = L − blur(L) + 1` passes through the
/// curve, the result is added to L (clamped to 0..=32767) and the image goes back to its own
/// interpretation and format. Alpha is copied. This reproduces the reference bit for bit on
/// LabS and 8-bit sRGB (measured black box, see the tests).
///
/// Fails with `sharpen: parameter <name> not set` for out-of-range parameters and with
/// `vips_colourspace: no known route from 'labs' to '<interpretation>'` for non-colour images.
pub fn sharpen<E: Executor + ?Sized>(img: &Image, p: &Sharpen, exec: &E) -> Result<Image, Error> {
    check(p)?;
    let interp = img.interpretation;
    if matches!(
        interp,
        Interpretation::Multiband
            | Interpretation::Matrix
            | Interpretation::Rgb
            | Interpretation::Cmyk
            | Interpretation::Labs
    ) {
        return Err(no_route(Interpretation::Labs, interp));
    }
    let (w, h, b) = dims(img);
    let kind = source_kind(interp, b, Interpretation::Labs)?;
    let conv = Converter::new(kind, kind, interp);
    let plan = Plan {
        conv: &conv,
        w,
        b,
        cin: kind.bands(),
        lut: table(p),
    };
    let skip = kind.space == Space::Srgb && matches!(img.pixels(), Pixels::U8(_));
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::U8(plan.run(exec, v, h, p.sigma, skip)?),
        Pixels::U16(v) => Pixels::U16(plan.run(exec, v, h, p.sigma, false)?),
        Pixels::F32(v) => Pixels::F32(plan.run(exec, v, h, p.sigma, false)?),
        Pixels::F64(v) => Pixels::F64(plan.run(exec, v, h, p.sigma, false)?),
    };
    rebuild(img, w, h, b, interp, pixels)
}

fn check(p: &Sharpen) -> Result<(), Error> {
    let fields = [
        ("x1", p.x1),
        ("y2", p.y2),
        ("y3", p.y3),
        ("m1", p.m1),
        ("m2", p.m2),
    ];
    if !(0.000_001..=10.0).contains(&p.sigma) {
        return Err(Error::new("sharpen", "parameter sigma not set"));
    }
    match fields.iter().find(|(_, v)| !(0.0..=1e6).contains(v)) {
        Some((name, _)) => Err(Error::new(
            "sharpen",
            alloc::format!("parameter {name} not set"),
        )),
        None => Ok(()),
    }
}

struct Plan<'a> {
    conv: &'a Converter,
    w: usize,
    b: usize,
    cin: usize,
    lut: Vec<i32>,
}

impl Plan<'_> {
    fn run<T: Sample, E: Executor + ?Sized>(
        &self,
        exec: &E,
        src: &[T],
        h: usize,
        sigma: f64,
        skip: bool,
    ) -> Result<Vec<T>, Error> {
        let (w, b, cin) = (self.w, self.b, self.cin);
        let parts = (exec.workers() * 4).max(1);
        let mut l = vec![0i32; w * h];
        for_each_band(exec, &mut l, w, parts, &|first, rows| {
            let mut inp = [0.0f64; 3];
            for (i, v) in rows.iter_mut().enumerate() {
                let px = &src[(first * w + i) * b..][..cin];
                for (d, s) in inp.iter_mut().zip(px) {
                    *d = s.to_f64();
                }
                *v = lab_to_labs([self.conv.l_star(&inp[..cin]), 0.0, 0.0])[0] as i32;
            }
        });
        let (taps, scale) = gaussmat(sigma, 0.1, Precision::Integer, MAX_TAPS)?;
        let taps: Vec<i64> = taps.iter().map(|&t| t as i64).collect();
        let arith = ExactInt::<i32> {
            scale: scale as i64,
            offset: 0,
            lo: -32768,
            hi: 32767,
            _t: PhantomData,
        };
        let blur = separable(exec, &l, Geom { w, h, b: 1 }, &taps, &arith);
        let mut out = src.to_vec();
        for_each_band(exec, &mut out, w * b, parts, &|first, rows| {
            let (mut inp, mut res) = ([0.0f64; 3], [0.0f64; 3]);
            for (i, opx) in rows.chunks_exact_mut(b).enumerate() {
                let at = first * w + i;
                let y = self.lut[(l[at] - blur[at] + 1 - D_MIN) as usize];
                if y == 0 && skip {
                    continue;
                }
                for (d, s) in inp.iter_mut().zip(&opx[..cin]) {
                    *d = s.to_f64();
                }
                let labs = lab_to_labs(self.conv.to_lab(&inp[..cin]));
                let l2 = (labs[0] as i32 + y).clamp(0, 32767) as i16;
                self.conv
                    .encode_lab(labs_to_lab([l2, labs[1], labs[2]]), &mut res[..cin]);
                for (o, &r) in opx[..cin].iter_mut().zip(&res) {
                    *o = T::cast(r);
                }
            }
        });
        Ok(out)
    }
}
