//! The file layout the encoder writes, its option checks and its metadata segments.
mod enc_support;

use enc_support::*;
use swath_core::image::Metadata;
use swath_core::Sequential;
use swath_jpeg::enc::{encode, InputColour, Jfif, Subsample};

#[test]
fn default_layout_is_soi_dqt_sof0_dht_sos_eoi() {
    let jpeg = rgb(40, 30, &options(75, Subsample::Auto), &meta_72dpi());
    let codes: Vec<u8> = segments(&jpeg).iter().map(|s| s.0).collect();
    assert_eq!(codes, vec![0xDB, 0xC0, 0xC4, 0xDA]);
    assert_eq!(&jpeg[jpeg.len() - 2..], &[0xFF, 0xD9]);
    let sof = sof0(&jpeg);
    assert_eq!(&sof[..6], &[8, 0, 30, 0, 40, 3]);
}

#[test]
fn auto_subsampling_switches_to_444_at_quality_90() {
    let meta = meta_72dpi();
    for (q, sub, factor) in [
        (1, Subsample::Auto, 0x22),
        (89, Subsample::Auto, 0x22),
        (90, Subsample::Auto, 0x11),
        (100, Subsample::Auto, 0x11),
        (95, Subsample::On, 0x22),
        (50, Subsample::Off, 0x11),
    ] {
        let sof = sof0(&rgb(20, 20, &options(q, sub), &meta));
        assert_eq!(
            &sof[6..],
            &[1, factor, 0, 2, 0x11, 1, 3, 0x11, 1],
            "q{q} {sub:?}"
        );
    }
}

#[test]
fn grey_is_one_component_with_one_table_pair() {
    let px = photo(9, 9, 1, 1);
    let meta = meta_72dpi();
    let jpeg = encode(
        &input(9, 9, InputColour::Grey, &px, &meta),
        &options(75, Subsample::On),
        &Sequential,
    )
    .unwrap();
    let segs = segments(&jpeg);
    assert_eq!(&sof0(&jpeg)[5..], &[1, 1, 0x11, 0]);
    assert_eq!(segs.iter().find(|s| s.0 == 0xDB).unwrap().1.len(), 65);
    let (w, h, out) = decode(&jpeg);
    assert_eq!((w, h, out.len()), (9, 9, 81));
}

#[test]
fn jfif_app0_carries_dpi_from_pixels_per_mm() {
    let mut opts = options(75, Subsample::Auto);
    opts.jfif = Jfif::FromMetadata;
    let meta = Metadata {
        xres: 300.0 / 25.4,
        yres: 150.0 / 25.4,
        ..Metadata::default()
    };
    let segs = segments(&rgb(8, 8, &opts, &meta));
    assert_eq!(
        segs[0],
        (
            0xE0,
            vec![b'J', b'F', b'I', b'F', 0, 1, 2, 1, 1, 44, 0, 150, 0, 0]
        )
    );
    let bad = Metadata { xres: 0.0, ..meta };
    let px = photo(8, 8, 3, 0);
    assert!(encode(
        &input(8, 8, InputColour::Rgb, &px, &bad),
        &opts,
        &Sequential
    )
    .is_err());
}
