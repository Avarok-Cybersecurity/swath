//! Black-box checks against the reference CLI on random images (skipped with a notice when
//! `vips` is not on PATH). Each check records the command it compares with.
#[path = "ops_common/mod.rs"]
mod ops_common;

use ops_common::random::{diff, u8_image};
use ops_common::vips;
use swath_core::ops::*;
use swath_core::{Interpretation as I, Sequential};

#[test]
fn gaussblur_matches_reference_exactly() {
    if !vips::available() {
        return;
    }
    for (i, sigma) in [0.3, 0.5, 0.8, 1.0, 1.5, 2.0, 3.0, 5.0].iter().enumerate() {
        for ma in [0.05, 0.1, 0.2, 0.5] {
            let img = u8_image(23, 17, 3, I::Srgb, 7 + i as u64);
            let (s, m) = (sigma.to_string(), ma.to_string());
            let want = vips::run(
                &img,
                &["gaussblur", "IN", "OUT", &s, "--min-ampl", &m],
                |_| (),
            )
            .unwrap();
            let have = gaussblur(&img, *sigma, ma, Precision::Integer, &Sequential).unwrap();
            assert_eq!(
                diff(&have, &want),
                (0.0, 0),
                "uchar sigma {sigma} min_ampl {ma}"
            );
            let wide = ops_common::vips::run(
                &cast(&img, swath_core::BandFormat::Ushort, true).unwrap(),
                &["gaussblur", "IN", "OUT", &s, "--min-ampl", &m],
                |_| (),
            )
            .unwrap();
            let have = gaussblur(
                &cast(&img, swath_core::BandFormat::Ushort, true).unwrap(),
                *sigma,
                ma,
                Precision::Integer,
                &Sequential,
            )
            .unwrap();
            assert_eq!(
                diff(&have, &wide),
                (0.0, 0),
                "ushort sigma {sigma} min_ampl {ma}"
            );
        }
    }
}

#[test]
fn gaussblur_float_precision_matches_reference() {
    if !vips::available() {
        return;
    }
    let img = u8_image(19, 13, 1, I::BW, 3);
    for sigma in [0.7, 1.0, 2.5] {
        let s = sigma.to_string();
        let want = vips::run(
            &img,
            &["gaussblur", "IN", "OUT", &s, "--precision", "float"],
            |_| (),
        )
        .unwrap();
        let have = gaussblur(&img, sigma, 0.2, Precision::Float, &Sequential).unwrap();
        assert!(diff(&have, &want).0 < 1e-3, "sigma {sigma}");
    }
}

#[test]
fn sharpen_matches_reference() {
    if !vips::available() {
        return;
    }
    let params = [
        (
            vec![],
            Sharpen {
                sigma: 0.5,
                x1: 2.0,
                y2: 10.0,
                y3: 20.0,
                m1: 0.0,
                m2: 3.0,
            },
        ),
        (
            vec!["--sigma", "1.3"],
            Sharpen {
                sigma: 1.3,
                x1: 2.0,
                y2: 10.0,
                y3: 20.0,
                m1: 0.0,
                m2: 3.0,
            },
        ),
        (
            vec!["--m1", "0.7", "--m2", "2.2", "--x1", "1.3", "--y2", "5"],
            Sharpen {
                sigma: 0.5,
                x1: 1.3,
                y2: 5.0,
                y3: 20.0,
                m1: 0.7,
                m2: 2.2,
            },
        ),
    ];
    for (k, (args, p)) in params.iter().enumerate() {
        let mut cmd = vec!["sharpen", "IN", "OUT"];
        cmd.extend(args);
        for (bands, it, tol) in [(3, I::Srgb, 0.0), (4, I::Srgb, 0.0), (1, I::BW, 0.0)] {
            let img = u8_image(21, 20, bands, it, 40 + k as u64);
            let want = vips::run(&img, &cmd, |_| ()).unwrap();
            let have = sharpen(&img, p, &Sequential).unwrap();
            let (worst, n) = diff(&have, &want);
            assert!(
                worst <= tol,
                "{it:?} {bands} bands {args:?}: worst {worst}, {n} differ"
            );
        }
        let grey16 = cast(
            &u8_image(21, 20, 1, I::Grey16, 9 + k as u64),
            swath_core::BandFormat::Ushort,
            true,
        )
        .unwrap();
        let want = vips::run(&grey16, &cmd, |_| ()).unwrap();
        let (worst, n) = diff(&sharpen(&grey16, p, &Sequential).unwrap(), &want);
        assert!(
            worst <= 2.0 && n * 50 < 420,
            "grey16 {args:?}: worst {worst}, {n} differ"
        );
    }
}

#[test]
fn colourspace_matches_reference() {
    if !vips::available() {
        return;
    }
    use swath_core::colour::colourspace;
    let srgb = u8_image(40, 30, 3, I::Srgb, 11);
    for (target, tol) in [
        (I::BW, 0.0),
        (I::Lab, 2e-3),
        (I::Xyz, 2e-3),
        (I::Scrgb, 1e-5),
        (I::Lch, 0.05),
        (I::Hsv, 1.0),
        (I::Grey16, 1.0),
        (I::Rgb16, 0.0),
    ] {
        let want = vips::run(
            &srgb,
            &["colourspace", "IN", "OUT", ops_common::nickname(target)],
            |_| (),
        )
        .unwrap();
        let have = colourspace(&srgb, target, I::Srgb, &Sequential).unwrap();
        let (worst, _) = diff(&have, &want);
        assert!(worst <= tol, "srgb → {target:?}: worst {worst}");
        assert_eq!(have.interpretation, want.interpretation);
        let back = vips::run(&want, &["colourspace", "IN", "OUT", "srgb"], |_| ()).unwrap();
        let mine = colourspace(&want, I::Srgb, target, &Sequential).unwrap();
        let (worst, n) = diff(&mine, &back);
        // HSV → sRGB differs near hexcone sector boundaries (≤ 3 levels, ~1.5% of pixels): COMPAT.
        let (tw, tn) = if target == I::Hsv {
            (3.0, 3600 * 3 / 100)
        } else {
            (1.0, 2)
        };
        assert!(
            worst <= tw && n <= tn,
            "{target:?} → srgb: worst {worst}, {n} differ"
        );
    }
    let rgba = u8_image(16, 9, 4, I::Srgb, 12);
    for target in [I::Lab, I::Scrgb, I::Rgb16, I::BW] {
        let want = vips::run(
            &rgba,
            &["colourspace", "IN", "OUT", ops_common::nickname(target)],
            |_| (),
        )
        .unwrap();
        let (worst, _) = diff(
            &colourspace(&rgba, target, I::Srgb, &Sequential).unwrap(),
            &want,
        );
        assert!(worst <= 2e-3 * 255.0, "rgba → {target:?}: worst {worst}");
    }
}
