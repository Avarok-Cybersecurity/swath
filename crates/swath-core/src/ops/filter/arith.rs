//! Accumulator arithmetic of the convolution engine, one implementation per sample path.
//!
//! The engine multiplies widened samples by coefficients of type `Acc`, sums them, and calls
//! `finish` once per output sample. Inner loops are plain zips over slices so LLVM vectorises
//! them.
use core::ops::{Add, Mul, Shr};

/// How samples are widened, weighted and turned back into output samples.
pub(crate) trait Arith: Sync {
    /// Input sample.
    type In: Copy + Send + Sync + Default;
    /// Accumulator and coefficient type.
    type Acc: Copy + Send + Sync + Default + Add<Output = Self::Acc> + Mul<Output = Self::Acc>;
    /// Output sample.
    type Out: Copy + Send + Sync + Default;
    /// Widens a sample.
    fn widen(v: Self::In) -> Self::Acc;
    /// Rounds, scales and clamps an accumulated sum.
    fn finish(&self, acc: Self::Acc) -> Self::Out;
}

/// `acc[i] += c · src[i]` over the whole row.
#[inline]
pub(crate) fn mac<R: Arith>(acc: &mut [R::Acc], src: &[R::In], c: R::Acc) {
    for (a, &s) in acc.iter_mut().zip(src) {
        *a = *a + c * R::widen(s);
    }
}

/// uchar with fixed-point coefficients: `clamp((Σ + 2^(k−1)) >> k)`. This is the reference's
/// integer arithmetic for 8-bit Gaussian passes (measured, black box): each coefficient is
/// `round(tap / scale · 2^k)` with the largest k for which every coefficient stays below 64.
pub(crate) struct FixedU8 {
    /// The k above.
    pub shift: u32,
    /// Added before dividing: rounded integer offset times 2^k.
    pub bias: i32,
}

impl Arith for FixedU8 {
    type In = u8;
    type Acc = i32;
    type Out = u8;
    #[inline]
    fn widen(v: u8) -> i32 {
        v as i32
    }
    #[inline]
    fn finish(&self, acc: i32) -> u8 {
        ((acc + self.bias) >> self.shift).clamp(0, 255) as u8
    }
}

/// Exact integer arithmetic: `clamp(floor((Σ + scale/2) / scale) + offset, lo, hi)`, i.e. the
/// division rounds half up. Used for ushort, for uchar `conv` with whole-number masks, and for
/// the L channel of `sharpen`.
pub(crate) struct ExactInt<T> {
    /// Divisor (the mask's scale), positive.
    pub scale: i64,
    /// Whole-number offset added after dividing.
    pub offset: i64,
    /// Smallest output value.
    pub lo: i64,
    /// Largest output value.
    pub hi: i64,
    /// Marks the sample type.
    pub _t: core::marker::PhantomData<T>,
}

macro_rules! exact_int {
    ($t:ty) => {
        impl Arith for ExactInt<$t> {
            type In = $t;
            type Acc = i64;
            type Out = $t;
            #[inline]
            fn widen(v: $t) -> i64 {
                v as i64
            }
            #[inline]
            fn finish(&self, acc: i64) -> $t {
                ((acc + self.scale / 2).div_euclid(self.scale) + self.offset)
                    .clamp(self.lo, self.hi) as $t
            }
        }
    };
}
exact_int!(u8);
exact_int!(u16);
exact_int!(i32);

/// [`ExactInt`] for uchar when every sum fits an `i32` (twice the lanes of `i64`): the same
/// half-up division, by a shift when the scale is a power of two.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExactU8 {
    /// Divisor, positive.
    pub scale: i32,
    /// `log2(scale)` when the scale is a power of two.
    pub shift: Option<u32>,
    /// Whole-number offset added after dividing.
    pub offset: i32,
    /// Bound on the magnitude of every partial sum, the rounding term and the offset together.
    pub reach: i64,
}

impl ExactU8 {
    /// The narrow form of `scale`/`offset` with `coeffs`, if no sum can leave `i32`.
    pub fn fits(coeffs: &[i64], scale: i64, offset: i64) -> Option<Self> {
        let reach = coeffs
            .iter()
            .try_fold((scale / 2).checked_add(offset.checked_abs()?)?, |s, &c| {
                s.checked_add(c.checked_abs()?.checked_mul(255)?)
            })?;
        (reach <= i32::MAX as i64 && scale <= i32::MAX as i64).then(|| ExactU8 {
            scale: scale as i32,
            shift: (scale as u64)
                .is_power_of_two()
                .then(|| scale.trailing_zeros()),
            offset: offset as i32,
            reach,
        })
    }

    /// [`finish`](Arith::finish) over a run of sums held in `T`, the divisor's form decided
    /// once outside the loop. With a power-of-two scale the rounding runs in `T` itself, which
    /// is exact whenever `T` holds [`reach`](Self::reach): every term and partial result of
    /// it lies within that bound.
    #[inline(always)]
    pub fn finish_run<T>(&self, acc: &[T], out: &mut [u8])
    where
        T: Copy + Add<Output = T> + Shr<u32, Output = T> + Ord + From<u8> + Into<i32>,
        T: TryFrom<i32>,
    {
        let terms = (
            T::try_from(self.scale / 2).ok(),
            T::try_from(self.offset).ok(),
        );
        match (self.shift, terms) {
            (Some(k), (Some(half), Some(offset))) => {
                for (o, &a) in out.iter_mut().zip(acc) {
                    *o = shift_round(a, half, k, offset);
                }
            }
            _ => {
                for (o, &a) in out.iter_mut().zip(acc) {
                    *o = self.finish(a.into());
                }
            }
        }
    }
}

/// `clamp(((acc + half) >> k) + offset, 0, 255)`: the half-up division by `2^k` of
/// [`ExactU8`], in any type wide enough for its terms.
#[inline(always)]
fn shift_round<T>(acc: T, half: T, k: u32, offset: T) -> u8
where
    T: Copy + Add<Output = T> + Shr<u32, Output = T> + Ord + From<u8> + Into<i32>,
{
    (((acc + half) >> k) + offset)
        .clamp(T::from(0), T::from(255))
        .into() as u8
}

impl Arith for ExactU8 {
    type In = u8;
    type Acc = i32;
    type Out = u8;
    #[inline]
    fn widen(v: u8) -> i32 {
        v as i32
    }
    #[inline]
    fn finish(&self, acc: i32) -> u8 {
        match self.shift {
            Some(k) => shift_round(acc, self.scale / 2, k, self.offset),
            None => {
                let q = (acc + self.scale / 2).div_euclid(self.scale);
                (q + self.offset).clamp(0, 255) as u8
            }
        }
    }
}

/// Float arithmetic: `Σ · inv_scale + offset`, no clamping. Coefficients are pre-divided when
/// `inv_scale` is 1.
pub(crate) struct Float<I, A> {
    /// Multiplier of the sum (1 / scale).
    pub inv_scale: A,
    /// Added last.
    pub offset: A,
    /// Marks the input type.
    pub _i: core::marker::PhantomData<I>,
}

macro_rules! float_arith {
    ($i:ty, $a:ty) => {
        impl Arith for Float<$i, $a> {
            type In = $i;
            type Acc = $a;
            type Out = $a;
            #[inline]
            fn widen(v: $i) -> $a {
                v as $a
            }
            #[inline]
            fn finish(&self, acc: $a) -> $a {
                acc * self.inv_scale + self.offset
            }
        }
    };
}
float_arith!(u8, f32);
float_arith!(u16, f32);
float_arith!(f32, f32);
float_arith!(f64, f64);

/// Integer formats with a fractional mask: `round_half_up(Σ / scale + offset)`, clamped.
pub(crate) struct Rounded<T> {
    /// 1 / scale.
    pub inv_scale: f64,
    /// Added after scaling.
    pub offset: f64,
    /// Largest output value.
    pub hi: f64,
    /// Marks the sample type.
    pub _t: core::marker::PhantomData<T>,
}

macro_rules! rounded {
    ($t:ty) => {
        impl Arith for Rounded<$t> {
            type In = $t;
            type Acc = f64;
            type Out = $t;
            #[inline]
            fn widen(v: $t) -> f64 {
                v as f64
            }
            #[inline]
            fn finish(&self, acc: f64) -> $t {
                libm::floor(acc * self.inv_scale + self.offset + 0.5).clamp(0.0, self.hi) as $t
            }
        }
    };
}
rounded!(u8);
rounded!(u16);
