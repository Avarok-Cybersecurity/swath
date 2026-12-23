//! PNG save rules. Expectations measured with the oracle (vips 8.19.0) on equivalent images:
//! `vips copy in.v "o.png[bitdepth=N]"` then `vipsheader -a o.png` / `vips getpoint o.png 0 0`,
//! and the chunk lists of `vips copy in.png out.png` / `out.png[keep=none]`.
mod support;

use std::io::Read;

use support::*;
use swath_codecs::{png_load, png_save, FailOn, PngBitDepth, PngFilter};
use swath_core::{Image, Interpretation, Pixels, Sequential};

fn save(img: &Image, f: impl FnOnce(&mut swath_codecs::PngsaveOptions)) -> Vec<u8> {
    let mut o = png_save_opts();
    f(&mut o);
    png_save(img, &o, &Sequential).unwrap()
}

fn reload(file: &[u8]) -> swath_codecs::PngLoaded {
    png_load(file, &png_load_opts(FailOn::Warning)).unwrap()
}

fn one(interp: Interpretation, px: Pixels, bands: u32) -> Image {
    let n = px.len() as u32 / bands;
    Image::new(n, 1, bands, interp, px).unwrap()
}

#[test]
fn bitdepth_from_image_and_explicit() {
    let rgb16 = one(Interpretation::Rgb16, Pixels::U16(vec![300; 3]), 3);
    let srgb16 = one(Interpretation::Srgb, Pixels::U16(vec![300; 3]), 3);
    let cases: [(&Image, PngBitDepth, Pixels); 6] = [
        (&rgb16, PngBitDepth::FromImage, Pixels::U16(vec![300; 3])),
        (&rgb16, PngBitDepth::Bits(8), Pixels::U8(vec![1; 3])),
        (&rgb16, PngBitDepth::Bits(16), Pixels::U16(vec![300; 3])),
        (&srgb16, PngBitDepth::FromImage, Pixels::U8(vec![255; 3])),
        (&srgb16, PngBitDepth::Bits(8), Pixels::U8(vec![255; 3])),
        (&srgb16, PngBitDepth::Bits(16), Pixels::U16(vec![65535; 3])),
    ];
    for (img, depth, want) in cases {
        let got = reload(&save(img, |o| o.bitdepth = depth));
        assert_eq!(
            got.image.pixels(),
            &want,
            "{:?} {depth:?}",
            img.interpretation
        );
    }
    let rgb = one(Interpretation::Srgb, Pixels::U8(vec![200; 3]), 3);
    assert_eq!(
        reload(&save(&rgb, |o| o.bitdepth = PngBitDepth::Bits(16)))
            .image
            .pixels(),
        &Pixels::U16(vec![51200; 3])
    );
    let bw = one(Interpretation::BW, Pixels::U8(vec![200]), 1);
    assert_eq!(
        reload(&save(&bw, |o| o.bitdepth = PngBitDepth::Bits(16)))
            .image
            .pixels(),
        &Pixels::U16(vec![51400])
    );
}

#[test]
fn low_depth_grey_keeps_low_bits() {
    let ramp: Vec<u8> = (0..=255).collect();
    let bw = one(Interpretation::BW, Pixels::U8(ramp.clone()), 1);
    for (depth, scale) in [(4u8, 17u8), (2, 85)] {
        let l = reload(&save(&bw, |o| o.bitdepth = PngBitDepth::Bits(depth)));
        assert_eq!(l.bits_per_sample, depth);
        let mask = (1u8 << depth) - 1;
        let want: Vec<u8> = ramp.iter().map(|v| (v & mask) * scale).collect();
        assert_eq!(l.image.pixels(), &Pixels::U8(want), "bitdepth {depth}");
    }
    let l = reload(&save(&bw, |o| o.bitdepth = PngBitDepth::Bits(1)));
    let want: Vec<u8> = ramp.iter().map(|&v| if v == 0 { 0 } else { 255 }).collect();
    assert_eq!(l.image.pixels(), &Pixels::U8(want));
}

#[test]
fn rejected_options() {
    let rgb = image_u8(4, 4, 3, Interpretation::Srgb, 1);
    let err = |f: &dyn Fn(&mut swath_codecs::PngsaveOptions)| {
        let mut o = png_save_opts();
        f(&mut o);
        png_save(&rgb, &o, &Sequential).unwrap_err().message
    };
    assert!(err(&|o| o.palette = true).contains("palette"));
    assert!(err(&|o| o.bitdepth = PngBitDepth::Bits(4)).contains("palette"));
    assert!(err(&|o| o.bitdepth = PngBitDepth::Bits(12)).contains("bitdepth"));
    assert!(err(&|o| o.compression = 10).contains("compression"));
    assert!(err(&|o| o.dither = 1.5).contains("dither"));
    let five = Image::new(1, 1, 5, Interpretation::Multiband, Pixels::U8(vec![0; 5])).unwrap();
    assert!(png_save(&five, &png_save_opts(), &Sequential).is_err());
}

fn chunk_names(file: &[u8]) -> Vec<String> {
    chunks(file)
        .iter()
        .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
        .collect()
}

#[test]
fn chunk_order_and_metadata_round_trip() {
    let mut img = image_u8(300, 200, 3, Interpretation::Srgb, 3);
    img.meta.icc = Some((0..3144u32).map(|i| (i * 13 % 256) as u8).collect());
    img.meta.exif = Some(b"MM\0*\0\0\0\x08\0\0\0\0\0\0".to_vec());
    img.meta.xmp = Some(b"<x:xmpmeta/>".to_vec());
    (img.meta.xres, img.meta.yres) = (2.834, 1.0);
    let file = save(&img, |_| {});
    let names = chunk_names(&file);
    let idats = names.iter().filter(|n| *n == "IDAT").count();
    let mut want = vec!["IHDR", "iCCP", "eXIf", "pHYs", "iTXt"];
    want.extend(std::iter::repeat_n("IDAT", idats));
    want.push("IEND");
    assert_eq!(names, want);
    let all = chunks(&file);
    assert!(all
        .iter()
        .filter(|(k, _)| k == b"IDAT")
        .rev()
        .skip(1)
        .all(|(_, d)| d.len() == 8192));
    let phys = &all.iter().find(|(k, _)| k == b"pHYs").unwrap().1;
    assert_eq!(phys, &[0, 0, 0x0b, 0x12, 0, 0, 0x03, 0xe8, 1]);
    let iccp = &all.iter().find(|(k, _)| k == b"iCCP").unwrap().1;
    assert!(iccp.starts_with(b"icc\0\0"));
    let back = reload(&file).image;
    assert_eq!(
        (&back.meta.icc, &back.meta.exif, &back.meta.xmp),
        (&img.meta.icc, &img.meta.exif, &img.meta.xmp)
    );
    assert_eq!(back.pixels(), img.pixels());
}

#[test]
fn keep_none_writes_only_phys_and_profile_overrides() {
    let mut img = image_u8(8, 8, 3, Interpretation::Srgb, 3);
    img.meta.icc = Some(vec![1, 2, 3]);
    img.meta.exif = Some(b"II*\0\x08\0\0\0\0\0".to_vec());
    (img.meta.xres, img.meta.yres) = (1.0, 1.0);
    assert_eq!(
        chunk_names(&save(&img, |o| o.keep = KEEP_NONE)),
        ["IHDR", "pHYs", "IDAT", "IEND"]
    );
    let file = save(&img, |o| {
        o.keep = KEEP_NONE;
        o.profile = Some(vec![9, 9]);
    });
    assert_eq!(reload(&file).image.meta.icc, Some(vec![9, 9]));
}

fn filter_types(file: &[u8]) -> Vec<u8> {
    let data: Vec<u8> = chunks(file)
        .into_iter()
        .filter(|(k, _)| k == b"IDAT")
        .flat_map(|(_, d)| d)
        .collect();
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(data.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    let ihdr = &chunks(file)[0].1;
    let w = u32::from_be_bytes(ihdr[0..4].try_into().unwrap()) as usize;
    raw.chunks(w * 3 + 1).map(|r| r[0]).collect()
}

#[test]
fn filters_and_compression_levels() {
    let img = image_u8(40, 30, 3, Interpretation::Srgb, 7);
    for (filter, kind) in [
        (PngFilter::None, 0),
        (PngFilter::Sub, 1),
        (PngFilter::Up, 2),
        (PngFilter::Avg, 3),
        (PngFilter::Paeth, 4),
    ] {
        let file = save(&img, |o| o.filter = filter);
        assert!(filter_types(&file).iter().all(|&k| k == kind), "{filter:?}");
        assert_eq!(reload(&file).image.pixels(), img.pixels());
    }
    let adaptive = filter_types(&save(&img, |o| o.filter = PngFilter::All));
    assert!(
        adaptive.iter().any(|&k| k != adaptive[0]),
        "adaptive used one filter: {adaptive:?}"
    );
    let sizes: Vec<usize> = (0..=9)
        .map(|c| save(&img, |o| o.compression = c).len())
        .collect();
    assert!(sizes[0] > sizes[1] && sizes[1] >= sizes[9], "{sizes:?}");
    assert!(sizes[0] > 40 * 30 * 3, "level 0 must store");
}
