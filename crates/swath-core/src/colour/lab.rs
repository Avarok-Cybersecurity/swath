//! CIE XYZ (D65, 0..100), L*a*b*, LCh and the packed LabS form.
//!
//! RGB ↔ XYZ uses the IEC 61966-2-1 matrix to four decimals, so sRGB white is
//! (95.05, 100, 108.9). L*a*b* (CIE 15, 1976 formulae) is taken against the white
//! (95.047, 100, 108.8827), which reproduces the reference's measured values to 1e-4 (sRGB white
//! → L 100, a 0.0052, b −0.0106).

/// Linear RGB → XYZ (rows X, Y, Z), times 100 for the 0..100 scale.
pub const RGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.4124, 0.3576, 0.1805],
    [0.2126, 0.7152, 0.0722],
    [0.0193, 0.1192, 0.9505],
];

/// The L*a*b* reference white.
pub const WHITE: [f64; 3] = [95.047, 100.0, 108.8827];

/// Multiplies a 3×3 matrix by a vector.
#[inline]
pub(crate) fn mul(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

/// Inverse of a 3×3 matrix (adjugate over determinant).
pub(crate) fn invert(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c = |r: usize, k: usize| {
        let (r1, r2, k1, k2) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[r1][k1] * m[r2][k2] - m[r1][k2] * m[r2][k1]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| c(j, i) / det))
}

const DELTA: f64 = 6.0 / 29.0;

#[inline]
fn f(t: f64) -> f64 {
    if t > DELTA * DELTA * DELTA {
        libm::cbrt(t)
    } else {
        t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
    }
}

#[inline]
fn f_inv(t: f64) -> f64 {
    if t > DELTA {
        t * t * t
    } else {
        3.0 * DELTA * DELTA * (t - 4.0 / 29.0)
    }
}

/// XYZ (0..100) → L*a*b*.
#[inline]
pub fn xyz_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    let [fx, fy, fz] = [0, 1, 2].map(|i| f(xyz[i] / WHITE[i]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// L* alone from Y (0..100).
#[inline]
pub fn y_to_l(y: f64) -> f64 {
    116.0 * f(y / WHITE[1]) - 16.0
}

/// L*a*b* → XYZ (0..100).
#[inline]
pub fn lab_to_xyz(lab: [f64; 3]) -> [f64; 3] {
    let fy = (lab[0] + 16.0) / 116.0;
    let fs = [fy + lab[1] / 500.0, fy, fy - lab[2] / 200.0];
    [0, 1, 2].map(|i| f_inv(fs[i]) * WHITE[i])
}

/// L*a*b* → LCh, hue in degrees 0..360.
#[inline]
pub fn lab_to_lch(lab: [f64; 3]) -> [f64; 3] {
    let c = libm::hypot(lab[1], lab[2]);
    let mut h = libm::atan2(lab[2], lab[1]).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    [lab[0], c, h]
}

/// LCh → L*a*b*.
#[inline]
pub fn lch_to_lab(lch: [f64; 3]) -> [f64; 3] {
    let h = lch[2].to_radians();
    [lch[0], lch[1] * libm::cos(h), lch[1] * libm::sin(h)]
}

/// L*a*b* → LabS (signed short): L·327.67 and a, b ·256, truncated toward zero and clamped,
/// as measured (sRGB white → 32767, 1, −2).
#[inline]
pub fn lab_to_labs(lab: [f64; 3]) -> [i16; 3] {
    [lab[0] * 327.67, lab[1] * 256.0, lab[2] * 256.0].map(|v| v as i16)
}

/// LabS → L*a*b*.
#[inline]
pub fn labs_to_lab(labs: [i16; 3]) -> [f64; 3] {
    [
        labs[0] as f64 / 327.67,
        labs[1] as f64 / 256.0,
        labs[2] as f64 / 256.0,
    ]
}
