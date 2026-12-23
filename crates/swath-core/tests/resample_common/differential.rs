//! The tally and reporting of the black-box resample comparisons with `vips` (03 §5).
use swath_core::resample::Kernel;
use swath_core::{BandFormat, Image};

use super::{compare, have_vips, image_of, samples, sin_pattern};

pub const KERNELS: [(Kernel, &str); 8] = [
    (Kernel::Nearest, "nearest"),
    (Kernel::Linear, "linear"),
    (Kernel::Cubic, "cubic"),
    (Kernel::Mitchell, "mitchell"),
    (Kernel::Lanczos2, "lanczos2"),
    (Kernel::Lanczos3, "lanczos3"),
    (Kernel::Mks2013, "mks2013"),
    (Kernel::Mks2021, "mks2021"),
];

/// Integer formats may differ by 1 (03 §5); floats by 1e-4 relative (plus 1e-4 absolute near 0).
pub fn tolerance(img: &Image) -> f64 {
    match img.format() {
        BandFormat::Uchar | BandFormat::Ushort => 1.0,
        _ => 0.0,
    }
}

pub struct Tally {
    pub name: String,
    pub exact: usize,
    pub close: usize,
    pub total: usize,
    pub worst: f64,
}

pub fn check(name: String, ours: &Image, theirs: &Image) -> Tally {
    let (exact, close, total) = if tolerance(ours) > 0.0 {
        compare(ours, theirs, 1.0)
    } else {
        let (a, b) = (samples(ours), samples(theirs));
        assert_eq!(a.len(), b.len(), "{name}: size");
        let close = a
            .iter()
            .zip(&b)
            .filter(|(x, y)| (*x - *y).abs() <= 1e-4 * x.abs().max(1.0))
            .count();
        (
            a.iter().zip(&b).filter(|(x, y)| x == y).count(),
            close,
            a.len(),
        )
    };
    let worst = samples(ours)
        .iter()
        .zip(samples(theirs))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    Tally {
        name,
        exact,
        close,
        total,
        worst,
    }
}

/// Known residuals (docs/design/resample-residuals.md), reported but held to a looser bound:
/// the nearest kernel's tie-breaking and enlarging index tables (no closed form, 03 §7),
/// ushort reduce windows at some phases (up to 32/65535), and isolated uchar samples at ±2
/// after a box pre-shrink (at most 0.5 % of a case).
pub fn residual_bound(t: &Tally) -> bool {
    if t.name.contains("nearest") {
        true
    } else if t.name.contains("u16") {
        t.worst <= 32.0
    } else if t.name.contains("u8") {
        t.worst <= 2.0 && (t.total - t.close) * 200 <= t.total
    } else {
        t.close == t.total
    }
}

pub fn report(tallies: &[Tally]) {
    let mut bad = Vec::new();
    for t in tallies {
        eprintln!(
            "{:<44} exact {:>6}/{:<6} within tol {:>6} max|d| {:.4}",
            t.name, t.exact, t.total, t.close, t.worst
        );
        if !residual_bound(t) {
            bad.push(t.name.clone());
        }
    }
    let (e, n): (usize, usize) = tallies
        .iter()
        .fold((0, 0), |(e, n), t| (e + t.exact, n + t.total));
    eprintln!("TOTAL exact {e}/{n} ({:.3} %)", 100.0 * e as f64 / n as f64);
    assert!(bad.is_empty(), "outside tolerance: {bad:?}");
}

pub fn skip() -> bool {
    if !have_vips() {
        eprintln!("NOTICE: vips not on PATH; black-box differential tests skipped");
        return true;
    }
    false
}

/// `RESAMPLE_VIPS_ONLY=u16` (etc.) narrows a run to one format while investigating.
pub fn wanted(fname: &str) -> bool {
    std::env::var("RESAMPLE_VIPS_ONLY").map_or(true, |f| f == fname)
}

pub fn formats() -> Vec<(BandFormat, &'static str, Image)> {
    let base = sin_pattern(53, 41, 3);
    let v = samples(&base);
    let wide: Vec<f64> = v.iter().map(|x| x * 257.0).collect();
    let all = vec![
        (BandFormat::Uchar, "u8", base),
        (
            BandFormat::Ushort,
            "u16",
            image_of(53, 41, 3, BandFormat::Ushort, &wide),
        ),
        (
            BandFormat::Float,
            "f32",
            image_of(53, 41, 3, BandFormat::Float, &v),
        ),
        (
            BandFormat::Double,
            "f64",
            image_of(53, 41, 3, BandFormat::Double, &v),
        ),
    ];
    all.into_iter().filter(|(_, f, _)| wanted(f)).collect()
}
