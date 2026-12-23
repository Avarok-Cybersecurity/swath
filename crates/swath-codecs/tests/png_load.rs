//! PNG load against values measured with the oracle (vips 8.19.0). Each file is built by hand
//! here; the commands that produced the expectations were
//! `vipsheader -a f.png` and `vips getpoint f.png x y` on byte-identical files.
mod support;

use support::*;
use swath_codecs::{png_load, png_save, FailOn};
use swath_core::{BandFormat, Interpretation, Pixels, Sequential};

fn load(f: &[u8]) -> swath_codecs::PngLoaded {
    png_load(f, &png_load_opts(FailOn::None)).unwrap()
}

fn u8s(l: &swath_codecs::PngLoaded) -> Vec<u8> {
    match l.image.pixels() {
        Pixels::U8(v) => v.clone(),
        other => panic!("expected u8, got {:?}", other.format()),
    }
}

fn u16s(l: &swath_codecs::PngLoaded) -> Vec<u16> {
    match l.image.pixels() {
        Pixels::U16(v) => v.clone(),
        other => panic!("expected u16, got {:?}", other.format()),
    }
}

fn plte() -> Vec<u8> {
    chunk(b"PLTE", &[255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9])
}

#[test]
fn low_bit_grey_scales_to_eight_bits() {
    let g1 = load(&png(8, 2, 1, 0, &[vec![0b1010_1010], vec![0xff]], &[], &[]));
    assert_eq!(&u8s(&g1)[..2], [255, 0]);
    assert_eq!(
        (g1.bits_per_sample, g1.palette, g1.image.interpretation),
        (1, false, Interpretation::BW)
    );
    assert_eq!(
        u8s(&load(&png(4, 1, 2, 0, &[vec![0b0001_1011]], &[], &[]))),
        [0, 85, 170, 255]
    );
    assert_eq!(
        u8s(&load(&png(2, 1, 4, 0, &[vec![0x0f]], &[], &[]))),
        [0, 255]
    );
}

#[test]
fn palette_expands_with_trns_alpha() {
    let pre = [plte(), chunk(b"tRNS", &[10, 200])].concat();
    let p = load(&png(4, 1, 2, 3, &[vec![0b0001_1011]], &pre, &[]));
    assert_eq!(
        (p.image.bands(), p.palette, p.bits_per_sample),
        (4, true, 2)
    );
    assert_eq!(&u8s(&p)[..8], [255, 0, 0, 10, 0, 255, 0, 200]);
    assert_eq!(&u8s(&p)[12..], [9, 9, 9, 255]);
    let p8 = load(&png(2, 1, 8, 3, &[vec![1, 3]], &plte(), &[]));
    assert_eq!(
        (p8.image.bands(), p8.image.interpretation),
        (3, Interpretation::Srgb)
    );
    assert_eq!(u8s(&p8), [0, 255, 0, 9, 9, 9]);
}

#[test]
fn trns_on_grey_and_rgb16_becomes_alpha() {
    let gt = load(&png(
        2,
        1,
        8,
        0,
        &[vec![7, 8]],
        &chunk(b"tRNS", &7u16.to_be_bytes()),
        &[],
    ));
    assert_eq!((gt.image.bands(), u8s(&gt)), (2, vec![7, 0, 8, 255]));
    let row: Vec<u8> = [1u16, 2, 3, 65535, 0, 300]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let trns: Vec<u8> = [1u16, 2, 3].iter().flat_map(|v| v.to_be_bytes()).collect();
    let t = load(&png(2, 1, 16, 2, &[row], &chunk(b"tRNS", &trns), &[]));
    assert_eq!(
        (t.image.bands(), t.image.interpretation),
        (4, Interpretation::Rgb16)
    );
    assert_eq!(u16s(&t), [1, 2, 3, 0, 65535, 0, 300, 65535]);
}

#[test]
fn sixteen_bit_grey_is_grey16_ushort() {
    let row: Vec<u8> = [258u16, 1000, 65535, 0]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect();
    let l = load(&png(2, 1, 16, 4, &[row], &[], &[]));
    assert_eq!(
        (l.image.format(), l.image.interpretation),
        (BandFormat::Ushort, Interpretation::Grey16)
    );
    assert_eq!(u16s(&l), [258, 1000, 65535, 0]);
}

fn phys(x: u32, y: u32, unit: u8) -> Vec<u8> {
    chunk(
        b"pHYs",
        &[x.to_be_bytes().as_slice(), &y.to_be_bytes(), &[unit]].concat(),
    )
}

#[test]
fn resolution_from_phys_and_exif() {
    let px = vec![vec![1u8, 2, 3]];
    let res = |pre: &[u8]| {
        let m = load(&png(1, 1, 8, 2, &px, pre, &[])).image.meta;
        (m.xres, m.yres)
    };
    assert_eq!(res(&[]), (2.834, 2.834));
    assert_eq!(res(&phys(3000, 2000, 1)), (3.0, 2.0));
    assert_eq!(res(&phys(3000, 2000, 0)), (3000.0, 2000.0));
    let exif = vips_exif();
    assert_eq!(
        res(&[phys(3000, 2000, 1), chunk(b"eXIf", &exif)].concat()),
        (1.0, 1.0)
    );
    let l = load(&png(1, 1, 8, 2, &px, &chunk(b"eXIf", &exif), &[]));
    assert_eq!(
        (l.image.meta.orientation, l.image.meta.exif.as_deref()),
        (Some(1), Some(&exif[..]))
    );
}

/// The 180-byte EXIF block vips 8.19 synthesises for a 64x48 image (`vips copy x.v t.png`):
/// Orientation 1, X/YResolution 25400/1000 inch, YCbCrPositioning, ExifVersion 2.1, ...
fn vips_exif() -> Vec<u8> {
    let mut e = b"II*\0\x08\0\0\0".to_vec();
    let entries: [(u16, u16, u32, u32); 4] = [
        (0x0112, 3, 1, 1),
        (0x011A, 5, 1, 62),
        (0x011B, 5, 1, 70),
        (0x0128, 3, 1, 2),
    ];
    e.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        e.extend(tag.to_le_bytes());
        e.extend(kind.to_le_bytes());
        e.extend(count.to_le_bytes());
        e.extend(value.to_le_bytes());
    }
    e.extend(0u32.to_le_bytes());
    for _ in 0..2 {
        e.extend(25400u32.to_le_bytes());
        e.extend(1000u32.to_le_bytes());
    }
    e
}

#[test]
fn metadata_before_idat_only() {
    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">hi</x:xmpmeta>";
    let itxt = |compressed: bool| {
        let mut d = b"XML:com.adobe.xmp\0".to_vec();
        d.extend([u8::from(compressed), 0, 0, 0]);
        d.extend(if compressed { zlib(xmp) } else { xmp.to_vec() });
        chunk(b"iTXt", &d)
    };
    let px = vec![vec![1u8, 2, 3]];
    for c in [false, true] {
        assert_eq!(
            load(&png(1, 1, 8, 2, &px, &itxt(c), &[]))
                .image
                .meta
                .xmp
                .as_deref(),
            Some(&xmp[..])
        );
        assert_eq!(
            load(&png(1, 1, 8, 2, &px, &[], &itxt(c))).image.meta.xmp,
            None
        );
    }
    assert_eq!(
        load(&png(1, 1, 8, 2, &px, &[], &chunk(b"eXIf", &vips_exif())))
            .image
            .meta
            .exif,
        None
    );
}

#[test]
fn exif_in_ztxt_raw_profile() {
    let exif = vips_exif();
    let hex: String = exif.iter().map(|b| format!("{b:02x}")).collect();
    let body = format!("\nexif\n{:8}\n{}\n", exif.len(), hex);
    let mut d = b"Raw profile type exif\0\0".to_vec();
    d.extend(zlib(body.as_bytes()));
    let l = load(&png(1, 1, 8, 2, &[vec![1, 2, 3]], &chunk(b"zTXt", &d), &[]));
    assert_eq!(l.image.meta.exif.as_deref(), Some(&exif[..]));
    assert_eq!(l.image.meta.xres, 1.0);
}

#[test]
fn iccp_is_decompressed() {
    let icc: Vec<u8> = (0..3000u32).map(|i| (i % 7) as u8).collect();
    let mut d = b"myprof\0\0".to_vec();
    d.extend(zlib(&icc));
    let l = load(&png(1, 1, 8, 2, &[vec![1, 2, 3]], &chunk(b"iCCP", &d), &[]));
    assert_eq!(l.image.meta.icc, Some(icc));
}

#[test]
fn interlaced_input_matches_progressive_input() {
    let img = image_u8(37, 29, 3, Interpretation::Srgb, 5);
    let mut o = png_save_opts();
    o.interlace = true;
    let l = load(&png_save(&img, &o, &Sequential).unwrap());
    assert!(l.interlaced);
    assert_eq!(l.image.pixels(), img.pixels());
}

#[test]
fn pixel_limit_is_checked_before_decoding() {
    let f = png(100, 100, 8, 0, &vec![vec![0u8; 100]; 100], &[], &[]);
    let mut o = png_load_opts(FailOn::None);
    o.max_pixels = 9_999;
    assert!(png_load(&f, &o)
        .unwrap_err()
        .message
        .contains("more than 9999 pixels"));
    o.max_pixels = 10_000;
    assert!(png_load(&f, &o).is_ok());
    let mut huge = f.clone();
    huge[16..24].copy_from_slice(&[0, 0x40, 0, 0, 0, 0x40, 0, 0]);
    assert!(png_load(&huge, &png_load_opts(FailOn::None)).is_err());
}
