//! Differential tests of WebP and of the PNG conversion matrix against the `vips` oracle on PATH
//! (skipped with a notice otherwise). Pixels are exchanged as `vips rawsave f out.raw`; headers
//! through `vipsheader -f field f`. All images are synthetic.
mod support;

use support::vips_io::{bytes_of, field, raw_of, write};
use support::*;
use swath_codecs::{png_load, png_save, webp_load, webp_save, FailOn, PngBitDepth};
use swath_core::{Image, Interpretation, Pixels, Sequential};

#[test]
fn webp_matches_vips() {
    if !vips_available() {
        return;
    }
    let dir = scratch("webp");
    let img = image_u8(91, 53, 4, Interpretation::Srgb, 12);
    let ours = write(
        &dir,
        "ours.webp",
        &webp_save(&img, &webp_save_opts(true), &Sequential).unwrap(),
    );
    assert_eq!(
        raw_of(&ours),
        bytes_of(img.pixels()),
        "vips decodes our lossless exactly"
    );
    let mut o = png_save_opts();
    o.keep = KEEP_NONE;
    let src = write(&dir, "src.png", &png_save(&img, &o, &Sequential).unwrap());
    for (name, opt) in [("l", "[lossless]"), ("q90", "[Q=90]"), ("q50", "[Q=50]")] {
        let theirs = dir.join(format!("{name}.webp"));
        run(
            "vips",
            &[
                "copy",
                src.to_str().unwrap(),
                &format!("{}{opt}", theirs.display()),
            ],
        );
        let mine = webp_load(&std::fs::read(&theirs).unwrap(), &webp_load_opts()).unwrap();
        let (a, b) = (bytes_of(mine.image.pixels()), raw_of(&theirs));
        assert_eq!(a.len(), b.len());
        let max = a
            .iter()
            .zip(&b)
            .map(|(&x, &y)| x.abs_diff(y))
            .max()
            .unwrap();
        let mean = a
            .iter()
            .zip(&b)
            .map(|(&x, &y)| f64::from(x.abs_diff(y)))
            .sum::<f64>()
            / a.len() as f64;
        eprintln!("webp {name}: max |ours - vips| = {max}, mean {mean:.4}");
        if name == "l" {
            assert_eq!(max, 0);
        } else {
            assert!(mean < 1.0 && max <= 16, "{name}: max {max} mean {mean}");
        }
    }
}

/// The whole band count × interpretation × format × bitdepth matrix against vips' `pngsave`
/// on images made with `vips rawload p.raw p.v N 1 B --format F --interpretation I`.
/// Known departures (recorded in COMPAT) are checked to still differ.
#[test]
fn conversion_matrix_matches_vips() {
    if !vips_available() {
        return;
    }
    let dir = scratch("png-matrix");
    let tags = [
        ("b-w", Interpretation::BW),
        ("srgb", Interpretation::Srgb),
        ("multiband", Interpretation::Multiband),
        ("grey16", Interpretation::Grey16),
        ("rgb16", Interpretation::Rgb16),
    ];
    // vips writes 3-band b-w, and 3-band ushort grey16, as 4-band PNGs.
    let known: &[(u32, &str, bool)] = &[(3, "b-w", false), (3, "b-w", true), (3, "grey16", true)];
    let (v8, v16): (Vec<u16>, Vec<u16>) = (
        vec![0, 1, 2, 127, 200, 201, 255],
        vec![0, 1, 255, 256, 300, 301, 511, 65535],
    );
    let mut mismatches = Vec::new();
    for bands in 1..=4u32 {
        for (wide, vals) in [(false, &v8), (true, &v16)] {
            let samples: Vec<u16> = vals
                .iter()
                .flat_map(|&v| std::iter::repeat_n(v, bands as usize))
                .collect();
            let raw: Vec<u8> = if wide {
                samples.iter().flat_map(|v| v.to_le_bytes()).collect()
            } else {
                samples.iter().map(|&v| v as u8).collect()
            };
            let rawp = write(&dir, "p.raw", &raw);
            let n = vals.len().to_string();
            for (tag, interp) in tags {
                let v = dir.join("p.v");
                let fmt = if wide { "ushort" } else { "uchar" };
                run(
                    "vips",
                    &[
                        "rawload",
                        rawp.to_str().unwrap(),
                        v.to_str().unwrap(),
                        &n,
                        "1",
                        &bands.to_string(),
                        "--format",
                        fmt,
                        "--interpretation",
                        tag,
                    ],
                );
                let px = if wide {
                    Pixels::U16(samples.clone())
                } else {
                    Pixels::U8(samples.iter().map(|&v| v as u8).collect())
                };
                let ours = Image::new(vals.len() as u32, 1, bands, interp, px).unwrap();
                for (opt, depth) in [
                    ("", PngBitDepth::FromImage),
                    ("[bitdepth=8]", PngBitDepth::Bits(8)),
                    ("[bitdepth=16]", PngBitDepth::Bits(16)),
                ] {
                    let theirs = dir.join("o.png");
                    run(
                        "vips",
                        &[
                            "copy",
                            v.to_str().unwrap(),
                            &format!("{}{opt}", theirs.display()),
                        ],
                    );
                    let mut o = png_save_opts();
                    o.bitdepth = depth;
                    let mine = png_load(
                        &png_save(&ours, &o, &Sequential).unwrap(),
                        &png_load_opts(FailOn::Warning),
                    )
                    .unwrap();
                    let same = bytes_of(mine.image.pixels()) == raw_of(&theirs)
                        && mine.bits_per_sample.to_string() == field(&theirs, "bits-per-sample");
                    // vips takes 16-bit grey to 8 bits through its colourspace path (a
                    // non-linear map, measured); swath shifts right by 8 as for colour.
                    let grey_down = bands < 3
                        && wide
                        && tag != "b-w"
                        && field(&theirs, "bits-per-sample") == "8";
                    if grey_down {
                        assert!(
                            !same,
                            "{bands} {tag} {opt}: known grey16 departure now matches"
                        );
                        continue;
                    }
                    if !same && !known.contains(&(bands, tag, wide)) {
                        mismatches.push(format!(
                            "{bands} {tag} {fmt} {opt}: ours {:?} vips {:?}",
                            mine.image.pixels(),
                            raw_of(&theirs)
                        ));
                    }
                    if known.contains(&(bands, tag, wide)) {
                        assert_ne!(
                            field(&theirs, "bands"),
                            bands.to_string(),
                            "known departure gone"
                        );
                    }
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "differs from vips:\n{}",
        mismatches.join("\n")
    );
}
