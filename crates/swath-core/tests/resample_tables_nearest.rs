//! The nearest-kernel tables of docs/spec/03b-resize-tables.md §7 (libvips 8.19.0, recorded there).
mod resample_common;
use resample_common::{image_of, samples};
use swath_core::resample::{resize, Kernel, Resize};
use swath_core::{BandFormat, Sequential};

#[test]
fn nearest_downscale_tables_section_7() {
    let cases: [(usize, f64, &[usize]); 6] = [
        (10, 0.5, &[1, 3, 5, 7, 9]),
        (10, 0.3, &[1, 5, 8]),
        (13, 0.75, &[0, 1, 3, 4, 5, 7, 8, 9, 11, 12]),
        (11, 0.37, &[1, 4, 6, 9]),
        (100, 0.1, &[5, 15, 25, 35, 45, 55, 65, 75, 85, 95]),
        (99, 0.1, &[0, 12, 20, 32, 40, 52, 60, 72, 80, 92]),
    ];
    for (n, scale, want) in cases {
        assert_eq!(nearest_indices(n, scale), want, "nearest {n} x {scale}");
    }
    assert_eq!(
        nearest_indices(101, 0.1),
        [5, 15, 25, 35, 45, 55, 65, 75, 85, 95]
    );
}

/// Indices picked by nearest along x (identity ramp, 4 rows, `vscale 1`), as f64 → usize.
pub fn nearest_indices(n: usize, scale: f64) -> Vec<usize> {
    let v: Vec<f64> = (0..4).flat_map(|_| (0..n).map(|i| i as f64)).collect();
    let img = image_of(n as u32, 4, 1, BandFormat::Float, &v);
    let opts = Resize {
        scale,
        vscale: 1.0,
        kernel: Kernel::Nearest,
        gap: 2.0,
        max_pixels: 1 << 20,
    };
    let out = resize(&img, &opts, &Sequential).unwrap();
    samples(&out)[..out.width() as usize]
        .iter()
        .map(|&x| x as usize)
        .collect()
}

/// 03b §7 enlarging tables. No closed form reproduces them (03 §7); swath picks
/// `ceil(x - 0.5)` with `x = (j + 0.5) / scale - 0.5`. The residual cases are always one lower
/// in the reference; this test pins the count so a change of rule is visible.
#[test]
fn nearest_upscale_tables_section_7() {
    let cases: [(usize, f64, &[usize]); 6] = [
        (4, 1.5, &[0, 0, 1, 1, 2, 3]),
        (10, 1.5, &[0, 0, 1, 1, 2, 3, 4, 4, 5, 6, 6, 7, 8, 8, 9]),
        (
            7,
            2.5,
            &[0, 0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 6, 6, 6],
        ),
        (9, 1.37, &[0, 0, 1, 2, 2, 3, 4, 5, 5, 6, 7, 8]),
        (
            23,
            1.7,
            &[
                0, 0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 7, 7, 8, 8, 9, 9, 10, 11, 11, 12, 12, 13, 14,
                14, 15, 15, 16, 17, 17, 18, 18, 19, 20, 20, 21, 21, 22,
            ],
        ),
        (
            17,
            1.1,
            &[
                0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 10, 11, 12, 13, 14, 15, 16,
            ],
        ),
    ];
    let (mut same, mut total, mut lower) = (0, 0, 0);
    for (n, scale, want) in cases {
        let got = nearest_indices(n, scale);
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want) {
            total += 1;
            same += (g == w) as usize;
            lower += (*w + 1 == *g) as usize;
        }
    }
    eprintln!(
        "nearest enlarging: {same}/{total} indices exact, {lower} one higher than the reference"
    );
    assert_eq!(
        same + lower,
        total,
        "every residual is the reference minus one"
    );
    assert_eq!(same, 83, "pinned residual count changed");
}
