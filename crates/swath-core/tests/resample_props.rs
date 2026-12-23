//! Property tests: executor independence, sizes, constants and monotonicity.
mod resample_common;
use proptest::prelude::*;
use resample_common::{image_of, samples, Reverse, Threads};
use swath_core::resample::{reduce, resize, shrink, Kernel, Resize};
use swath_core::{BandFormat, Image, Sequential};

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
const FORMATS: [BandFormat; 4] = [
    BandFormat::Uchar,
    BandFormat::Ushort,
    BandFormat::Float,
    BandFormat::Double,
];

fn arb_image() -> impl Strategy<Value = Image> {
    (
        1u32..40,
        1u32..40,
        prop::sample::select(vec![1u32, 2, 3, 4, 5]),
        0usize..4,
    )
        .prop_flat_map(|(w, h, b, f)| {
            prop::collection::vec(0u8..=255, (w * h * b) as usize).prop_map(move |v| {
                image_of(
                    w,
                    h,
                    b,
                    FORMATS[f],
                    &v.iter().map(|&x| x as f64).collect::<Vec<_>>(),
                )
            })
        })
}

fn opts(scale: f64, vscale: f64, k: usize, gap: f64) -> Resize {
    Resize {
        scale,
        vscale,
        kernel: KERNELS[k],
        gap,
        max_pixels: 1 << 22,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(160))]

    #[test]
    fn executors_agree_and_sizes_are_positive(img in arb_image(), s in 0.05f64..3.0, v in 0.05f64..3.0, k in 0usize..8, gap in prop::sample::select(vec![0.0, 1.5, 2.0])) {
        let o = opts(s, v, k, gap);
        match resize(&img, &o, &Sequential) {
            Ok(a) => {
                prop_assert!(a.width() >= 1 && a.height() >= 1);
                prop_assert_eq!(&a, &resize(&img, &o, &Reverse).unwrap());
                prop_assert_eq!(&a, &resize(&img, &o, &Threads(3)).unwrap());
            }
            // Only nearest may fail, when an axis would vanish (03 §7).
            Err(e) => prop_assert!(KERNELS[k] == Kernel::Nearest && e.domain == "subsample", "{e}"),
        }
        let (hs, vs) = (1.0 + s * 2.0, 1.0 + v);
        let a = reduce(&img, hs, vs, KERNELS[k], gap, &Sequential).unwrap();
        prop_assert_eq!(&a, &reduce(&img, hs, vs, KERNELS[k], gap, &Reverse).unwrap());
        let a = shrink(&img, hs, vs, true, &Sequential).unwrap();
        prop_assert_eq!(&a, &shrink(&img, hs, vs, true, &Threads(4)).unwrap());
    }

    #[test]
    fn constant_images_stay_constant(w in 1u32..50, h in 1u32..50, c in 0u8..=255, s in 0.05f64..3.0, k in 0usize..8, f in 0usize..4) {
        let img = image_of(w, h, 3, FORMATS[f], &vec![c as f64; (w * h * 3) as usize]);
        if let Ok(out) = resize(&img, &opts(s, s, k, 2.0), &Reverse) {
            // 12-bit truncated weights may lose up to one level on uchar (03 §5).
            let tol = if FORMATS[f] == BandFormat::Float || FORMATS[f] == BandFormat::Double { 1e-3 } else { 1.0 };
            for x in samples(&out) {
                prop_assert!((x - c as f64).abs() <= tol, "{x} vs {c}");
            }
        }
    }

    #[test]
    fn linear_keeps_a_ramp_monotone(n in 2u32..120, s in 0.05f64..4.0, gap in prop::sample::select(vec![0.0, 2.0])) {
        let row: Vec<f64> = (0..n).map(|x| x as f64 * 2.0).collect();
        let v: Vec<f64> = (0..3).flat_map(|_| row.clone()).collect();
        let img = image_of(n, 3, 1, BandFormat::Double, &v);
        let out = resize(&img, &opts(s, 1.0, 1, gap), &Sequential).unwrap();
        let first = &samples(&out)[..out.width() as usize];
        prop_assert!(first.windows(2).all(|p| p[1] >= p[0] - 1e-9), "{first:?}");
    }
}

#[test]
fn bad_parameters_are_errors_not_panics() {
    let img = image_of(4, 4, 1, BandFormat::Uchar, &[0.0; 16]);
    assert!(reduce(&img, 0.5, 1.0, Kernel::Linear, 0.0, &Sequential).is_err());
    assert!(reduce(&img, f64::NAN, 1.0, Kernel::Linear, 0.0, &Sequential).is_err());
    assert!(resize(&img, &opts(-1.0, 1.0, 1, 2.0), &Sequential).is_err());
    assert!(resize(&img, &opts(f64::INFINITY, 1.0, 1, 2.0), &Sequential).is_err());
    assert!(
        resize(&img, &opts(1000.0, 1000.0, 1, 2.0), &Sequential).is_err(),
        "pixel limit"
    );
    assert!(shrink(&img, 0.0, 1.0, false, &Sequential).is_err());
    let zero = resize(&img, &opts(0.0, 0.0, 5, 2.0), &Sequential).unwrap();
    assert_eq!(
        (zero.width(), zero.height()),
        (1, 1),
        "scale 0 gives 1x1 (03 §8)"
    );
    let tall = image_of(10, 3, 1, BandFormat::Uchar, &[0.0; 30]);
    let e = resize(&tall, &opts(0.1, 0.1, 0, 2.0), &Sequential).unwrap_err();
    assert_eq!(e.to_string(), "subsample: parameter yfac not set");
}
