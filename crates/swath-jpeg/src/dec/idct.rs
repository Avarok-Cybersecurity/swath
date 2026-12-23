//! Inverse DCT (T.81 A.3.3) in f32, full size and reduced.
//!
//! The 8×8 transform is separable; each 1-D pass works on eight lanes at once (one per column,
//! then one per row after a transpose), written as straight loops over `[f32; 8]` so that LLVM
//! vectorises them.
//!
//! Reduced sizes are in [`super::idct_reduced`].

/// `cos(kπ/16) / 2` for k = 0..8 (k = 0 holds `cos(4π/16) / 2`, the weight of `C(0) = 1/√2`).
const C: [f32; 8] = [
    0.353_553_39,
    0.490_392_64,
    0.461_939_77,
    0.415_734_8,
    0.353_553_39,
    0.277_785_12,
    0.191_341_72,
    0.097_545_16,
];

type Lanes = [[f32; 8]; 8];

/// The 8-point inverse DCT of `v[u][lane]` along `u`, for all eight lanes.
#[inline(always)]
fn pass(v: &Lanes) -> Lanes {
    let mut o = [[0f32; 8]; 8];
    for l in 0..8 {
        let (x0, x1, x2, x3) = (v[0][l], v[1][l], v[2][l], v[3][l]);
        let (x4, x5, x6, x7) = (v[4][l], v[5][l], v[6][l], v[7][l]);
        let t0 = C[4] * (x0 + x4);
        let t1 = C[4] * (x0 - x4);
        let t2 = C[2] * x2 + C[6] * x6;
        let t3 = C[6] * x2 - C[2] * x6;
        let (e0, e1, e2, e3) = (t0 + t2, t1 + t3, t1 - t3, t0 - t2);
        let o0 = C[1] * x1 + C[3] * x3 + C[5] * x5 + C[7] * x7;
        let o1 = C[3] * x1 - C[7] * x3 - C[1] * x5 - C[5] * x7;
        let o2 = C[5] * x1 - C[1] * x3 + C[7] * x5 + C[3] * x7;
        let o3 = C[7] * x1 - C[5] * x3 + C[3] * x5 - C[1] * x7;
        o[0][l] = e0 + o0;
        o[7][l] = e0 - o0;
        o[1][l] = e1 + o1;
        o[6][l] = e1 - o1;
        o[2][l] = e2 + o2;
        o[5][l] = e2 - o2;
        o[3][l] = e3 + o3;
        o[4][l] = e3 - o3;
    }
    o
}

#[inline(always)]
pub(crate) fn to_u8(v: f32) -> u8 {
    (v + 128.5).clamp(0.0, 255.0) as u8
}

#[inline(always)]
pub(crate) fn has_ac(blk: &[i16; 64]) -> bool {
    blk[1..].iter().fold(0i16, |a, &c| a | c) != 0
}

/// Full-size inverse DCT of a quantised block stored column-major (`blk[u * 8 + v]`, see
/// `geom::STORE`); `q` holds the dequantisation factors in the same order. Writes 8 rows of 8
/// samples at `out[row * stride..]`.
pub(crate) fn idct8(blk: &[i16; 64], q: &[f32; 64], out: &mut [u8], stride: usize) {
    if !has_ac(blk) {
        return fill(to_u8(blk[0] as f32 * q[0] / 8.0), 8, out, stride);
    }
    // v[u][lane v]: the horizontal pass transforms along u for all eight rows at once.
    let mut v = [[0f32; 8]; 8];
    for ((row, b), qq) in v.iter_mut().zip(blk.chunks_exact(8)).zip(q.chunks_exact(8)) {
        for ((x, &c), &f) in row.iter_mut().zip(b).zip(qq) {
            *x = c as f32 * f;
        }
    }
    let h = pass(&v);
    let mut t = [[0f32; 8]; 8];
    for (x, row) in h.iter().enumerate() {
        for (vv, &val) in row.iter().enumerate() {
            t[vv][x] = val;
        }
    }
    let res = pass(&t);
    for (line, r) in out.chunks_mut(stride).zip(res.iter()) {
        for (px, &val) in line[..8].iter_mut().zip(r) {
            *px = to_u8(val);
        }
    }
}

fn fill(v: u8, n: usize, out: &mut [u8], stride: usize) {
    fill_rect(v, n, n, out, stride);
}

/// Inverse DCT of `blk` producing `sx`×`sy` samples (each 8, 4, 2 or 1).
#[inline]
pub(crate) fn idct(
    sx: usize,
    sy: usize,
    blk: &[i16; 64],
    q: &[f32; 64],
    out: &mut [u8],
    stride: usize,
) {
    if sx == 8 && sy == 8 {
        idct8(blk, q, out, stride);
    } else if !has_ac(blk) {
        fill_rect(to_u8(blk[0] as f32 * q[0] / 8.0), sx, sy, out, stride);
    } else {
        super::idct_reduced::rect(sx, sy, blk, q, out, stride);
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
