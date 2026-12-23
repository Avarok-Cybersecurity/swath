//! Differential tests against the `vips` oracle on PATH (skipped with a notice otherwise).
//! Pixels are exchanged as `vips rawsave f out.raw` (native-endian samples); headers through
//! `vipsheader -f field f`. All images are synthetic.
mod support;

use support::vips_io::{bytes_of, field, raw_of, write};
use support::*;
use swath_codecs::{png_load, png_save, FailOn, PngBitDepth, PngFilter};
use swath_core::{Image, Interpretation, Pixels, Sequential};

/// Our decoder against vips' on PNGs written by vips with each option, and on our own.
#[test]
fn png_decoding_matches_vips() {
    if !vips_available() {
        return;
    }
    let dir = scratch("png-decode");
    let mut o = png_save_opts();
    o.keep = KEEP_NONE;
    let sources = [
        ("rgb", image_u8(97, 61, 3, Interpretation::Srgb, 1)),
        ("rgba", image_u8(33, 70, 4, Interpretation::Srgb, 2)),
        ("grey", image_u8(50, 21, 1, Interpretation::BW, 3)),
        ("greya", image_u8(19, 23, 2, Interpretation::BW, 4)),
        ("rgb16", image_u16(41, 29, 3, Interpretation::Rgb16, 5)),
        ("grey16", image_u16(17, 40, 1, Interpretation::Grey16, 6)),
    ];
    let variants = [
        "",
        "[interlace]",
        "[filter=all,compression=9]",
        "[compression=0]",
        "[bitdepth=16]",
        "[bitdepth=8]",
    ];
    for (name, img) in &sources {
        let src = write(
            &dir,
            &format!("{name}.png"),
            &png_save(img, &o, &Sequential).unwrap(),
        );
        for (i, v) in variants.iter().enumerate() {
            let out = dir.join(format!("{name}-{i}.png"));
            run(
                "vips",
                &[
                    "copy",
                    src.to_str().unwrap(),
                    &format!("{}{v}", out.display()),
                ],
            );
            let ours = png_load(
                &std::fs::read(&out).unwrap(),
                &png_load_opts(FailOn::Warning),
            )
            .unwrap();
            assert_eq!(bytes_of(ours.image.pixels()), raw_of(&out), "{name} {v}");
            assert_eq!(
                ours.bits_per_sample.to_string(),
                field(&out, "bits-per-sample"),
                "{name} {v}"
            );
            assert_eq!(ours.image.bands().to_string(), field(&out, "bands"));
            let xres: f64 = field(&out, "xres").parse().unwrap();
            assert!(
                (ours.image.meta.xres - xres).abs() < 1e-9,
                "{name} {v}: {} vs {xres}",
                ours.image.meta.xres
            );
        }
    }
    let bw = image_u8(64, 9, 1, Interpretation::BW, 7);
    let src = write(&dir, "bw.png", &png_save(&bw, &o, &Sequential).unwrap());
    for bits in [1, 2, 4] {
        let out = dir.join(format!("bw{bits}.png"));
        run(
            "vips",
            &[
                "copy",
                src.to_str().unwrap(),
                &format!("{}[bitdepth={bits}]", out.display()),
            ],
        );
        let ours = png_load(
            &std::fs::read(&out).unwrap(),
            &png_load_opts(FailOn::Warning),
        )
        .unwrap();
        assert_eq!(
            bytes_of(ours.image.pixels()),
            raw_of(&out),
            "bitdepth {bits}"
        );
        // ... and our saver reproduces vips' packing rule exactly.
        let mut lo = o.clone();
        lo.bitdepth = PngBitDepth::Bits(bits);
        let mine = png_load(
            &png_save(&bw, &lo, &Sequential).unwrap(),
            &png_load_opts(FailOn::Warning),
        )
        .unwrap();
        assert_eq!(
            mine.image.pixels(),
            ours.image.pixels(),
            "bitdepth {bits} packing"
        );
    }
}

/// vips reads every PNG we write back to the pixels the save rules promise.
#[test]
fn vips_reads_our_png() {
    if !vips_available() {
        return;
    }
    let dir = scratch("png-encode");
    let img8 = image_u8(83, 47, 4, Interpretation::Srgb, 8);
    let img16 = image_u16(31, 37, 2, Interpretation::Grey16, 9);
    for filter in [
        PngFilter::None,
        PngFilter::Sub,
        PngFilter::Up,
        PngFilter::Avg,
        PngFilter::Paeth,
        PngFilter::All,
    ] {
        for interlace in [false, true] {
            for img in [&img8, &img16] {
                let mut o = png_save_opts();
                (o.filter, o.interlace) = (filter, interlace);
                let p = write(&dir, "ours.png", &png_save(img, &o, &Sequential).unwrap());
                assert_eq!(
                    raw_of(&p),
                    bytes_of(img.pixels()),
                    "{filter:?} interlace {interlace}"
                );
                let interp = if img.bands() == 2 { "GREY16" } else { "sRGB" };
                assert!(
                    field(&p, "interpretation").ends_with(&format!("_{interp})")),
                    "{interp}"
                );
            }
        }
    }
}

/// The bit-depth conversion rules against vips' own `pngsave` on the same image.
#[test]
fn bitdepth_rules_match_vips() {
    if !vips_available() {
        return;
    }
    let dir = scratch("png-depth");
    let Pixels::U16(wide) = image_u16(13, 11, 3, Interpretation::Rgb16, 10).into_pixels() else {
        unreachable!()
    };
    let small: Vec<u16> = wide.iter().map(|s| s % 400).collect();
    for (tag, interp, px) in [
        ("rgb16", Interpretation::Rgb16, wide),
        ("srgb", Interpretation::Srgb, small),
    ] {
        let as16 = Image::new(13, 11, 3, Interpretation::Rgb16, Pixels::U16(px.clone())).unwrap();
        let src = write(
            &dir,
            &format!("{tag}.png"),
            &png_save(&as16, &png_save_opts(), &Sequential).unwrap(),
        );
        let tagged = dir.join(format!("{tag}.v"));
        run(
            "vips",
            &[
                "copy",
                src.to_str().unwrap(),
                tagged.to_str().unwrap(),
                "--interpretation",
                tag,
            ],
        );
        let ours = Image::new(13, 11, 3, interp, Pixels::U16(px)).unwrap();
        for (opt, depth) in [
            ("", PngBitDepth::FromImage),
            ("[bitdepth=8]", PngBitDepth::Bits(8)),
            ("[bitdepth=16]", PngBitDepth::Bits(16)),
        ] {
            let theirs = dir.join(format!("{tag}-out.png"));
            run(
                "vips",
                &[
                    "copy",
                    tagged.to_str().unwrap(),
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
            assert_eq!(
                bytes_of(mine.image.pixels()),
                raw_of(&theirs),
                "{tag} {opt}"
            );
        }
    }
}
