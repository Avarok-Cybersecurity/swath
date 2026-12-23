//! Differential tests against libvips 8.19 as a black box. Reference pixels come from
//! `vips jpegload in.jpg ref.raw --shrink S` (raw samples, same as `vips copy in.jpg out.v`
//! without the header); test images are encoded with `vips copy in.pnm 'out.jpg[OPTS]'`.
mod common;

use common::*;
use swath_core::Sequential;
use swath_jpeg::decode;

const MIN_PSNR: f64 = 45.0;

fn check(name: &str, jpeg: &[u8], shrinks: &[u8]) {
    for &s in shrinks {
        let ours =
            decode(jpeg, &opts(s), &Sequential).unwrap_or_else(|e| panic!("{name} 1/{s}: {e}"));
        let theirs = vips_decode(jpeg, s);
        let p = psnr(&ours.pixels, &theirs);
        println!(
            "{name} 1/{s}: {}x{}x{} PSNR {p:.2} dB",
            ours.width, ours.height, ours.bands
        );
        assert!(
            p >= MIN_PSNR,
            "{name} at 1/{s}: PSNR {p:.2} dB < {MIN_PSNR}"
        );
        assert!(!ours.truncated, "{name}");
    }
}

#[test]
fn synthetic_images_across_modes_match_vips() {
    if !have_vips() {
        return;
    }
    let sizes = [(1, 1), (7, 5), (17, 9), (64, 48), (101, 67), (250, 131)];
    let modes = [
        "Q=75,subsample_mode=on",
        "Q=95,subsample_mode=off",
        "Q=50,subsample_mode=on,interlace",
        "Q=90,subsample_mode=off,interlace",
        "Q=75,subsample_mode=on,restart_interval=3",
        "Q=30,subsample_mode=on,interlace,restart_interval=1",
        "Q=85,optimize_coding",
    ];
    for (i, &(w, h)) in sizes.iter().enumerate() {
        for (m, mode) in modes.iter().enumerate() {
            for bands in [1usize, 3] {
                let px = synthetic(w, h, bands, (i * 31 + m * 7 + bands) as u64);
                let jpeg = vips_jpeg(&px, w, h, bands, mode);
                let shrinks: &[u8] = if w >= 8 && h >= 8 {
                    &[1, 2, 4, 8]
                } else {
                    &[1]
                };
                check(&format!("{w}x{h}x{bands} [{mode}]"), &jpeg, shrinks);
            }
        }
    }
}

#[test]
fn cmyk_matches_vips() {
    if !have_vips() {
        return;
    }
    let (w, h) = (45, 37);
    let px = synthetic(w, h, 4, 99);
    let jpeg = vips_jpeg(&px, w, h, 4, "Q=90");
    let ours = decode(&jpeg, &opts(1), &Sequential).expect("decode");
    assert_eq!(
        (ours.bands, ours.interpretation),
        (4, swath_core::Interpretation::Cmyk)
    );
    check("cmyk", &jpeg, &[1, 2, 4]);
}

#[test]
fn fixtures_match_vips() {
    if !have_vips() {
        return;
    }
    for (name, data) in fixtures() {
        check(&name, &data, &[1, 2, 4, 8]);
    }
}

#[test]
fn unusual_sampling_and_rgb_match_vips() {
    if !have_vips() || !have_cjpeg() {
        return;
    }
    let cases: [&[&str]; 9] = [
        &["-sample", "1x2"],
        &["-sample", "1x2", "-progressive"],
        &["-sample", "4x1"],
        &["-sample", "1x4", "-restart", "1"],
        &["-sample", "2x2,1x2,1x2"],
        &["-sample", "4x2"],
        &["-sample", "3x1"],
        &["-sample", "2x2,2x1,1x1", "-progressive"],
        &["-rgb"],
    ];
    for (i, args) in cases.iter().enumerate() {
        for &(w, h) in &[(101usize, 67usize), (64, 48)] {
            let px = synthetic(w, h, 3, 1000 + i as u64);
            let jpeg = cjpeg(&px, w, h, args);
            check(&format!("{w}x{h} cjpeg {args:?}"), &jpeg, &[1, 2, 4, 8]);
        }
    }
}
