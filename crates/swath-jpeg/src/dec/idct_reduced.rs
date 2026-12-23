//! Reduced inverse DCTs for DCT-domain downscaling: `sx`×`sy` samples per block, each side
//! 8, 4, 2 or 1, sides chosen independently (chroma can be computed at a larger size than luma).
//!
//! Each reduced transform is the full 8×8 inverse DCT followed by an exact box average over
//! the (8/N) full-size samples that each output covers, folded into one N×8 matrix per axis:
//! averaging `cos((2x+1)uπ/16)` over 2 (or 4) neighbouring x gives `cos((2x+1)uπ/2N)` times
//! `cos(uπ/16)` (times `cos(uπ/8)` for N = 2), so some coefficients (u = 4; u = 2, 4, 6) drop
//! out, and N = 1 is the block mean `F(0, 0) / 8`. This form, rather than an N-point DCT of the
//! low N×N coefficients, is the one whose output matches libvips' shrink-on-load (black-box
//! PSNR, tests/vips_diff.rs).
use super::idct::to_u8;

/// `M8[x][u] = C(u)/2 · cos((2x+1)uπ/16)` (T.81 A.3.3).
const M8: [[f32; 8]; 8] = [
    [
        0.353_553_39,
        0.490_392_64,
        0.461_939_77,
        0.415_734_8,
        0.353_553_39,
        0.277_785_12,
        0.191_341_72,
        0.097_545_16,
    ],
    [
        0.353_553_39,
        0.415_734_8,
        0.191_341_72,
        -0.097_545_16,
        -0.353_553_39,
        -0.490_392_64,
        -0.461_939_77,
        -0.277_785_12,
    ],
    [
        0.353_553_39,
        0.277_785_12,
        -0.191_341_72,
        -0.490_392_64,
        -0.353_553_39,
        0.097_545_16,
        0.461_939_77,
        0.415_734_8,
    ],
    [
        0.353_553_39,
        0.097_545_16,
        -0.461_939_77,
        -0.277_785_12,
        0.353_553_39,
        0.415_734_8,
        -0.191_341_72,
        -0.490_392_64,
    ],
    [
        0.353_553_39,
        -0.097_545_16,
        -0.461_939_77,
        0.277_785_12,
        0.353_553_39,
        -0.415_734_8,
        -0.191_341_72,
        0.490_392_64,
    ],
    [
        0.353_553_39,
        -0.277_785_12,
        -0.191_341_72,
        0.490_392_64,
        -0.353_553_39,
        -0.097_545_16,
        0.461_939_77,
        -0.415_734_8,
    ],
    [
        0.353_553_39,
        -0.415_734_8,
        0.191_341_72,
        0.097_545_16,
        -0.353_553_39,
        0.490_392_64,
        -0.461_939_77,
        0.277_785_12,
    ],
    [
        0.353_553_39,
        -0.490_392_64,
        0.461_939_77,
        -0.415_734_8,
        0.353_553_39,
        -0.277_785_12,
        0.191_341_72,
        -0.097_545_16,
    ],
];

/// `M4[x][u] = C(u)/2 · cos((2x+1)uπ/8) · cos(uπ/16)`.
const M4: [[f32; 8]; 4] = [
    [
        0.353_553_39,
        0.453_063_72,
        0.326_640_74,
        0.159_094_82,
        0.0,
        -0.106_303_76,
        -0.135_299_03,
        -0.090_119_98,
    ],
    [
        0.353_553_39,
        0.187_665_14,
        -0.326_640_74,
        -0.384_088_88,
        0.0,
        0.256_64,
        0.135_299_03,
        -0.037_328_92,
    ],
    [
        0.353_553_39,
        -0.187_665_14,
        -0.326_640_74,
        0.384_088_88,
        0.0,
        -0.256_64,
        0.135_299_03,
        0.037_328_92,
    ],
    [
        0.353_553_39,
        -0.453_063_72,
        0.326_640_74,
        -0.159_094_82,
        0.0,
        0.106_303_76,
        -0.135_299_03,
        0.090_119_98,
    ],
];

/// `M2[x][u] = C(u)/2 · cos((2x+1)uπ/4) · cos(uπ/16) · cos(uπ/8)`.
const M2: [[f32; 8]; 2] = [
    [
        0.353_553_39,
        0.320_364_43,
        0.0,
        -0.112_497_03,
        0.0,
        0.075_168_11,
        0.0,
        -0.063_724_45,
    ],
    [
        0.353_553_39,
        -0.320_364_43,
        0.0,
        0.112_497_03,
        0.0,
        -0.075_168_11,
        0.0,
        0.063_724_45,
    ],
];

/// `M1[0][u]`: only the DC term survives an 8-sample mean.
const M1: [[f32; 8]; 1] = [[0.353_553_39, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]];

fn matrix(n: usize) -> &'static [[f32; 8]] {
    match n {
        8 => &M8,
        4 => &M4,
        2 => &M2,
        _ => &M1,
    }
}

/// `sx`×`sy` samples of `blk` (stored column-major, `blk[u * 8 + v]`) at `out[row * stride..]`.
pub(crate) fn rect(
    sx: usize,
    sy: usize,
    blk: &[i16; 64],
    q: &[f32; 64],
    out: &mut [u8],
    stride: usize,
) {
    let (mx, my) = (matrix(sx), matrix(sy));
    // Horizontal first: t[x][v] = Σ_u mx[x][u] · F(v, u), skipping all-zero columns u.
    let mut t = [[0f32; 8]; 8];
    for u in 0..8 {
        let col = &blk[u * 8..u * 8 + 8];
        if col.iter().all(|&c| c == 0) {
            continue;
        }
        for (x, trow) in t.iter_mut().enumerate().take(mx.len()) {
            for v in 0..8 {
                trow[v] += mx[x][u] * (col[v] as f32 * q[u * 8 + v]);
            }
        }
    }
    for (y, line) in out.chunks_mut(stride).take(my.len()).enumerate() {
        for (x, px) in line.iter_mut().take(mx.len()).enumerate() {
            *px = to_u8((0..8).map(|v| my[y][v] * t[x][v]).sum());
        }
    }
}
