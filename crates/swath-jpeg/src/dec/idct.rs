//! Inverse DCT (T.81 A.3.3), full size and reduced.
//!
//! The full-size transform is the Loeffler–Ligtenberg–Moschytz factorisation in 32-bit fixed
//! point with 13 fractional bits, columns first with 2 extra bits kept between the passes: the
//! "islow" arithmetic of the IJG and libjpeg-turbo decoders (jidctint.c), whose rounding libvips'
//! output carries (byte-identical at full size, tests/vips_diff.rs). The vertical pass works on
//! all eight columns at once; the horizontal one is the same transform as a matrix product per
//! row (exact: the butterfly is linear), which needs no transpose. Both are straight loops over
//! `[_; 8]` that LLVM vectorises. Arithmetic wraps, so that damaged coefficients give garbage
//! and never a panic.
//!
//! Reduced sizes are in [`super::idct_reduced`].
/// `round(c · 2¹³)` of the factorisation's constants.
const F0_298: i32 = 2446;
const F0_390: i32 = 3196;
const F0_541: i32 = 4433;
const F0_765: i32 = 6270;
const F0_899: i32 = 7373;
const F1_175: i32 = 9633;
const F1_501: i32 = 12299;
const F1_847: i32 = 15137;
const F1_961: i32 = 16069;
const F2_053: i32 = 16819;
const F2_562: i32 = 20995;
const F3_072: i32 = 25172;

/// The 8-point inverse DCT of `x` in 2¹³ fixed point, before descaling (wrapping arithmetic).
#[inline(always)]
const fn butterfly(x: [i32; 8]) -> [i32; 8] {
    let (add, sub) = (i32::wrapping_add, i32::wrapping_sub);
    let mul = i32::wrapping_mul;
    let z1 = mul(add(x[2], x[6]), F0_541);
    let t2 = sub(z1, mul(x[6], F1_847));
    let t3 = add(z1, mul(x[2], F0_765));
    let t0 = add(x[0], x[4]).wrapping_shl(13);
    let t1 = sub(x[0], x[4]).wrapping_shl(13);
    let (e0, e3, e1, e2) = (add(t0, t3), sub(t0, t3), add(t1, t2), sub(t1, t2));
    let (a7, a5, a3, a1) = (x[7], x[5], x[3], x[1]);
    let z1 = mul(add(a7, a1), -F0_899);
    let z2 = mul(add(a5, a3), -F2_562);
    let z5 = mul(add(add(a7, a3), add(a5, a1)), F1_175);
    let z3 = add(mul(add(a7, a3), -F1_961), z5);
    let z4 = add(mul(add(a5, a1), -F0_390), z5);
    let b0 = add(add(mul(a7, F0_298), z1), z3);
    let b1 = add(add(mul(a5, F2_053), z2), z4);
    let b2 = add(add(mul(a3, F3_072), z2), z3);
    let b3 = add(add(mul(a1, F1_501), z1), z4);
    [
        add(e0, b3),
        add(e1, b2),
        add(e2, b1),
        add(e3, b0),
        sub(e3, b0),
        sub(e2, b1),
        sub(e1, b2),
        sub(e0, b3),
    ]
}

/// `K[k][n]`: the weight of input `k` in output `n` of [`butterfly`], which is linear: the
/// horizontal pass is this matrix product, row by row, so that it needs no transpose and skips
/// the columns that are zero.
const K: [[i32; 8]; 8] = {
    let mut m = [[0; 8]; 8];
    let mut k = 0;
    while k < 8 {
        let mut e = [0; 8];
        e[k] = 1;
        m[k] = butterfly(e);
        k += 1;
    }
    m
};

/// Rounding shifts after the vertical pass (13 − 2) and the horizontal one (13 + 2 + 3).
const PASS1: u32 = 11;
const PASS2: u32 = 18;

/// The vertical pass over all eight columns at once (lane `u`): `out[y][u]`, descaled.
#[inline(always)]
fn vertical(x: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    let mut o = [[0; 8]; 8];
    for l in 0..8 {
        let r = butterfly(core::array::from_fn(|k| x[k][l]));
        for (o, r) in o.iter_mut().zip(r) {
            o[l] = r.wrapping_add(1 << (PASS1 - 1)) >> PASS1;
        }
    }
    o
}

/// Lane-wise OR of the rows of `rows` (a multiple of 8 long).
#[inline(always)]
fn lane_or(rows: &[i16]) -> [i16; 8] {
    let mut m = [0i16; 8];
    for r in rows.chunks_exact(8) {
        for (m, &x) in m.iter_mut().zip(r) {
            *m |= x;
        }
    }
    m
}

#[inline(always)]
fn any(v: [i16; 8]) -> bool {
    v.iter().map(|&x| x as u16).max() != Some(0)
}

/// The output sample of a block whose only nonzero coefficient is `dc` (dequantised by `q`):
/// `round(dc · q / 8) + 128`, clamped.
#[inline(always)]
pub(crate) fn dc_sample(dc: i16, q: i32) -> u8 {
    ((dc as i32 * q + 1028) >> 3).clamp(0, 255) as u8
}

/// Full-size inverse DCT of a quantised block in natural order (`blk[v * 8 + u]`, see
/// `geom::STORE`); `q` holds the dequantisation factors in the same order. Writes 8 rows of 8
/// samples at `out[row * stride..]`.
pub(crate) fn idct8(blk: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    let below = lane_or(&blk[8..]);
    let first: [i16; 8] = core::array::from_fn(|u| blk[u]);
    if !any(below) && first[1..].iter().all(|&c| c == 0) {
        return fill_rect(dc_sample(blk[0], q[0]), 8, 8, out, stride);
    }
    let deq =
        |r: usize| -> [i32; 8] { core::array::from_fn(|u| blk[r * 8 + u] as i32 * q[r * 8 + u]) };
    // Without vertical AC every row of the vertical pass is the first one, scaled.
    let ws = if any(below) {
        vertical(&core::array::from_fn(deq))
    } else {
        [deq(0).map(|v| v << 2); 8]
    };
    // Horizontal pass: Σ_u ws[y][u] · K[u], over the columns up to the last nonzero one.
    let cols: [i16; 8] = core::array::from_fn(|u| below[u] | first[u]);
    let used = cols.iter().rposition(|&c| c != 0).map_or(0, |u| u + 1);
    // The level shift rides on the rounding term: (s + r + 128·2¹⁸) >> 18 = ((s + r) >> 18) + 128.
    let mut acc = [[(1i32 << (PASS2 - 1)) + (128 << PASS2); 8]; 8];
    for (u, kr) in K.iter().enumerate().take(used) {
        for (a, wy) in acc.iter_mut().zip(&ws) {
            let w = wy[u];
            for (a, &k) in a.iter_mut().zip(kr) {
                *a = a.wrapping_add(w.wrapping_mul(k));
            }
        }
    }
    for (a, line) in acc.iter().zip(out.chunks_mut(stride)) {
        for (o, &a) in line[..8].iter_mut().zip(a) {
            *o = (a >> PASS2).clamp(0, 255) as u8;
        }
    }
}

/// Inverse DCT of `blk` producing `n`×`n` samples (8, 4, 2 or 1).
#[inline]
pub(crate) fn idct(n: usize, blk: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    match n {
        8 => idct8(blk, q, out, stride),
        4 => super::idct_reduced::idct4(blk, q, out, stride),
        2 => super::idct_reduced::idct2(blk, q, out, stride),
        // At 1×1 the output is the block mean, the DC term alone.
        _ => fill_rect(dc_sample(blk[0], q[0]), 1, 1, out, stride),
    }
}

fn fill_rect(v: u8, sx: usize, sy: usize, out: &mut [u8], stride: usize) {
    for line in out.chunks_mut(stride).take(sy) {
        for px in line.iter_mut().take(sx) {
            *px = v;
        }
    }
}

#[cfg(test)]
#[path = "idct_tests.rs"]
mod tests;
