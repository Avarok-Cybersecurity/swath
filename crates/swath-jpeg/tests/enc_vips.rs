//! Black-box check with the installed reference CLI (when `vips` is on PATH): it must accept
//! every file the encoder writes, report the expected size, subsampling and metadata, decode
//! it above the quality floor, and its own encoder must give sizes within ±10% of ours.
//!
//! Oracle commands: `vips copy out.jpg out.v`, `vipsheader -a out.jpg`,
//! `vips rawsave out.jpg out.raw`, `vips rawload in.raw in.v W H B`,
//! `vips copy in.v 'ref.jpg[Q=q,keep=none]'`.
mod enc_support;

use std::path::{Path, PathBuf};
use std::process::Command;

use enc_support::*;
use swath_core::image::Metadata;
use swath_jpeg::enc::{encode, InputColour, Jfif, Keep, Subsample};

fn vips_available() -> bool {
    let ok = Command::new("vips")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("SKIP: vips is not on PATH; black-box checks not run");
    }
    ok
}

fn run(cmd: &str, args: &[&str]) -> String {
    let out = Command::new(cmd).args(args).output().expect("spawn");
    assert!(
        out.status.success(),
        "{cmd} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn dir() -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("enc_vips");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// Big-endian TIFF with one IFD0 entry: Orientation = 6.
fn exif_orientation_6() -> Vec<u8> {
    let mut t = b"MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    t.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
    t
}

#[test]
fn vips_accepts_every_variant_and_reports_its_properties() {
    if !vips_available() {
        return;
    }
    let icc = std::fs::read("/System/Library/ColorSync/Profiles/sRGB Profile.icc").ok();
    let meta = Metadata {
        xres: 300.0 / 25.4,
        yres: 300.0 / 25.4,
        exif: Some(exif_orientation_6()),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        icc: icc.clone(),
        ..Metadata::default()
    };
    let d = dir();
    let mut n = 0;
    for colour in [InputColour::Rgb, InputColour::Grey] {
        for (q, sub, restart, optimize) in [
            (75, Subsample::Auto, 0, false),
            (95, Subsample::Auto, 5, true),
            (30, Subsample::Off, 1, false),
            (92, Subsample::On, 0, true),
        ] {
            let (w, h) = (97 + n, 61);
            let px = photo(w, h, colour.bands(), n as u32);
            let mut opts = options(q, sub);
            opts.restart_interval = restart;
            opts.optimize_coding = optimize;
            opts.jfif = Jfif::FromMetadata;
            opts.keep = Keep {
                exif: true,
                xmp: true,
                icc: colour == InputColour::Rgb,
            };
            let jpeg = encode(&input(w, h, colour, &px, &meta), &opts, &Threads(3)).unwrap();
            let file = d.join(format!("case{n}.jpg"));
            std::fs::write(&file, &jpeg).unwrap();
            run(
                "vips",
                &["copy", p(&file), p(&d.join(format!("case{n}.v")))],
            );
            let head = run("vipsheader", &["-a", p(&file)]);
            let has = |line: &str| head.lines().any(|l| l.starts_with(line));
            assert!(
                has(&format!("width: {w}")) && has(&format!("height: {h}")),
                "{head}"
            );
            assert!(has(&format!("bands: {}", colour.bands())), "{head}");
            if colour == InputColour::Rgb {
                let expect = if sub == Subsample::On || (sub == Subsample::Auto && q < 90) {
                    "4:2:0"
                } else {
                    "4:4:4"
                };
                assert!(has(&format!("jpeg-chroma-subsample: {expect}")), "{head}");
                if icc.is_some() {
                    assert!(has("icc-profile-data:"), "{head}");
                }
            }
            assert!(
                has("orientation: 6") && has("xmp-data:") && has("xres: 11.8"),
                "{head}"
            );
            let raw = d.join(format!("case{n}.raw"));
            run("vips", &["rawsave", p(&file), p(&raw)]);
            let back = std::fs::read(&raw).unwrap();
            assert!(
                psnr(&px, &back) > 12.0 + 0.18 * q as f64,
                "vips decode PSNR {}",
                psnr(&px, &back)
            );
            n += 1;
        }
    }
    if icc.is_none() {
        eprintln!("SKIP: no sRGB Profile.icc on this system; ICC not checked against vips");
    }
}

#[test]
fn sizes_are_within_ten_percent_of_the_reference_encoder() {
    if !vips_available() {
        return;
    }
    let d = dir();
    let (w, h) = (600, 400);
    let px = photo(w, h, 3, 11);
    let raw = d.join("size-in.raw");
    std::fs::write(&raw, &px).unwrap();
    let v = d.join("size-in.v");
    run(
        "vips",
        &[
            "rawload",
            p(&raw),
            p(&v),
            &w.to_string(),
            &h.to_string(),
            "3",
        ],
    );
    let meta = meta_72dpi();
    for q in [50, 75, 89, 90, 100] {
        let ours = encode(
            &input(w, h, InputColour::Rgb, &px, &meta),
            &options(q, Subsample::Auto),
            &Threads(4),
        )
        .unwrap();
        let reference = d.join(format!("size-ref-q{q}.jpg"));
        run(
            "vips",
            &[
                "copy",
                p(&v),
                &format!("{}[Q={q},keep=none]", p(&reference)),
            ],
        );
        let theirs = std::fs::metadata(&reference).unwrap().len() as f64;
        let ratio = ours.len() as f64 / theirs;
        eprintln!(
            "Q{q}: ours {} B, vips {} B, ratio {ratio:.3}",
            ours.len(),
            theirs
        );
        assert!((0.9..=1.1).contains(&ratio), "Q{q}: ratio {ratio}");
    }
}
