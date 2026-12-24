//! Forward 8×8 DCT in integer arithmetic: the accurate-integer ("islow") method of the IJG
//! library, after Loeffler, Ligtenberg and Moschytz (1989): 12 multiplies per 1-D pass,
//! constants in 13-bit fixed point, two extra bits of precision kept between the passes.
//!
//! The output equals 8 · F(u, v) of T.81 A.3.3 to within rounding; the factor 8 is folded
//! into the quantiser divisors. The row pass is applied first, then the column pass, each
//! rounding once (half up), as in the IJG code, so the coefficients are those of that method.
//!
//! Each pass runs on 8 lines at once in 16-bit vector lanes (one line per lane, after an 8×8
//! transpose); products are widened to 32 bits, rounded, and narrowed back. For level-shifted
//! 8-bit samples every 16-bit intermediate is in range: pass-1 outputs lie in [−4096, 4080],
//! and every pass-2 sum of eight of them (`t10 ± t11`, `t12 + t13`, `t4 + t5 + t6 + t7`) in
//! [−32 768, 32 640], the extremes reached by blocks of −128 and 127 (found by maximising each
//! output's weights over the sample range).
use wide::{i16x8, i32x8};

/// Fractional bits of the multiplier constants.
const CONST_BITS: i32 = 13;
/// Extra bits kept between the passes.
const PASS1_BITS: i32 = 2;

/// `round(c · 2^13)` for the multipliers of the factorisation.
pub(crate) const C0_298: i16 = 2446;
pub(crate) const C0_390: i16 = 3196;
pub(crate) const C0_541: i16 = 4433;
pub(crate) const C0_765: i16 = 6270;
pub(crate) const C0_899: i16 = 7373;
pub(crate) const C1_175: i16 = 9633;
pub(crate) const C1_501: i16 = 12299;
pub(crate) const C1_847: i16 = 15137;
pub(crate) const C1_961: i16 = 16069;
pub(crate) const C2_053: i16 = 16819;
pub(crate) const C2_562: i16 = 20995;
pub(crate) const C3_072: i16 = 25172;

/// `c` in every lane (built at compile time; a runtime splat is not hoisted out of loops).
const fn lanes(c: i16) -> i16x8 {
    i16x8::new([c; 8])
}

/// `x · c` per lane, widened to 32 bits.
#[inline(always)]
fn mul(x: i16x8, c: i16) -> i32x8 {
    x.mul_widen(match c {
        C0_298 => const { lanes(C0_298) },
        C0_390 => const { lanes(C0_390) },
        C0_541 => const { lanes(C0_541) },
        C0_765 => const { lanes(C0_765) },
        C0_899 => const { lanes(C0_899) },
        C1_175 => const { lanes(C1_175) },
        C1_501 => const { lanes(C1_501) },
        C1_847 => const { lanes(C1_847) },
        C1_961 => const { lanes(C1_961) },
        C2_053 => const { lanes(C2_053) },
        C2_562 => const { lanes(C2_562) },
        _ => const { lanes(C3_072) },
    })
}

/// `2^(shift − 1)`: the rounding term of a pass's descaling.
#[inline(always)]
fn half(shift: i32) -> i32x8 {
    if shift == CONST_BITS - PASS1_BITS {
        const { i32x8::new([1 << (CONST_BITS - PASS1_BITS - 1); 8]) }
    } else {
        const { i32x8::new([1 << (CONST_BITS + PASS1_BITS - 1); 8]) }
    }
}

/// Shifts a product sum that already includes its rounding term right by `shift` and narrows
/// it to 16 bits.
#[inline(always)]
fn descale(x: i32x8, shift: i32) -> i16x8 {
    // In range by the bounds above, so saturating equals truncating (and has a vector form).
    i16x8::from_i32x8_saturate(x >> shift)
}

/// One pass over 8 lines: `d[k]` holds input `k` of every line; returns output `u` of every
/// line. Pass 1 keeps `PASS1_BITS` extra bits; pass 2 removes them.
#[inline(always)]
fn pass(d: [i16x8; 8], first: bool) -> [i16x8; 8] {
    let t0 = d[0] + d[7];
    let t7 = d[0] - d[7];
    let t1 = d[1] + d[6];
    let t6 = d[1] - d[6];
    let t2 = d[2] + d[5];
    let t5 = d[2] - d[5];
    let t3 = d[3] + d[4];
    let t4 = d[3] - d[4];

    let t10 = t0 + t3;
    let t13 = t0 - t3;
    let t11 = t1 + t2;
    let t12 = t1 - t2;
    let (o0, o4, shift) = if first {
        (
            (t10 + t11) << PASS1_BITS,
            (t10 - t11) << PASS1_BITS,
            CONST_BITS - PASS1_BITS,
        )
    } else {
        let half = const { lanes(1 << (PASS1_BITS - 1)) };
        (
            (t10 + t11 + half) >> PASS1_BITS,
            (t10 - t11 + half) >> PASS1_BITS,
            CONST_BITS + PASS1_BITS,
        )
    };
    // z1 and z5 enter every output that uses them exactly once, so they carry the rounding term.
    let z1 = mul(t12 + t13, C0_541) + half(shift);
    let o2 = descale(z1 + mul(t13, C0_765), shift);
    let o6 = descale(z1 - mul(t12, C1_847), shift);

    let z3 = t4 + t6;
    let z4 = t5 + t7;
    let z5 = mul(z3 + z4, C1_175) + half(shift);
    let a1 = mul(t4 + t7, C0_899);
    let a2 = mul(t5 + t6, C2_562);
    let a3 = z5 - mul(z3, C1_961);
    let a4 = z5 - mul(z4, C0_390);
    let o1 = descale(mul(t7, C1_501) - a1 + a4, shift);
    let o3 = descale(mul(t6, C3_072) - a2 + a3, shift);
    let o5 = descale(mul(t5, C2_053) - a2 + a4, shift);
    let o7 = descale(mul(t4, C0_298) - a1 + a3, shift);
    [o0, o1, o2, o3, o4, o5, o6, o7]
}

/// Transforms one block of level-shifted samples (row `y` is `block[y]`) into `out[v][u]`, natural
/// order, scaled by 8. Every output fits 16 bits (|8·F(u, v)| ≤ 8 · 2048).
#[inline(always)]
pub(crate) fn forward(block: [&[i16; 8]; 8], out: &mut [[i16; 8]; 8]) {
    let rows = block.map(|r| i16x8::new(*r));
    let pass1 = pass(i16x8::transpose(rows), true);
    let pass2 = pass(i16x8::transpose(pass1), false);
    for (o, v) in out.iter_mut().zip(pass2) {
        *o = v.to_array();
    }
}

#[cfg(test)]
#[path = "fdct_tests.rs"]
mod tests;
