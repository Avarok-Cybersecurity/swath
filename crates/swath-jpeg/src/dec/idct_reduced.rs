//! Reduced inverse DCTs for DCT-domain downscaling: 4×4 and 2×2 samples per block.
//!
//! Each is the 8-point inverse DCT followed by the mean over the 2 (or 4) full-size samples that
//! each output covers, folded into one transform (some frequencies drop out: 4 for 4×4; 2, 4 and
//! 6 for 2×2), in the same fixed point as the full-size transform: 13 fractional bits, columns
//! first, 2 extra bits kept between the passes. These are the IJG and libjpeg-turbo reduced
//! transforms (jidctred.c), whose rounding libvips' shrink-on-load output carries
//! (tests/vips_diff.rs). Arithmetic wraps, so that damaged coefficients never panic.

/// `round(c · 2¹³)` of the transforms' constants.
const F0_211: i32 = 1730;
const F0_509: i32 = 4176;
const F0_601: i32 = 4926;
const F0_720: i32 = 5906;
const F0_765: i32 = 6270;
const F0_850: i32 = 6967;
const F0_899: i32 = 7373;
const F1_061: i32 = 8697;
const F1_272: i32 = 10426;
const F1_451: i32 = 11893;
const F1_847: i32 = 15137;
const F2_172: i32 = 17799;
const F2_562: i32 = 20995;
const F3_624: i32 = 29692;

/// The 4-point reduced transform of `x`, before descaling (19 fractional bits from 13 + 1 + mean).
#[inline(always)]
fn red4(x: [i32; 8]) -> [i32; 4] {
    let (add, sub, mul) = (i32::wrapping_add, i32::wrapping_sub, i32::wrapping_mul);
    let t0 = x[0].wrapping_shl(14);
    let t2 = sub(mul(x[2], F1_847), mul(x[6], F0_765));
    let (t10, t12) = (add(t0, t2), sub(t0, t2));
    let o0 = add(
        sub(mul(x[5], F1_451), mul(x[7], F0_211)),
        sub(mul(x[1], F1_061), mul(x[3], F2_172)),
    );
    let o2 = add(
        sub(mul(x[3], F0_899), add(mul(x[7], F0_509), mul(x[5], F0_601))),
        mul(x[1], F2_562),
    );
    [add(t10, o2), add(t12, o0), sub(t12, o0), sub(t10, o2)]
}

/// The 2-point reduced transform of `x`, before descaling.
#[inline(always)]
fn red2(x: [i32; 8]) -> [i32; 2] {
    let (add, sub, mul) = (i32::wrapping_add, i32::wrapping_sub, i32::wrapping_mul);
    let t10 = x[0].wrapping_shl(15);
    let o = add(
        sub(mul(x[5], F0_850), mul(x[7], F0_720)),
        sub(mul(x[1], F3_624), mul(x[3], F1_272)),
    );
    [add(t10, o), sub(t10, o)]
}

/// Columns then rows of an `N`×`N` reduced transform `f` whose output carries `extra` more
/// fractional bits than the full-size one.
#[inline(always)]
fn reduced<const N: usize>(
    f: fn([i32; 8]) -> [i32; N],
    extra: u32,
    blk: &[i16; 64],
    q: &[i32; 64],
    out: &mut [u8],
    stride: usize,
) {
    let (s1, s2) = (11 + extra, 18 + extra);
    // Vertical pass over the eight columns at once (lane u): ws[y][u]. The rows `f` ignores
    // are never loaded once it is inlined.
    let x: [[i32; 8]; 8] =
        core::array::from_fn(|v| core::array::from_fn(|u| blk[v * 8 + u] as i32 * q[v * 8 + u]));
    let mut ws = [[0i32; 8]; N];
    for l in 0..8 {
        let r = f(core::array::from_fn(|k| x[k][l]));
        for (w, r) in ws.iter_mut().zip(r) {
            w[l] = r.wrapping_add(1 << (s1 - 1)) >> s1;
        }
    }
    for (w, line) in ws.iter().zip(out.chunks_mut(stride)) {
        let r = f(*w);
        for (o, r) in line.iter_mut().zip(r) {
            *o = ((r.wrapping_add(1 << (s2 - 1)) >> s2) + 128).clamp(0, 255) as u8;
        }
    }
}

/// 4×4 samples of `blk` (natural order, `blk[v * 8 + u]`) at `out[row * stride..]`.
pub(crate) fn idct4(blk: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    reduced(red4, 1, blk, q, out, stride);
}

/// 2×2 samples of `blk` at `out[row * stride..]`.
pub(crate) fn idct2(blk: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    reduced(red2, 2, blk, q, out, stride);
}
