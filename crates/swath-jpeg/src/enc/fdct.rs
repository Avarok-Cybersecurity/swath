//! Forward 8×8 DCT by the Arai–Agui–Nakajima factorisation (1988), in `f32`.
//!
//! The transform is left unnormalised: output `(u, v)` equals the T.81 A.3.3 coefficient
//! `F(u, v)` times `8 · s(u) · s(v)`, with `s(0) = 1` and `s(k) = √2 · cos(kπ/16)`. That factor
//! is folded into the quantiser divisors ([`scale`]), so the transform needs only 5 multiplies
//! per 1-D pass.

/// `s(k) = √2 · cos(kπ/16)` for `k ≥ 1`, and `s(0) = 1`.
const AAN: [f32; 8] = [
    1.0,
    1.387_039_8,
    1.306_563,
    1.175_875_6,
    1.0,
    0.785_694_96,
    0.541_196_1,
    0.275_899_38,
];

/// The factor by which output `(u, v)` (row-major, natural order) exceeds `F(u, v)`.
pub(crate) fn scale(u: usize, v: usize) -> f32 {
    8.0 * AAN[u] * AAN[v]
}

/// One 1-D AAN pass over the 8 values at `d[base + k * step]`.
#[inline(always)]
fn pass(d: &mut [f32; 64], base: usize, step: usize) {
    let at = |k: usize| base + k * step;
    let t0 = d[at(0)] + d[at(7)];
    let t7 = d[at(0)] - d[at(7)];
    let t1 = d[at(1)] + d[at(6)];
    let t6 = d[at(1)] - d[at(6)];
    let t2 = d[at(2)] + d[at(5)];
    let t5 = d[at(2)] - d[at(5)];
    let t3 = d[at(3)] + d[at(4)];
    let t4 = d[at(3)] - d[at(4)];

    let t10 = t0 + t3;
    let t13 = t0 - t3;
    let t11 = t1 + t2;
    let t12 = t1 - t2;
    d[at(0)] = t10 + t11;
    d[at(4)] = t10 - t11;
    let z1 = (t12 + t13) * core::f32::consts::FRAC_1_SQRT_2;
    d[at(2)] = t13 + z1;
    d[at(6)] = t13 - z1;

    let o10 = t4 + t5;
    let o11 = t5 + t6;
    let o12 = t6 + t7;
    let z5 = (o10 - o12) * 0.382_683_43;
    let z2 = 0.541_196_1 * o10 + z5;
    let z4 = 1.306_563 * o12 + z5;
    let z3 = o11 * core::f32::consts::FRAC_1_SQRT_2;
    let z11 = t7 + z3;
    let z13 = t7 - z3;
    d[at(5)] = z13 + z2;
    d[at(3)] = z13 - z2;
    d[at(1)] = z11 + z4;
    d[at(7)] = z11 - z4;
}

/// Transforms one block of level-shifted samples in place (row-major, natural order).
pub(crate) fn forward(d: &mut [f32; 64]) {
    for row in 0..8 {
        pass(d, row * 8, 1);
    }
    for col in 0..8 {
        pass(d, col, 8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::PI;

    /// T.81 A.3.3 by its definition, in `f64`.
    fn reference(s: &[f32; 64]) -> [f64; 64] {
        let c = |k: usize| {
            if k == 0 {
                core::f64::consts::FRAC_1_SQRT_2
            } else {
                1.0
            }
        };
        let mut out = [0.0; 64];
        for v in 0..8 {
            for u in 0..8 {
                let mut sum = 0.0;
                for y in 0..8 {
                    for x in 0..8 {
                        let cx = libm::cos((2 * x + 1) as f64 * u as f64 * PI / 16.0);
                        let cy = libm::cos((2 * y + 1) as f64 * v as f64 * PI / 16.0);
                        sum += s[y * 8 + x] as f64 * cx * cy;
                    }
                }
                out[v * 8 + u] = 0.25 * c(u) * c(v) * sum;
            }
        }
        out
    }

    fn check(block: [f32; 64]) {
        let expect = reference(&block);
        let mut got = block;
        forward(&mut got);
        for v in 0..8 {
            for u in 0..8 {
                let g = got[v * 8 + u] as f64 / scale(v, u) as f64;
                let e = expect[v * 8 + u];
                assert!((g - e).abs() < 2e-3, "({u},{v}) got {g} expected {e}");
            }
        }
    }

    #[test]
    fn matches_the_definition_on_extremes_and_ramps() {
        check([127.0; 64]);
        check([-128.0; 64]);
        check(core::array::from_fn(|i| (i % 8) as f32 * 30.0 - 105.0));
        check(core::array::from_fn(|i| (i / 8) as f32 * 30.0 - 105.0));
        check(core::array::from_fn(|i| {
            if (i + i / 8) % 2 == 0 {
                127.0
            } else {
                -128.0
            }
        }));
    }

    #[test]
    fn matches_the_definition_on_pseudo_random_blocks() {
        let mut seed = 0x1234_5678u32;
        for _ in 0..200 {
            let block = core::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as f32 - 128.0
            });
            check(block);
        }
    }
}
