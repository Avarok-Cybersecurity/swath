//! The encoder's metadata segments, restart markers, optimal tables and option checks.
mod enc_support;

use enc_support::*;
use swath_core::image::Metadata;
use swath_core::Sequential;
use swath_jpeg::enc::{encode, EncodeOptions, InputColour, Keep, Subsample};

#[test]
fn keep_selects_exif_xmp_and_icc_segments() {
    let icc: Vec<u8> = (0..150_000u32).map(|i| i as u8).collect();
    let meta = Metadata {
        exif: Some(b"MM\0*\0\0\0\x08\0\0\0\0\0\0".to_vec()),
        xmp: Some(b"<x:xmpmeta/>".to_vec()),
        icc: Some(icc.clone()),
        ..meta_72dpi()
    };
    let mut opts = options(75, Subsample::Auto);
    opts.keep = Keep {
        exif: true,
        xmp: true,
        icc: true,
    };
    let segs = segments(&rgb(8, 8, &opts, &meta));
    assert!(segs[0].0 == 0xE1 && segs[0].1.starts_with(b"Exif\0\0MM\0*"));
    assert!(segs[1].0 == 0xE1 && segs[1].1 == b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>");
    let chunks: Vec<&Vec<u8>> = segs.iter().filter(|s| s.0 == 0xE2).map(|s| &s.1).collect();
    assert_eq!(chunks.len(), 3);
    let mut joined = Vec::new();
    for (i, c) in chunks.iter().enumerate() {
        assert_eq!(
            &c[..14],
            &[b"ICC_PROFILE\0".as_slice(), &[i as u8 + 1, 3]].concat()[..]
        );
        joined.extend_from_slice(&c[14..]);
    }
    assert_eq!(joined, icc);
    opts.keep = Keep {
        exif: false,
        xmp: false,
        icc: true,
    };
    let segs = segments(&rgb(8, 8, &opts, &meta));
    assert!(segs.iter().all(|s| s.0 != 0xE1));
}

#[test]
fn restart_markers_cycle_through_rst0_to_rst7() {
    let mut opts = options(75, Subsample::On);
    opts.restart_interval = 2;
    let jpeg = rgb(16 * 10, 16 * 2, &opts, &meta_72dpi());
    let dri = segments(&jpeg)
        .into_iter()
        .find(|s| s.0 == 0xDD)
        .expect("DRI")
        .1;
    assert_eq!(dri, vec![0, 2]);
    let rst: Vec<u8> = jpeg
        .windows(2)
        .filter(|w| w[0] == 0xFF && (0xD0..=0xD7).contains(&w[1]))
        .map(|w| w[1])
        .collect();
    assert_eq!(
        rst,
        vec![0xD0, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD0]
    );
    assert_eq!(decode(&jpeg).0, 160);
}

#[test]
fn optimal_tables_change_only_the_entropy_coding() {
    let meta = meta_72dpi();
    for sub in [Subsample::On, Subsample::Off] {
        let mut opts = options(80, sub);
        let plain = rgb(123, 77, &opts, &meta);
        opts.optimize_coding = true;
        let optimal = rgb(123, 77, &opts, &meta);
        assert!(
            optimal.len() < plain.len(),
            "{} !< {}",
            optimal.len(),
            plain.len()
        );
        assert_eq!(
            decode(&plain).2,
            decode(&optimal).2,
            "same coefficients, same pixels"
        );
    }
}

#[test]
fn rejects_bad_input_and_every_unsupported_option() {
    let meta = meta_72dpi();
    let px = photo(4, 4, 3, 0);
    let ok = input(4, 4, InputColour::Rgb, &px, &meta);
    let base = options(75, Subsample::Auto);
    let err = |o: EncodeOptions| encode(&ok, &o, &Sequential).unwrap_err().to_string();
    assert!(err(EncodeOptions { quality: 0, ..base }).contains("quality"));
    assert!(err(EncodeOptions {
        quality: 101,
        ..base
    })
    .contains("quality"));
    assert!(err(EncodeOptions {
        interlace: true,
        ..base
    })
    .contains("not supported"));
    assert!(err(EncodeOptions {
        trellis_quant: true,
        ..base
    })
    .contains("not supported"));
    assert!(err(EncodeOptions {
        overshoot_deringing: true,
        ..base
    })
    .contains("not supported"));
    assert!(err(EncodeOptions {
        optimize_scans: true,
        ..base
    })
    .contains("not supported"));
    assert!(err(EncodeOptions {
        quant_table: 3,
        ..base
    })
    .contains("not supported"));
    assert!(err(EncodeOptions {
        quant_table: 9,
        ..base
    })
    .contains("0..=8"));
    assert!(err(EncodeOptions {
        restart_interval: 65536,
        ..base
    })
    .contains("65535"));
    let short = input(4, 5, InputColour::Rgb, &px, &meta);
    assert!(encode(&short, &base, &Sequential).is_err());
    let cmyk = vec![0u8; 64];
    assert!(encode(
        &input(4, 4, InputColour::Cmyk, &cmyk, &meta),
        &base,
        &Sequential
    )
    .is_err());
    let wide = vec![0u8; 65536];
    assert!(encode(
        &input(65536, 1, InputColour::Grey, &wide, &meta),
        &base,
        &Sequential
    )
    .is_err());
    assert!(encode(
        &input(0, 0, InputColour::Grey, &[], &meta),
        &base,
        &Sequential
    )
    .is_err());
    let keep_all = EncodeOptions {
        keep: Keep {
            exif: true,
            xmp: true,
            icc: true,
        },
        ..base
    };
    let empty_icc = Metadata {
        icc: Some(Vec::new()),
        ..meta_72dpi()
    };
    assert!(encode(
        &input(4, 4, InputColour::Rgb, &px, &empty_icc),
        &keep_all,
        &Sequential
    )
    .is_err());
    let huge_exif = Metadata {
        exif: Some(vec![0; 65530]),
        ..meta_72dpi()
    };
    assert!(encode(
        &input(4, 4, InputColour::Rgb, &px, &huge_exif),
        &keep_all,
        &Sequential
    )
    .is_err());
}
