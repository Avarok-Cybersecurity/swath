//! Unit tests of the per-pixel operations (values from docs/spec/04-behaviour-ops.md and
//! black-box runs of `vips linear|cast|flatten|premultiply|unpremultiply …`).
use swath_core::ops::*;
use swath_core::{BandFormat, Image, Interpretation as I, Pixels};

fn img(w: u32, b: u32, it: I, p: Pixels) -> Image {
    Image::new(w, 1, b, it, p).unwrap()
}

#[test]
fn invert_per_format() {
    let f = |p| invert(&img(3, 1, I::BW, p)).unwrap().into_pixels();
    assert_eq!(
        f(Pixels::U8(vec![1, 2, 255])),
        Pixels::U8(vec![254, 253, 0])
    );
    assert_eq!(
        f(Pixels::U16(vec![1, 2, 3])),
        Pixels::U16(vec![65534, 65533, 65532])
    );
    assert_eq!(
        f(Pixels::F32(vec![1.0, -2.0, 0.0])),
        Pixels::F32(vec![-1.0, 2.0, -0.0])
    );
}

#[test]
fn linear_vectors_formats_and_truncation() {
    let u = img(2, 3, I::Srgb, Pixels::U8(vec![10, 20, 30, 200, 100, 0]));
    assert_eq!(
        linear(&u, &[1.0, 2.0, 3.0], &[5.0], false)
            .unwrap()
            .into_pixels(),
        Pixels::F32(vec![15.0, 45.0, 95.0, 205.0, 205.0, 5.0])
    );
    assert_eq!(
        linear(&u, &[1.0, 2.0], &[0.0], false)
            .unwrap_err()
            .to_string(),
        "linear: vector must have 1 or 3 elements"
    );
    let g = img(4, 1, I::BW, Pixels::U8(vec![0, 100, 200, 255]));
    assert_eq!(
        linear(&g, &[1.5], &[0.4], true).unwrap().into_pixels(),
        Pixels::U8(vec![0, 150, 255, 255])
    );
    assert_eq!(
        linear(
            &img(1, 1, I::BW, Pixels::U8(vec![100])),
            &[1.0],
            &[0.9],
            true
        )
        .unwrap()
        .into_pixels(),
        Pixels::U8(vec![100])
    );
    assert_eq!(
        linear(&g, &[-1.0], &[0.5], true).unwrap().into_pixels(),
        Pixels::U8(vec![0; 4])
    );
    let one = linear(
        &img(2, 1, I::BW, Pixels::U8(vec![10, 200])),
        &[1.0, 2.0, 3.0],
        &[0.0],
        false,
    )
    .unwrap();
    assert_eq!(
        (one.bands(), one.into_pixels()),
        (3, Pixels::F32(vec![10.0, 20.0, 30.0, 200.0, 400.0, 600.0]))
    );
    assert_eq!(
        linear(
            &img(1, 1, I::BW, Pixels::F64(vec![2.0])),
            &[1.5],
            &[0.25],
            false
        )
        .unwrap()
        .format(),
        BandFormat::Double
    );
}

#[test]
fn cast_truncates_clamps_and_shifts() {
    let d = img(
        9,
        1,
        I::BW,
        Pixels::F64(vec![
            -3.7, -0.5, 0.5, 1.5, 2.5, 254.6, 255.5, 300.2, 70000.0,
        ]),
    );
    assert_eq!(
        cast(&d, BandFormat::Uchar, false).unwrap().into_pixels(),
        Pixels::U8(vec![0, 0, 0, 1, 2, 254, 255, 255, 255])
    );
    assert_eq!(
        cast(&d, BandFormat::Ushort, false).unwrap().into_pixels(),
        Pixels::U16(vec![0, 0, 0, 1, 2, 254, 255, 300, 65535])
    );
    let odd = img(
        4,
        1,
        I::BW,
        Pixels::F32(vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 255.99]),
    );
    assert_eq!(
        cast(&odd, BandFormat::Uchar, false).unwrap().into_pixels(),
        Pixels::U8(vec![0, 255, 0, 255])
    );
    let u = img(4, 1, I::BW, Pixels::U8(vec![0, 1, 128, 255]));
    assert_eq!(
        cast(&u, BandFormat::Ushort, true).unwrap().into_pixels(),
        Pixels::U16(vec![0, 511, 32768, 65535])
    );
    assert_eq!(
        cast(&u, BandFormat::Ushort, false).unwrap().into_pixels(),
        Pixels::U16(vec![0, 1, 128, 255])
    );
    let w = img(4, 1, I::Grey16, Pixels::U16(vec![0, 255, 256, 65535]));
    assert_eq!(
        cast(&w, BandFormat::Uchar, true).unwrap().into_pixels(),
        Pixels::U8(vec![0, 0, 1, 255])
    );
    assert_eq!(
        cast(&w, BandFormat::Float, true).unwrap().into_pixels(),
        Pixels::F32(vec![0.0, 255.0, 256.0, 65535.0])
    );
}

#[test]
fn flatten_truncates_and_clamps_background() {
    let rgba = img(
        4,
        4,
        I::Srgb,
        Pixels::U8(vec![
            255, 0, 0, 255, 255, 0, 0, 128, 255, 0, 0, 0, 0, 0, 255, 64,
        ]),
    );
    let f = |bg: &[f64]| flatten(&rgba, bg, 255.0).unwrap().into_pixels();
    assert_eq!(
        f(&[0.0]),
        Pixels::U8(vec![255, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 64])
    );
    assert_eq!(
        f(&[255.0, 255.0, 255.0]),
        Pixels::U8(vec![255, 0, 0, 255, 127, 127, 255, 255, 255, 191, 191, 255])
    );
    assert_eq!(
        f(&[0.0, 255.0, 0.0]),
        Pixels::U8(vec![255, 0, 0, 128, 127, 0, 0, 255, 0, 0, 191, 64])
    );
    let one = img(1, 4, I::Srgb, Pixels::U8(vec![30, 40, 50, 128]));
    assert_eq!(
        flatten(&one, &[300.0, -5.0, 2.0], 255.0)
            .unwrap()
            .into_pixels(),
        Pixels::U8(vec![142, 20, 26])
    );
    assert_eq!(
        flatten(&one, &[1.0, 2.0], 255.0).unwrap_err().to_string(),
        "linear: vector must have 1 or 3 elements"
    );
    let ga = img(1, 2, I::BW, Pixels::U8(vec![200, 128]));
    assert_eq!(
        flatten(&ga, &[100.0], 255.0).unwrap().into_pixels(),
        Pixels::U8(vec![150])
    );
    let three = img(1, 3, I::Srgb, Pixels::U8(vec![100, 200, 50]));
    assert_eq!(
        flatten(&three, &[0.0], 255.0).unwrap().into_pixels(),
        Pixels::U8(vec![19, 39])
    );
}

#[test]
fn flatten_16_bit_and_scrgb_use_their_max_alpha() {
    assert_eq!(default_max_alpha(I::Rgb16), 65535.0);
    assert_eq!(default_max_alpha(I::Grey16), 65535.0);
    assert_eq!(default_max_alpha(I::Scrgb), 1.0);
    assert_eq!(default_max_alpha(I::Srgb), 255.0);
    let w = img(1, 4, I::Rgb16, Pixels::U16(vec![65535, 0, 0, 32768]));
    assert_eq!(
        flatten(&w, &[0.0], default_max_alpha(I::Rgb16))
            .unwrap()
            .into_pixels(),
        Pixels::U16(vec![32768, 0, 0])
    );
    let g = img(1, 2, I::Grey16, Pixels::U16(vec![30000, 1000]));
    assert_eq!(
        flatten(&g, &[0.0], 65535.0).unwrap().into_pixels(),
        Pixels::U16(vec![457])
    );
    let s = img(1, 4, I::Scrgb, Pixels::F32(vec![0.5, 0.25, 0.1, 0.5]));
    assert_eq!(
        flatten(&s, &[0.0], 1.0).unwrap().into_pixels(),
        Pixels::F32(vec![0.25, 0.125, 0.05])
    );
}

#[test]
fn premultiply_and_back() {
    let p = img(
        2,
        4,
        I::Srgb,
        Pixels::U8(vec![10, 20, 30, 0, 10, 20, 30, 5]),
    );
    assert_eq!(
        unpremultiply(&p, 255.0).unwrap().into_pixels(),
        Pixels::F32(vec![0.0, 0.0, 0.0, 0.0, 510.0, 1020.0, 1530.0, 5.0])
    );
    let ga = img(1, 2, I::BW, Pixels::U8(vec![100, 200]));
    let out = premultiply(&ga, 255.0).unwrap().into_pixels();
    let Pixels::F32(v) = out else { panic!() };
    assert!((v[0] - 78.431_37).abs() < 1e-4 && v[1] == 200.0);
    let wide = img(1, 4, I::Rgb16, Pixels::U16(vec![30000, 1000, 5, 1000]));
    assert_eq!(
        premultiply(&wide, 255.0).unwrap().into_pixels(),
        Pixels::F32(vec![30000.0, 1000.0, 5.0, 1000.0])
    );
    let single = img(1, 1, I::BW, Pixels::U8(vec![30]));
    assert_eq!(premultiply(&single, 255.0).unwrap(), single);
}
