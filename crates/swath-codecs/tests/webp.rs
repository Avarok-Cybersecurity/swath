//! WebP load and save. Oracle measurements (vips 8.19.0) behind the expectations:
//! `vips copy "w.webp[scale=S]" s.v; vipsheader s.v` for the scaled sizes, `[page=1]`/`[n=2]`
//! on a still image (loads, ignored), and truncated/corrupted files at every `fail_on`.
mod support;

use support::*;
use swath_codecs::{webp_load, webp_save, WebpLoaded};
use swath_core::{Image, Interpretation, Pixels, Sequential};

fn load(f: &[u8]) -> WebpLoaded {
    webp_load(f, &webp_load_opts()).unwrap()
}

fn lossless(img: &Image) -> Vec<u8> {
    webp_save(img, &webp_save_opts(true), &Sequential).unwrap()
}

#[test]
fn lossless_round_trip_is_exact() {
    for bands in [3, 4] {
        let img = image_u8(67, 41, bands, Interpretation::Srgb, bands);
        let back = load(&lossless(&img));
        assert_eq!(
            (back.image.bands(), back.image.interpretation),
            (bands, Interpretation::Srgb)
        );
        assert_eq!(back.image.pixels(), img.pixels());
    }
}

#[test]
fn grey_comes_back_as_rgb() {
    let img = image_u8(9, 5, 1, Interpretation::BW, 2);
    let back = load(&lossless(&img));
    let (Pixels::U8(g), Pixels::U8(rgb)) = (img.pixels(), back.image.pixels()) else {
        panic!()
    };
    assert_eq!(back.image.bands(), 3);
    assert!(rgb.chunks(3).zip(g).all(|(p, &v)| p == [v, v, v]));
}

#[test]
fn sixteen_bit_input_is_shifted_to_eight() {
    let img = Image::new(
        2,
        1,
        3,
        Interpretation::Rgb16,
        Pixels::U16(vec![300, 65535, 0, 256, 512, 1024]),
    )
    .unwrap();
    assert_eq!(
        load(&lossless(&img)).image.pixels(),
        &Pixels::U8(vec![1, 255, 0, 1, 2, 4])
    );
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-12)).log10()
}

#[test]
fn lossy_is_close_and_quality_orders_size() {
    let w = 128;
    let px: Vec<u8> = (0..w * w * 3)
        .map(|i| ((i / 3 % w + i / 3 / w) / 2) as u8)
        .collect();
    let img = Image::new(
        w as u32,
        w as u32,
        3,
        Interpretation::Srgb,
        Pixels::U8(px.clone()),
    )
    .unwrap();
    let mut sizes = Vec::new();
    for q in [10, 50, 90] {
        let mut o = webp_save_opts(false);
        o.q = q;
        let file = webp_save(&img, &o, &Sequential).unwrap();
        assert_eq!(
            &file[12..16],
            b"VP8 ",
            "no metadata, no alpha: simple lossy container"
        );
        let Pixels::U8(back) = load(&file).image.into_pixels() else {
            panic!()
        };
        assert!(
            psnr(&px, &back) > if q >= 50 { 30.0 } else { 20.0 },
            "q {q}: {}",
            psnr(&px, &back)
        );
        sizes.push(file.len());
    }
    assert!(sizes[0] < sizes[2], "{sizes:?}");
}

#[test]
fn metadata_round_trips_and_keep_none_drops_it() {
    let mut img = image_u8(16, 16, 4, Interpretation::Srgb, 4);
    img.meta.icc = Some(vec![7; 100]);
    img.meta.exif =
        Some(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec());
    img.meta.xmp = Some(b"<x:xmpmeta/>".to_vec());
    let back = load(&lossless(&img)).image;
    assert_eq!(
        (&back.meta.icc, &back.meta.exif, &back.meta.xmp),
        (&img.meta.icc, &img.meta.exif, &img.meta.xmp)
    );
    assert_eq!((back.meta.orientation, back.meta.xres), (Some(6), 1.0));
    let mut o = webp_save_opts(true);
    o.keep = KEEP_NONE;
    let bare = webp_save(&img, &o, &Sequential).unwrap();
    assert_eq!(&bare[12..16], b"VP8L");
    let m = load(&bare).image.meta;
    assert_eq!((m.icc, m.exif, m.xmp), (None, None, None));
}

#[test]
fn scale_reports_rint_size() {
    let file = lossless(&image_u8(63, 47, 3, Interpretation::Srgb, 1));
    let five = lossless(&image_u8(5, 3, 3, Interpretation::Srgb, 1));
    let sized = |f: &[u8], scale: f64| {
        let mut o = webp_load_opts();
        o.scale = scale;
        webp_load(f, &o).map(|l| l.scaled_size)
    };
    assert_eq!(sized(&file, 1.0).unwrap(), None);
    assert_eq!(sized(&file, 0.5).unwrap(), Some((32, 24)));
    assert_eq!(sized(&file, 0.3).unwrap(), Some((19, 14)));
    assert_eq!(sized(&file, 2.0).unwrap(), Some((126, 94)));
    assert_eq!(sized(&five, 0.5).unwrap(), Some((2, 2)));
    assert_eq!(sized(&five, 0.7).unwrap(), Some((4, 2)));
    assert_eq!(
        sized(&file, 0.01).unwrap_err().message,
        "bad image dimensions"
    );
    assert!(
        sized(&file, 0.0).is_err()
            && sized(&file, f64::NAN).is_err()
            && sized(&file, 2000.0).is_err()
    );
}

/// An animated WebP (RFC 9649 section 5.3) whose frames are the VP8L chunks of `frames`.
fn animated(frames: &[Vec<u8>], w: u32, h: u32) -> Vec<u8> {
    let le24 = |v: u32| v.to_le_bytes()[..3].to_vec();
    let mut body = b"WEBP".to_vec();
    body.extend(b"VP8X");
    body.extend(10u32.to_le_bytes());
    body.extend([0x12, 0, 0, 0]);
    body.extend(le24(w - 1));
    body.extend(le24(h - 1));
    body.extend(b"ANIM");
    body.extend(6u32.to_le_bytes());
    body.extend([0, 0, 0, 0, 0, 0]);
    for f in frames {
        let vp8l = &f[12..];
        let mut anmf = [le24(0), le24(0), le24(w - 1), le24(h - 1), le24(100)].concat();
        anmf.push(0);
        anmf.extend_from_slice(vp8l);
        body.extend(b"ANMF");
        body.extend((anmf.len() as u32).to_le_bytes());
        body.extend(&anmf);
        if anmf.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

#[test]
fn animated_first_frame_only() {
    let mut o = webp_save_opts(true);
    o.keep = KEEP_NONE;
    let a = image_u8(10, 6, 4, Interpretation::Srgb, 1);
    let b = image_u8(10, 6, 4, Interpretation::Srgb, 2);
    let frames = [
        webp_save(&a, &o, &Sequential).unwrap(),
        webp_save(&b, &o, &Sequential).unwrap(),
    ];
    let file = animated(&frames, 10, 6);
    let l = load(&file);
    assert_eq!((l.frames, l.image.pixels()), (2, a.pixels()));
    for (page, n) in [(1, 1), (0, 2), (0, -1)] {
        let mut lo = webp_load_opts();
        (lo.page, lo.n) = (page, n);
        assert!(webp_load(&file, &lo)
            .unwrap_err()
            .message
            .contains("first frame"));
    }
    let still = lossless(&a);
    let mut lo = webp_load_opts();
    (lo.page, lo.n) = (5, -1);
    assert!(
        webp_load(&still, &lo).is_ok(),
        "page/n are ignored for still images"
    );
}

#[test]
fn damaged_files_and_limits() {
    let file = lossless(&image_u8(64, 48, 3, Interpretation::Srgb, 3));
    assert!(webp_load(&file[..file.len() * 2 / 3], &webp_load_opts()).is_err());
    assert!(webp_load(&file[..20], &webp_load_opts()).is_err());
    assert!(webp_load(b"RIFF\0\0\0\0WEBPjunk", &webp_load_opts()).is_err());
    let mut o = webp_load_opts();
    o.max_pixels = 64 * 48 - 1;
    assert!(webp_load(&file, &o)
        .unwrap_err()
        .message
        .contains("more than"));
}

#[test]
fn unsupported_save_options_fail() {
    let img = image_u8(4, 4, 3, Interpretation::Srgb, 1);
    let flags: [fn(&mut swath_codecs::WebpsaveOptions); 7] = [
        |o| o.near_lossless = true,
        |o| o.smart_subsample = true,
        |o| o.smart_deblock = true,
        |o| o.min_size = true,
        |o| o.mixed = true,
        |o| o.target_size = 1000,
        |o| o.effort = 7,
    ];
    for f in flags {
        let mut o = webp_save_opts(false);
        f(&mut o);
        assert!(webp_save(&img, &o, &Sequential).is_err());
    }
    let wide = Image::new(16384, 1, 1, Interpretation::BW, Pixels::U8(vec![0; 16384])).unwrap();
    assert!(webp_save(&wide, &webp_save_opts(true), &Sequential).is_err());
}
