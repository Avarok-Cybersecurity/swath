//! Exhaustive checks over all 2^24 sRGB colours. Slow in debug builds, so ignored by default:
//! `cargo test --release -p swath-core --test colour_exhaustive -- --ignored`.
use swath_core::colour::colourspace;
use swath_core::{Image, Interpretation as I, Pixels, Sequential};

fn all_colours() -> Image {
    let v: Vec<u8> = (0u32..1 << 24)
        .flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8])
        .collect();
    Image::new(4096, 4096, 3, I::Srgb, Pixels::U8(v)).unwrap()
}

/// `sharpen` copies a pixel whose L does not change instead of converting it to LabS and back;
/// that shortcut is only valid because the round trip is the identity for every 8-bit colour.
/// The forward half is rebuilt here from the public f64 functions in the order `sharpen` uses.
#[test]
#[ignore]
fn srgb_labs_srgb_is_the_identity_for_every_colour() {
    use swath_core::colour::lab::{lab_to_labs, labs_to_lab, xyz_to_lab, RGB_TO_XYZ};
    use swath_core::colour::transfer::srgb_to_linear;
    let img = all_colours();
    let Pixels::U8(a) = img.pixels() else {
        panic!()
    };
    let lab: Vec<f64> = a
        .chunks_exact(3)
        .flat_map(|p| {
            let v = [0, 1, 2].map(|i| srgb_to_linear(p[i] as f64 / 255.0));
            let xyz = [0, 1, 2].map(|r| {
                (RGB_TO_XYZ[r][0] * v[0] + RGB_TO_XYZ[r][1] * v[1] + RGB_TO_XYZ[r][2] * v[2])
                    * 100.0
            });
            labs_to_lab(lab_to_labs(xyz_to_lab(xyz)))
        })
        .collect();
    let rt = Image::new(4096, 4096, 3, I::Lab, Pixels::F64(lab)).unwrap();
    let back = colourspace(&rt, I::Srgb, I::Lab, &Sequential).unwrap();
    let Pixels::U8(b) = back.pixels() else {
        panic!()
    };
    let bad = a
        .chunks_exact(3)
        .zip(b.chunks_exact(3))
        .filter(|(p, q)| p != q)
        .count();
    assert_eq!(bad, 0, "{bad} colours change in the LabS round trip");
}

/// Every grey level survives b-w → LabS → b-w (the same shortcut for one-band images).
#[test]
fn bw_labs_bw_is_the_identity() {
    use swath_core::colour::lab::{lab_to_labs, labs_to_lab, xyz_to_lab, RGB_TO_XYZ};
    use swath_core::colour::transfer::srgb_to_linear;
    let lab: Vec<f64> = (0..=255u32)
        .flat_map(|g| {
            let y = srgb_to_linear(g as f64 / 255.0);
            let xyz = [0, 1, 2].map(|r| {
                (RGB_TO_XYZ[r][0] * y + RGB_TO_XYZ[r][1] * y + RGB_TO_XYZ[r][2] * y) * 100.0
            });
            labs_to_lab(lab_to_labs(xyz_to_lab(xyz)))
        })
        .collect();
    let rt = Image::new(256, 1, 3, I::Lab, Pixels::F64(lab)).unwrap();
    let back = colourspace(&rt, I::BW, I::Lab, &Sequential).unwrap();
    assert_eq!(back.into_pixels(), Pixels::U8((0..=255).collect()));
}
