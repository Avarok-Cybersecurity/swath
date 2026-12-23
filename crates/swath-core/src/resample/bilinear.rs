//! Enlarging with the linear kernel on both axes, done as one 2D step (black-box: vips
//! weights the four neighbours jointly, `w = trunc(fx·fy·4096)` with the top-left taking the
//! remainder, which matches 99.6 % of uchar samples at 1.3× and 1.7× where two separable
//! passes match 79 %).
use crate::resample::table::{IntRule, Table, FIXED_HALF, FIXED_ONE, FIXED_SHIFT};

/// Both enlarging tables are bilinear (2 taps, complement weights): use the joint step.
pub(crate) fn is_joint(v: Option<&Table>, h: Option<&Table>) -> bool {
    let bilinear =
        |t: Option<&Table>| t.is_some_and(|t| t.rule == IntRule::Complement && t.taps == 2);
    bilinear(v) && bilinear(h)
}

/// Fixed-point weights for top-left, top-right, bottom-left, bottom-right.
fn joint_weights(fx: &[f64], fy: &[f64]) -> [i64; 4] {
    let w = |a: f64, b: f64| (a * b * FIXED_ONE) as i64;
    let (tr, bl, br) = (w(fx[1], fy[0]), w(fx[0], fy[1]), w(fx[1], fy[1]));
    [FIXED_ONE as i64 - tr - bl - br, tr, bl, br]
}

/// One output row of the joint step for integer samples: `rows` are the two input rows,
/// `fy` their weights, `h` the horizontal table; `(Σ + 2048) >> 12`, clamped to `max`.
pub(crate) fn int_row<T: Copy + Into<i64>>(
    rows: [&[T]; 2],
    fy: &[f64],
    h: &Table,
    bands: usize,
    out: &mut [T],
    from: impl Fn(i64) -> T,
    max: i64,
) {
    for (j, px) in out.chunks_exact_mut(bands).enumerate() {
        let w = joint_weights(&h.wf[2 * j..2 * j + 2], fy);
        let (a, b) = (h.start[j] * bands, (h.start[j] + 1) * bands);
        for (c, o) in px.iter_mut().enumerate() {
            let p = [
                rows[0][a + c],
                rows[0][b + c],
                rows[1][a + c],
                rows[1][b + c],
            ];
            let acc = p
                .iter()
                .zip(w)
                .fold(FIXED_HALF as i64, |s, (&p, w)| s + p.into() * w);
            *o = from((acc >> FIXED_SHIFT).clamp(0, max));
        }
    }
}

/// One output row of the joint step for float samples (exact products, no clamping).
pub(crate) fn float_row<T: Copy>(
    rows: [&[T]; 2],
    fy: &[f64],
    h: &Table,
    bands: usize,
    out: &mut [T],
    conv: (impl Fn(T) -> f64, impl Fn(f64) -> T),
) {
    let (to, from) = conv;
    for (j, px) in out.chunks_exact_mut(bands).enumerate() {
        let fx = &h.wf[2 * j..2 * j + 2];
        let (a, b) = (h.start[j] * bands, (h.start[j] + 1) * bands);
        for (c, o) in px.iter_mut().enumerate() {
            let top = to(rows[0][a + c]) * fx[0] + to(rows[0][b + c]) * fx[1];
            let bottom = to(rows[1][a + c]) * fx[0] + to(rows[1][b + c]) * fx[1];
            *o = from(top * fy[0] + bottom * fy[1]);
        }
    }
}
