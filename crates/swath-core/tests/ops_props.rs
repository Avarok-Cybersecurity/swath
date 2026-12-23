//! Property tests: parallel == sequential, geometric identities, colour round trips.
#[path = "ops_common/mod.rs"]
mod ops_common;

use ops_common::{noise, Reverse};
use proptest::prelude::*;
use swath_core::colour::colourspace;
use swath_core::ops::*;
use swath_core::{Image, Interpretation as I, Pixels, Sequential};

fn image(w: u32, h: u32, b: u32, seed: u64) -> Image {
    let it = match b {
        1 => I::BW,
        2 => I::Multiband,
        3 => I::Srgb,
        _ => I::Srgb,
    };
    Image::new(w, h, b, it, Pixels::U8(noise((w * h * b) as usize, seed))).unwrap()
}

fn dims() -> impl Strategy<Value = (u32, u32, u32, u64)> {
    (1u32..24, 1u32..24, 1u32..5, any::<u64>())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn filters_and_colour_do_not_depend_on_the_executor((w, h, b, seed) in dims(), sigma in 0.3f64..4.0) {
        let img = image(w, h, b, seed);
        let wide = cast(&img, swath_core::BandFormat::Ushort, true).unwrap();
        let fl = cast(&img, swath_core::BandFormat::Float, false).unwrap();
        for src in [&img, &wide, &fl] {
            for p in [Precision::Integer, Precision::Float] {
                prop_assert_eq!(gaussblur(src, sigma, 0.2, p, &Sequential).unwrap(), gaussblur(src, sigma, 0.2, p, &Reverse).unwrap());
            }
        }
        let mask = Mask::new(3, 2, 7.0, 1.5, vec![1.0, -2.0, 3.0, 4.0, 5.0, -1.0]).unwrap();
        for p in [Precision::Integer, Precision::Float] {
            prop_assert_eq!(conv(&img, &mask, p, &Sequential).unwrap(), conv(&img, &mask, p, &Reverse).unwrap());
        }
        if b != 2 {
            let s = Sharpen { sigma: sigma.min(3.0), x1: 1.0, y2: 10.0, y3: 20.0, m1: 0.5, m2: 3.0 };
            prop_assert_eq!(sharpen(&img, &s, &Sequential).unwrap(), sharpen(&img, &s, &Reverse).unwrap());
            for t in [I::Lab, I::BW, I::Grey16, I::Scrgb] {
                prop_assert_eq!(colourspace(&img, t, img.interpretation, &Sequential).unwrap(), colourspace(&img, t, img.interpretation, &Reverse).unwrap());
            }
        }
    }

    #[test]
    fn geometry_identities((w, h, b, seed) in dims(), x in 0i32..9, y in 0i32..9) {
        let img = image(w, h, b, seed);
        for d in [Direction::Horizontal, Direction::Vertical] {
            prop_assert_eq!(&flip(&flip(&img, d).unwrap(), d).unwrap(), &img);
        }
        let mut r = img.clone();
        for _ in 0..4 {
            r = rot(&r, Angle::D90).unwrap();
        }
        prop_assert_eq!(&r, &img);
        prop_assert_eq!(rot(&rot(&img, Angle::D90).unwrap(), Angle::D270).unwrap(), img.clone());
        for ext in [Extend::Black, Extend::Copy, Extend::Repeat, Extend::Mirror, Extend::White] {
            let big = embed(&img, x, y, w as i32 + 9, h as i32 + 9, ext, &[]).unwrap();
            prop_assert_eq!(&extract_area(&big, x, y, w as i32, h as i32).unwrap(), &img);
        }
    }

    #[test]
    fn rot45_eight_times_is_identity(n in 0u32..6, seed in any::<u64>()) {
        let img = image(2 * n + 1, 2 * n + 1, 2, seed);
        let mut r = img.clone();
        for _ in 0..8 {
            r = rot45(&r).unwrap();
        }
        prop_assert_eq!(r, img);
    }

    #[test]
    fn srgb_lab_srgb_round_trip(px in proptest::collection::vec(any::<u8>(), 3..300)) {
        let n = px.len() / 3;
        let img = Image::new(n as u32, 1, 3, I::Srgb, Pixels::U8(px[..n * 3].to_vec())).unwrap();
        for via in [I::Lab, I::Xyz, I::Scrgb, I::Lch] {
            let mid = colourspace(&img, via, I::Srgb, &Sequential).unwrap();
            let back = colourspace(&mid, I::Srgb, via, &Sequential).unwrap();
            let (Pixels::U8(a), Pixels::U8(c)) = (img.pixels(), back.pixels()) else { panic!() };
            prop_assert!(a.iter().zip(c).all(|(p, q)| p.abs_diff(*q) <= 1), "via {:?}", via);
        }
    }
}
