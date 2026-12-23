//! Unit tests of the filters (values from docs/spec/04-behaviour-ops.md and black-box runs of
//! `vips gaussblur|conv|sharpen …`).
use swath_core::ops::*;
use swath_core::{Image, Interpretation as I, Pixels, Sequential};

fn u8s(img: &Image) -> Vec<u8> {
    match img.pixels() {
        Pixels::U8(v) => v.clone(),
        _ => panic!("not uchar"),
    }
}

#[test]
fn gaussmat_taps() {
    let t = |s| gaussmat(s, 0.2, Precision::Integer, 1001).unwrap();
    assert_eq!(t(1.0), (vec![12.0, 20.0, 12.0], 44.0));
    assert_eq!(t(1.5), (vec![8.0, 16.0, 20.0, 16.0, 8.0], 68.0));
    assert_eq!(t(2.0), (vec![6.0, 12.0, 18.0, 20.0, 18.0, 12.0, 6.0], 92.0));
    assert_eq!(t(0.5), (vec![20.0], 20.0));
    let (f, s) = gaussmat(1.0, 0.2, Precision::Float, 1001).unwrap();
    assert!((f[0] - 0.60653).abs() < 1e-5 && (s - 2.21306).abs() < 1e-5);
    assert!(gaussmat(1000.0, 0.001, Precision::Integer, 1001).is_err());
}

#[test]
fn gaussblur_impulses() {
    let mut v = vec![0u8; 81];
    v[40] = 255;
    let img = Image::new(9, 9, 1, I::BW, Pixels::U8(v)).unwrap();
    let one = u8s(&gaussblur(&img, 1.0, 0.2, Precision::Integer, &Sequential).unwrap());
    assert_eq!(&one[36..45], [0, 0, 0, 32, 53, 32, 0, 0, 0]);
    let two = u8s(&gaussblur(&img, 2.0, 0.2, Precision::Integer, &Sequential).unwrap());
    assert_eq!(&two[36..45], [0, 4, 7, 11, 12, 11, 7, 4, 0]);
    let mut c = vec![0u8; 81];
    c[0] = 255;
    let corner = u8s(&gaussblur(
        &Image::new(9, 9, 1, I::BW, Pixels::U8(c)).unwrap(),
        1.0,
        0.2,
        Precision::Integer,
        &Sequential,
    )
    .unwrap());
    assert_eq!(
        [corner[0], corner[1], corner[9], corner[10]],
        [134, 51, 51, 19]
    );
    assert_eq!(
        gaussblur(&img, 0.0, 0.2, Precision::Integer, &Sequential).unwrap(),
        img
    );
}

#[test]
fn gaussblur_flat_gain_of_fixed_point() {
    // vips gaussblur in.v out.v 0.5 --min-ampl 0.1 on a flat 200: 194 (weights 7 49 7 / 64).
    let flat = Image::new(15, 15, 1, I::BW, Pixels::U8(vec![200; 225])).unwrap();
    assert_eq!(
        u8s(&gaussblur(&flat, 0.5, 0.1, Precision::Integer, &Sequential).unwrap())[112],
        194
    );
    assert_eq!(
        u8s(&gaussblur(&flat, 1.0, 0.1, Precision::Integer, &Sequential).unwrap())[112],
        204
    );
    assert_eq!(
        u8s(&gaussblur(&flat, 3.0, 0.2, Precision::Integer, &Sequential).unwrap())[112],
        202
    );
}

#[test]
fn gaussblur_float_and_errors() {
    let mut v = vec![0f32; 81];
    v[40] = 1.0;
    let img = Image::new(9, 9, 1, I::BW, Pixels::F32(v)).unwrap();
    let Pixels::F32(o) = gaussblur(&img, 1.0, 0.2, Precision::Integer, &Sequential)
        .unwrap()
        .into_pixels()
    else {
        panic!()
    };
    assert!((o[40] - 0.2066).abs() < 1e-4 && (o[39] - 0.1240).abs() < 1e-4);
    let Pixels::F32(o) = gaussblur(&img, 1.0, 0.2, Precision::Float, &Sequential)
        .unwrap()
        .into_pixels()
    else {
        panic!()
    };
    assert!((o[40] - 0.2042).abs() < 1e-4 && (o[39] - 0.1238).abs() < 1e-4);
    for s in [-1.0, 1001.0, f64::NAN] {
        assert_eq!(
            gaussblur(&img, s, 0.2, Precision::Integer, &Sequential)
                .unwrap_err()
                .to_string(),
            "gaussblur: parameter sigma not set"
        );
    }
    assert!(gaussblur(&img, 1.0, 0.2, Precision::Approximate, &Sequential).is_err());
}

fn ramp() -> Image {
    let mut v: Vec<u8> = (0..5).flat_map(|_| (0..8).map(|x| x * 30)).collect();
    v[19] = 255;
    Image::new(8, 5, 1, I::BW, Pixels::U8(v)).unwrap()
}

#[test]
fn conv_precisions() {
    let mask = Mask::new(
        3,
        3,
        8.0,
        0.0,
        vec![-1., -1., -1., -1., 16., -1., -1., -1., -1.],
    )
    .unwrap();
    let f = conv(&ramp(), &mask, Precision::Float, &Sequential).unwrap();
    let Pixels::F32(v) = f.pixels() else { panic!() };
    assert_eq!((v[0], v[7], v[19], v[10]), (-11.25, 221.25, 420.0, 39.375));
    let i = u8s(&conv(&ramp(), &mask, Precision::Integer, &Sequential).unwrap());
    assert_eq!((i[0], i[7], i[19], i[10]), (0, 221, 255, 39));
    let off = Mask::new(3, 3, 8.0, 10.5, mask.coeffs().to_vec()).unwrap();
    assert_eq!(
        u8s(&conv(&ramp(), &off, Precision::Integer, &Sequential).unwrap())[10],
        49
    );
    let huge = Mask::new(1, 1, 3.0, 0.0, vec![1e8]).unwrap();
    assert_eq!(
        u8s(&conv(&ramp(), &huge, Precision::Integer, &Sequential).unwrap())[1],
        255
    );
    let third = Mask::new(1, 1, 3.0, 0.0, vec![1.0]).unwrap();
    assert_eq!(
        &u8s(&conv(&ramp(), &third, Precision::Integer, &Sequential).unwrap())[..4],
        [0, 10, 20, 30]
    );
    let halves = Mask::new(1, 1, 4.0, 0.0, vec![1.0]).unwrap();
    assert_eq!(
        &u8s(&conv(&ramp(), &halves, Precision::Integer, &Sequential).unwrap())[..4],
        [0, 8, 15, 23]
    );
    assert!(Mask::new(2, 2, 0.0, 0.0, vec![1.0; 4]).is_err());
    assert!(Mask::new(2, 2, 1.0, 0.0, vec![1.0; 3]).is_err());
}

fn step(lo: u8, hi: u8, bands: u32, it: I) -> Image {
    let row: Vec<u8> = (0..12)
        .flat_map(|x| vec![if x < 6 { lo } else { hi }; bands as usize])
        .collect();
    Image::new(12, 7, bands, it, Pixels::U8(row.repeat(7))).unwrap()
}

const DEFAULT: Sharpen = Sharpen {
    sigma: 0.5,
    x1: 2.0,
    y2: 10.0,
    y3: 20.0,
    m1: 0.0,
    m2: 3.0,
};

#[test]
fn sharpen_steps_and_errors() {
    let row = |p: &Sharpen| {
        u8s(&sharpen(&step(100, 150, 3, I::Srgb), p, &Sequential).unwrap())[..36]
            .chunks(3)
            .map(|c| c[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(&row(&DEFAULT)[4..8], [100, 98, 152, 150]);
    assert_eq!(
        &row(&Sharpen {
            sigma: 2.0,
            ..DEFAULT
        })[3..9],
        [100, 84, 59, 177, 167, 150]
    );
    assert_eq!(&row(&Sharpen { m2: 1.0, ..DEFAULT })[5..7], [99, 151]);
    assert_eq!(
        &row(&Sharpen {
            m1: 1.0,
            x1: 100.0,
            ..DEFAULT
        })[5..7],
        [95, 156]
    );
    assert_eq!(
        sharpen(&step(120, 122, 3, I::Srgb), &DEFAULT, &Sequential).unwrap(),
        step(120, 122, 3, I::Srgb)
    );
    let mb = step(1, 2, 1, I::Multiband);
    assert_eq!(
        sharpen(&mb, &DEFAULT, &Sequential).unwrap_err().to_string(),
        "vips_colourspace: no known route from 'labs' to 'multiband'"
    );
    assert_eq!(
        sharpen(
            &step(1, 2, 3, I::Srgb),
            &Sharpen {
                sigma: 0.0,
                ..DEFAULT
            },
            &Sequential
        )
        .unwrap_err()
        .to_string(),
        "sharpen: parameter sigma not set"
    );
    assert_eq!(
        sharpen(
            &step(1, 2, 3, I::Srgb),
            &Sharpen {
                m2: -1.0,
                ..DEFAULT
            },
            &Sequential
        )
        .unwrap_err()
        .to_string(),
        "sharpen: parameter m2 not set"
    );
    let bw = sharpen(&step(100, 150, 1, I::BW), &DEFAULT, &Sequential).unwrap();
    assert_eq!((bw.interpretation, bw.bands()), (I::BW, 1));
}
