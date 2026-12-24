//! `conv`: general convolution with a [`Mask`].
use alloc::vec::Vec;
use core::marker::PhantomData;

use super::arith::{ExactInt, ExactU8, Float, Rounded};
use super::conv_u8::conv_u8;
use super::engine::{conv2d, Geom};
use super::mask::Mask;
use crate::ops::sample::{dims, rebuild};
use crate::ops::Precision;
use crate::{Error, Executor, Image, Pixels};

/// Convolves with `mask`: `Σ coefficient · pixel / scale + offset`, same size, copy-extended
/// edges.
///
/// `Precision::Float` outputs float (double for double input), unclamped.
/// `Precision::Integer` keeps uchar and ushort: the division rounds half up, the offset is
/// rounded to the nearest whole number (ties to even) and the result clamps to the format
/// (measured: −11.25 → 0, 39.375 → 39, 420 → 255). Float input stays float.
/// `Precision::Approximate` is not implemented.
///
/// For uchar the reference quantises non-power-of-two scales to fixed point; swath divides
/// exactly, so such masks can differ by ±1 (COMPAT).
pub fn conv<E: Executor + ?Sized>(
    img: &Image,
    mask: &Mask,
    precision: Precision,
    exec: &E,
) -> Result<Image, Error> {
    if precision == Precision::Approximate {
        return Err(Error::new(
            "conv",
            "approximate precision is not implemented",
        ));
    }
    let (w, h, b) = dims(img);
    let g = Geom { w, h, b };
    let mw = mask.width();
    let integer = precision == Precision::Integer;
    let pixels = match img.pixels() {
        Pixels::U8(v) if integer => match narrow(mask) {
            Some((coeffs, arith)) => Pixels::U8(
                conv_u8(exec, v, g, mw, &coeffs, &arith)
                    .unwrap_or_else(|| conv2d(exec, v, g, mw, &coeffs, &arith)),
            ),
            None => integer_path(exec, v, g, mask, 255),
        },
        Pixels::U16(v) if integer => integer_path(exec, v, g, mask, 65535),
        Pixels::U8(v) => Pixels::F32(conv2d(
            exec,
            v,
            g,
            mw,
            &coeffs_f32(mask),
            &float_arith::<u8>(mask),
        )),
        Pixels::U16(v) => Pixels::F32(conv2d(
            exec,
            v,
            g,
            mw,
            &coeffs_f32(mask),
            &float_arith::<u16>(mask),
        )),
        Pixels::F32(v) => Pixels::F32(conv2d(
            exec,
            v,
            g,
            mw,
            &coeffs_f32(mask),
            &float_arith::<f32>(mask),
        )),
        Pixels::F64(v) => {
            let arith = Float::<f64, f64> {
                inv_scale: 1.0 / mask.scale,
                offset: mask.offset,
                _i: PhantomData,
            };
            Pixels::F64(conv2d(exec, v, g, mw, mask.coeffs(), &arith))
        }
    };
    rebuild(img, w, h, b, img.interpretation, pixels)
}

/// The `i32` form of a whole-number mask on uchar, when every sum fits.
pub(super) fn narrow(mask: &Mask) -> Option<(Vec<i32>, ExactU8)> {
    if !(mask.is_integral() && mask.scale > 0.0) {
        return None;
    }
    let wide: Vec<i64> = mask.coeffs().iter().map(|&c| c as i64).collect();
    let arith = ExactU8::fits(&wide, mask.scale as i64, libm::rint(mask.offset) as i64)?;
    Some((wide.iter().map(|&c| c as i32).collect(), arith))
}

fn coeffs_f32(mask: &Mask) -> Vec<f32> {
    mask.coeffs().iter().map(|&c| c as f32).collect()
}

fn float_arith<I>(mask: &Mask) -> Float<I, f32> {
    Float {
        inv_scale: (1.0 / mask.scale) as f32,
        offset: mask.offset as f32,
        _i: PhantomData,
    }
}

/// The two integer formats share this: exact integer arithmetic for whole-number masks with a
/// positive scale, rounded float arithmetic otherwise.
trait IntSample: Copy + Send + Sync + Default {
    fn wrap(v: Vec<Self>) -> Pixels;
}
impl IntSample for u8 {
    fn wrap(v: Vec<u8>) -> Pixels {
        Pixels::U8(v)
    }
}
impl IntSample for u16 {
    fn wrap(v: Vec<u16>) -> Pixels {
        Pixels::U16(v)
    }
}

fn integer_path<T, E>(exec: &E, v: &[T], g: Geom, mask: &Mask, hi: i64) -> Pixels
where
    T: IntSample,
    ExactInt<T>: super::arith::Arith<In = T, Acc = i64, Out = T>,
    Rounded<T>: super::arith::Arith<In = T, Acc = f64, Out = T>,
    E: Executor + ?Sized,
{
    let mw = mask.width();
    if mask.is_integral() && mask.scale > 0.0 {
        let coeffs: Vec<i64> = mask.coeffs().iter().map(|&c| c as i64).collect();
        let offset = libm::rint(mask.offset) as i64;
        let arith = ExactInt::<T> {
            scale: mask.scale as i64,
            offset,
            lo: 0,
            hi,
            _t: PhantomData,
        };
        T::wrap(conv2d(exec, v, g, mw, &coeffs, &arith))
    } else {
        let arith = Rounded::<T> {
            inv_scale: 1.0 / mask.scale,
            offset: mask.offset,
            hi: hi as f64,
            _t: PhantomData,
        };
        T::wrap(conv2d(exec, v, g, mw, mask.coeffs(), &arith))
    }
}
