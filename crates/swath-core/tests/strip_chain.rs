//! Chains of row sources give the bytes of the whole-image operations they stand for, with the
//! same errors: every reduce kernel, conv masks of every kernel path, sizes on and off the
//! 16-row strip and band edges, read whole (any executor) or in bands of any size
//! (docs/design/08-pipeline.md).
mod strip_common;

use std::sync::Arc;

use strip_common::{assert_rows, image, rows};
use swath_core::ops::{self, Mask, Precision};
use swath_core::resample::{self, Kernel};
use swath_core::strip::{crop, ConvRows, ReduceRows, RowSource};
use swath_core::Sequential;
const KERNELS: [Kernel; 8] = [
    Kernel::Nearest,
    Kernel::Linear,
    Kernel::Cubic,
    Kernel::Mitchell,
    Kernel::Lanczos2,
    Kernel::Lanczos3,
    Kernel::Mks2013,
    Kernel::Mks2021,
];

const SIZES: [(u32, u32); 7] = [
    (1, 1),
    (5, 3),
    (17, 16),
    (33, 47),
    (64, 65),
    (129, 31),
    (61, 150),
];

#[test]
fn reduce_rows_equal_reduce_for_every_kernel() {
    let mut taken = 0;
    for (n, (w, h)) in SIZES.into_iter().enumerate() {
        // Bands rotate with the size: every band count meets every kernel, at a third the cost.
        for b in [[1, 3, 4][n % 3]] {
            let img = image(w, h, b, w * 31 + h);
            for k in KERNELS {
                for s in [
                    (1.0 / 0.9, 1.0 / 0.9),
                    (2.0, 1.5),
                    (1.25, 1.0),
                    (3.7, 3.7),
                    (1.0, 1.0),
                ] {
                    for gap in [0.0, 2.0] {
                        let want = resample::reduce(&img, s.0, s.1, k, gap, &Sequential);
                        match ReduceRows::new(rows(&img), s, k, gap) {
                            Ok(Some(r)) => {
                                assert_rows(
                                    &r,
                                    &want.unwrap(),
                                    &format!("{w}x{h}x{b} {k:?} {s:?}"),
                                );
                                taken += 1;
                            }
                            Ok(None) => assert!(want.is_ok()),
                            Err(e) => assert_eq!(Err(e), want),
                        }
                        let want = resample::reduceh(&img, s.0, k, gap, &Sequential);
                        match ReduceRows::new_h(rows(&img), s.0, k, gap) {
                            Ok(Some(r)) => {
                                assert_rows(&r, &want.unwrap(), &format!("h {k:?} {s:?}"))
                            }
                            Ok(None) => assert!(want.is_ok()),
                            Err(e) => assert_eq!(Err(e), want),
                        }
                    }
                }
            }
        }
    }
    assert!(taken > 150, "the strip kernel took only {taken} plans");
}

#[test]
fn reduce_rows_raise_the_errors_of_reduce() {
    let img = image(9, 9, 3, 1);
    let mut errors = 0;
    for s in [
        (0.5, 2.0),
        (2.0, f64::NAN),
        (1e9, 1.0),
        (2.0, 0.0),
        (2.0, f64::INFINITY),
    ] {
        let want = resample::reduce(&img, s.0, s.1, Kernel::Linear, 0.0, &Sequential);
        let got = ReduceRows::new(rows(&img), s, Kernel::Linear, 0.0);
        errors += want.is_err() as usize;
        assert_eq!(got.err(), want.err(), "{s:?}");
    }
    assert!(errors >= 3, "only {errors} of the cases are errors");
}

fn masks() -> Vec<(&'static str, Mask)> {
    let m = |w, h, scale, offset, c: Vec<f64>| Mask::new(w, h, scale, offset, c).unwrap();
    vec![
        (
            "sharpen",
            m(
                3,
                3,
                8.0,
                0.0,
                vec![-1., -1., -1., -1., 16., -1., -1., -1., -1.],
            ),
        ),
        (
            "offset",
            m(3, 3, 1.0, 10.4, vec![0., 1., 0., 1., -4., 1., 0., 1., 0.]),
        ),
        ("box5", m(5, 5, 25.0, 0.0, vec![1.0; 25])),
        ("row", m(3, 1, 3.0, 0.0, vec![1., 1., 1.])),
        ("column", m(1, 4, 4.0, -2.0, vec![1., 1., 1., 1.])),
        (
            "wide-i32",
            m(
                7,
                7,
                1000.0,
                0.0,
                (0..49).map(|i| (i * 37 % 101) as f64 - 50.).collect(),
            ),
        ),
        ("81-taps", m(9, 9, 81.0, 0.0, vec![1.0; 81])),
        ("fraction", m(3, 3, 1.0, 0.0, vec![0.5; 9])),
    ]
}

#[test]
fn conv_rows_equal_conv_for_every_mask_path() {
    let mut taken = 0;
    for (w, h) in SIZES {
        for b in [1, 3] {
            let img = image(w, h, b, w + 7 * h);
            for (name, mask) in masks() {
                for p in [Precision::Integer, Precision::Float, Precision::Approximate] {
                    let want = ops::conv(&img, &mask, p, &Sequential);
                    match ConvRows::new(rows(&img), &mask, p) {
                        Ok(Some(c)) => {
                            assert_rows(&c, &want.unwrap(), &format!("{w}x{h}x{b} {name}"));
                            taken += 1;
                        }
                        Ok(None) => assert!(want.is_ok()),
                        Err(e) => assert_eq!(Err(e), want, "{name} {p:?}"),
                    }
                }
            }
        }
    }
    assert_eq!(
        taken,
        SIZES.len() * 2 * 6,
        "every whole-number mask up to 64 taps"
    );
}

#[test]
fn chains_equal_their_operations_in_sequence() {
    let mask = &masks()[0].1;
    for (w, h) in [(220, 167), (64, 64), (215, 300)] {
        let img = image(w, h, 3, 5);
        let win = (13, 9, w as usize - 30, h as usize - 21);
        let c = ops::extract_area(&img, 13, 9, win.2 as i32, win.3 as i32).unwrap();
        let r =
            resample::reduce(&c, 1.0 / 0.9, 1.0 / 0.9, Kernel::Linear, 0.0, &Sequential).unwrap();
        let want = ops::conv(&r, mask, Precision::Integer, &Sequential).unwrap();
        let src = crop(rows(&img), win);
        let red: Arc<dyn RowSource> = Arc::new(
            ReduceRows::new(src, (1.0 / 0.9, 1.0 / 0.9), Kernel::Linear, 0.0)
                .unwrap()
                .unwrap(),
        );
        let h_want = resample::reduceh(&c, 1.7, Kernel::Cubic, 0.0, &Sequential).unwrap();
        let hr = ReduceRows::new_h(crop(rows(&img), win), 1.7, Kernel::Cubic, 0.0);
        assert_rows(
            &hr.unwrap().unwrap(),
            &h_want,
            &format!("crop-reduceh {w}x{h}"),
        );
        let got = ConvRows::new(Arc::clone(&red), mask, Precision::Integer)
            .unwrap()
            .unwrap();
        assert_rows(&got, &want, &format!("crop-reduce-conv {w}x{h}"));
        // The other order, and a crop of a computed source (copied, not folded).
        let s = ops::conv(&img, mask, Precision::Integer, &Sequential).unwrap();
        let s = resample::reduce(&s, 2.5, 1.5, Kernel::Lanczos3, 0.0, &Sequential).unwrap();
        let want =
            ops::extract_area(&s, 3, 2, s.width() as i32 - 5, s.height() as i32 - 4).unwrap();
        let conv: Arc<dyn RowSource> = Arc::new(
            ConvRows::new(rows(&img), mask, Precision::Integer)
                .unwrap()
                .unwrap(),
        );
        let red: Arc<dyn RowSource> = Arc::new(
            ReduceRows::new(conv, (2.5, 1.5), Kernel::Lanczos3, 0.0)
                .unwrap()
                .unwrap(),
        );
        let (rw, rh) = (red.width() - 5, red.height() - 4);
        let got = crop(crop(red, (1, 1, rw + 3, rh + 2)), (2, 1, rw, rh));
        assert_rows(&*got, &want, &format!("conv-reduce-crop {w}x{h}"));
    }
}
