//! Forward 8×8 DCT in integer arithmetic: the accurate-integer ("islow") method of the IJG
//! library, after Loeffler, Ligtenberg and Moschytz (1989): 12 multiplies per 1-D pass,
//! constants in 13-bit fixed point, two extra bits of precision kept between the passes.
//!
//! The output equals 8 · F(u, v) of T.81 A.3.3 to within rounding; the factor 8 is folded
//! into the quantiser divisors. The row pass is applied first, then the column pass, each
//! rounding once (half up), as in the IJG code, so the coefficients are those of that method.
//!
//! Each pass runs the butterfly on 8 lines at once, one line per vector lane; the block is
//! transposed before each pass so that a line's 8 inputs sit in 8 rows.

/// Fractional bits of the multiplier constants.
const CONST_BITS: u32 = 13;
/// Extra bits kept between the passes.
const PASS1_BITS: u32 = 2;

/// `round(c · 2^13)` for the multipliers of the factorisation.
const C0_298: i32 = 2446;
const C0_390: i32 = 3196;
const C0_541: i32 = 4433;
const C0_765: i32 = 6270;
const C0_899: i32 = 7373;
const C1_175: i32 = 9633;
const C1_501: i32 = 12299;
const C1_847: i32 = 15137;
const C1_961: i32 = 16069;
const C2_053: i32 = 16819;
const C2_562: i32 = 20995;
const C3_072: i32 = 25172;

/// One 1-D pass on the 8 values `d(0)..d(7)`, before rounding: every output carries a
/// factor `2^13`.
#[inline(always)]
fn butterfly(d: impl Fn(usize) -> i32) -> [i32; 8] {
    let t0 = d(0) + d(7);
    let t7 = d(0) - d(7);
    let t1 = d(1) + d(6);
    let t6 = d(1) - d(6);
    let t2 = d(2) + d(5);
    let t5 = d(2) - d(5);
    let t3 = d(3) + d(4);
    let t4 = d(3) - d(4);

    let t10 = t0 + t3;
    let t13 = t0 - t3;
    let t11 = t1 + t2;
    let t12 = t1 - t2;
    let z1 = (t12 + t13) * C0_541;

    let z5 = (t4 + t5 + t6 + t7) * C1_175;
    let o1 = -(t4 + t7) * C0_899;
    let o2 = -(t5 + t6) * C2_562;
    let o3 = -(t4 + t6) * C1_961 + z5;
    let o4 = -(t5 + t7) * C0_390 + z5;
    [
        (t10 + t11) << CONST_BITS,
        t7 * C1_501 + o1 + o4,
        z1 + t13 * C0_765,
        t6 * C3_072 + o2 + o3,
        (t10 - t11) << CONST_BITS,
        t5 * C2_053 + o2 + o4,
        z1 - t12 * C1_847,
        t4 * C0_298 + o1 + o3,
    ]
}

/// The pass on 8 lines at once, rounded by `2^shift`: input `k` of line `l` is `d[k][l]`,
/// output `u` of line `l` goes to `out[u][l]`. Written lane by lane so that the lanes become
/// vector lanes.
#[inline(always)]
fn pass(d: &[[i32; 8]; 8], shift: u32, out: &mut [[i32; 8]; 8]) {
    for l in 0..8 {
        let o = butterfly(|k| d[k][l]);
        for (row, v) in out.iter_mut().zip(o) {
            row[l] = (v + (1 << (shift - 1))) >> shift;
        }
    }
}

/// Transforms one block of level-shifted samples (row `y` is `block[y]`) into `out[v][u]`, natural
/// order, scaled by 8. Every output fits 16 bits (|8·F(u, v)| ≤ 8 · 2048).
#[inline(always)]
pub(crate) fn forward(block: [&[i16; 8]; 8], out: &mut [[i16; 8]; 8]) {
    let mut lines = [[0i32; 8]; 8];
    for (k, line) in lines.iter_mut().enumerate() {
        for (l, v) in line.iter_mut().enumerate() {
            *v = i32::from(block[l][k]);
        }
    }
    let mut rows = [[0i32; 8]; 8];
    pass(&lines, CONST_BITS - PASS1_BITS, &mut rows);
    for (k, line) in lines.iter_mut().enumerate() {
        for (l, v) in line.iter_mut().enumerate() {
            *v = rows[l][k];
        }
    }
    pass(&lines, CONST_BITS + PASS1_BITS, &mut rows);
    for (o, r) in out.iter_mut().zip(&rows) {
        *o = r.map(|v| v as i16);
    }
}

#[cfg(test)]
#[path = "fdct_tests.rs"]
mod tests;
