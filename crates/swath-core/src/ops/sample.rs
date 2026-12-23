//! One trait over the stored sample types, plus helpers shared by the operations.
use alloc::vec::Vec;

use crate::{Error, Image, Interpretation, Pixels};

/// A stored sample type.
pub(crate) trait Sample: Copy + Send + Sync + PartialEq + Default + 'static {
    /// True for `u8` and `u16`.
    const INTEGER: bool;
    /// Largest value of an integer format; `f64::MAX` for floats.
    const MAX: f64;
    /// Widens to `f64`.
    fn to_f64(self) -> f64;
    /// The reference's cast: integers truncate toward zero and clamp, NaN becomes 0.
    fn cast(v: f64) -> Self;
    /// Integers round half up and clamp; floats convert.
    fn round(v: f64) -> Self;
}

macro_rules! int_sample {
    ($t:ty) => {
        impl Sample for $t {
            const INTEGER: bool = true;
            const MAX: f64 = <$t>::MAX as f64;
            #[inline]
            fn to_f64(self) -> f64 {
                self as f64
            }
            #[inline]
            fn cast(v: f64) -> Self {
                v as $t // `as` truncates toward zero, saturates and maps NaN to 0
            }
            #[inline]
            fn round(v: f64) -> Self {
                libm::floor(v + 0.5) as $t
            }
        }
    };
}
int_sample!(u8);
int_sample!(u16);

macro_rules! float_sample {
    ($t:ty) => {
        impl Sample for $t {
            const INTEGER: bool = false;
            const MAX: f64 = f64::MAX;
            #[inline]
            fn to_f64(self) -> f64 {
                self as f64
            }
            #[inline]
            fn cast(v: f64) -> Self {
                v as $t
            }
            #[inline]
            fn round(v: f64) -> Self {
                v as $t
            }
        }
    };
}
float_sample!(f32);
float_sample!(f64);

/// Applies a generic expression to whichever sample vector `$p` holds, keeping the variant.
macro_rules! map_pixels {
    ($p:expr, |$v:ident| $body:expr) => {
        match $p {
            $crate::Pixels::U8($v) => $crate::Pixels::U8($body),
            $crate::Pixels::U16($v) => $crate::Pixels::U16($body),
            $crate::Pixels::F32($v) => $crate::Pixels::F32($body),
            $crate::Pixels::F64($v) => $crate::Pixels::F64($body),
        }
    };
}
pub(crate) use map_pixels;

/// Builds an image with the same metadata as `src`.
pub(crate) fn rebuild(
    src: &Image,
    width: usize,
    height: usize,
    bands: usize,
    interpretation: Interpretation,
    pixels: Pixels,
) -> Result<Image, Error> {
    let dim = |v: usize| u32::try_from(v).map_err(|_| Error::new("image", "bad dimensions"));
    let mut out = Image::new(
        dim(width)?,
        dim(height)?,
        dim(bands)?,
        interpretation,
        pixels,
    )?;
    out.meta = src.meta.clone();
    Ok(out)
}

/// Width, height and bands of `img` as `usize`.
pub(crate) fn dims(img: &Image) -> (usize, usize, usize) {
    (
        img.width() as usize,
        img.height() as usize,
        img.bands() as usize,
    )
}

/// Expands a constant vector of length 1 or `n` to `n` values, failing with the reference's
/// text (raised by its `linear` stage) otherwise.
pub(crate) fn expand_vector(v: &[f64], n: usize) -> Result<Vec<f64>, Error> {
    match v.len() {
        1 => Ok(alloc::vec![v[0]; n]),
        len if len == n => Ok(v.to_vec()),
        _ => Err(Error::new(
            "linear",
            alloc::format!("vector must have 1 or {n} elements"),
        )),
    }
}
