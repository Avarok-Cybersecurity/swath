//! Unit tests of `colourspace` (values from docs/spec/04-behaviour-ops.md and black-box runs of
//! `vips colourspace in.v out.v <target>`).
use swath_core::colour::lab::{lab_to_labs, labs_to_lab};
use swath_core::colour::transfer::{linear_to_srgb, srgb_to_linear};
use swath_core::colour::{colourspace, hsv};
use swath_core::{Image, Interpretation as I, Pixels, Sequential};

fn rgb(v: Vec<u8>, bands: u32) -> Image {
    Image::new(v.len() as u32 / bands, 1, bands, I::Srgb, Pixels::U8(v)).unwrap()
}

fn to(img: &Image, t: I) -> Pixels {
    colourspace(img, t, img.interpretation, &Sequential)
        .unwrap()
        .into_pixels()
}

#[test]
fn transfer_curve() {
    assert!((srgb_to_linear(128.0 / 255.0) - 0.21586).abs() < 1e-5);
    assert!((srgb_to_linear(64.0 / 255.0) - 0.05127).abs() < 1e-5);
    for i in 0..=255 {
        let v = i as f64 / 255.0;
        assert!((linear_to_srgb(srgb_to_linear(v)) - v).abs() < 1e-12);
    }
}

#[test]
fn luminance_and_16_bit_routes() {
    let c = rgb(
        vec![
            0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 128, 128, 128, 10, 200, 90,
        ],
        3,
    );
    assert_eq!(
        to(&c, I::BW),
        Pixels::U8(vec![0, 255, 127, 220, 76, 128, 173])
    );
    assert_eq!(
        to(&c, I::Grey16),
        Pixels::U16(vec![0, 65535, 32665, 56523, 19522, 32896, 44616])
    );
    let Pixels::U16(w) = to(&c, I::Rgb16) else {
        panic!()
    };
    assert_eq!(&w[15..], [32768, 32768, 32768, 2560, 51200, 23040]);
    let odd = rgb(vec![1, 3, 255], 3);
    assert_eq!(to(&odd, I::Rgb16), Pixels::U16(vec![511, 1023, 65535]));
    let wide = Image::new(1, 1, 3, I::Rgb16, Pixels::U16(vec![255, 256, 65535])).unwrap();
    assert_eq!(to(&wide, I::Srgb), Pixels::U8(vec![0, 1, 255]));
    let g16 = Image::new(
        4,
        1,
        1,
        I::Grey16,
        Pixels::U16(vec![127, 128, 32767, 65535]),
    )
    .unwrap();
    assert_eq!(to(&g16, I::BW), Pixels::U8(vec![0, 1, 128, 255]));
    assert_eq!(
        to(&g16, I::Srgb),
        Pixels::U8(vec![0, 0, 0, 0, 0, 0, 127, 127, 127, 255, 255, 255])
    );
}

#[test]
fn grey_sources() {
    let bw = Image::new(4, 1, 1, I::BW, Pixels::U8(vec![0, 64, 128, 255])).unwrap();
    assert_eq!(
        to(&bw, I::Srgb),
        Pixels::U8(vec![0, 0, 0, 64, 64, 64, 128, 128, 128, 255, 255, 255])
    );
    let Pixels::F32(s) = to(&bw, I::Scrgb) else {
        panic!()
    };
    assert!((s[3] - 0.0513).abs() < 1e-4 && (s[6] - 0.21586).abs() < 1e-4 && s[9] == 1.0);
    let mb = Image::new(1, 1, 1, I::Multiband, Pixels::U8(vec![100])).unwrap();
    let lab = colourspace(&mb, I::Lab, I::Multiband, &Sequential).unwrap();
    let Pixels::F32(l) = lab.pixels() else {
        panic!()
    };
    assert!((l[0] - 42.3746).abs() < 1e-3);
}

#[test]
fn alpha_is_rescaled() {
    let rgba = rgb(vec![101, 101, 101, 101], 4);
    assert_eq!(to(&rgba, I::Rgb16), Pixels::U16(vec![26111; 4]));
    let Pixels::F32(s) = to(&rgba, I::Scrgb) else {
        panic!()
    };
    assert!((s[3] - 101.0 / 255.0).abs() < 1e-6);
    let ga = Image::new(1, 1, 2, I::Grey16, Pixels::U16(vec![40000, 40000])).unwrap();
    assert_eq!(to(&ga, I::BW), Pixels::U8(vec![155, 155]));
    let bwa = Image::new(1, 1, 2, I::BW, Pixels::U8(vec![101, 101])).unwrap();
    assert_eq!(to(&bwa, I::Grey16), Pixels::U16(vec![25957, 25957]));
    let s = Image::new(1, 1, 4, I::Scrgb, Pixels::F32(vec![0.5, 0.5, 0.5, 0.5])).unwrap();
    assert_eq!(to(&s, I::Srgb), Pixels::U8(vec![188, 188, 188, 127]));
}

#[test]
fn labs_and_lch() {
    assert_eq!(lab_to_labs([100.0, 0.0052, -0.0106]), [32767, 1, -2]);
    assert_eq!(
        lab_to_labs([53.2329, 80.1093, 67.22]),
        [17442, 20507, 17208]
    );
    let back = labs_to_lab([32767, 256, -512]);
    assert!((back[0] - 100.0).abs() < 1e-9 && back[1] == 1.0 && back[2] == -2.0);
    let c = rgb(vec![255, 0, 0], 3);
    let Pixels::F32(l) = to(&c, I::Lch) else {
        panic!()
    };
    assert!((l[1] - 104.576).abs() < 1e-3 && (l[2] - 40.0001).abs() < 1e-3);
}

#[test]
fn hsv_values() {
    let c = rgb(
        vec![
            10, 200, 90, 200, 10, 90, 200, 90, 10, 90, 10, 200, 255, 0, 1, 3, 2, 1,
        ],
        3,
    );
    assert_eq!(
        to(&c, I::Hsv),
        Pixels::U8(vec![
            102, 242, 200, 237, 242, 200, 17, 242, 200, 187, 242, 200, 254, 255, 255, 21, 170, 3
        ])
    );
    let h = Image::new(
        4,
        1,
        3,
        I::Hsv,
        Pixels::U8(vec![
            102, 242, 200, 0, 255, 255, 250, 255, 255, 30, 100, 100,
        ]),
    )
    .unwrap();
    assert_eq!(
        to(&h, I::Srgb),
        Pixels::U8(vec![10, 200, 86, 255, 0, 0, 255, 0, 30, 100, 88, 60])
    );
    assert_eq!(hsv::rgb_to_hsv([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
}

#[test]
fn routes_that_do_not_exist() {
    let c = rgb(vec![1, 2, 3], 3);
    for (t, name) in [
        (I::Multiband, "multiband"),
        (I::Matrix, "matrix"),
        (I::Rgb, "rgb"),
        (I::Cmyk, "cmyk"),
    ] {
        assert_eq!(
            colourspace(&c, t, I::Srgb, &Sequential)
                .unwrap_err()
                .to_string(),
            format!("vips_colourspace: no known route from 'srgb' to '{name}'")
        );
    }
    assert!(colourspace(&c, I::Labs, I::Srgb, &Sequential).is_err());
    let same = colourspace(&c, I::Srgb, I::Srgb, &Sequential).unwrap();
    assert_eq!(same, c);
}
