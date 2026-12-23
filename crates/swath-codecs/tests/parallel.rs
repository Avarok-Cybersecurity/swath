//! Sequential and parallel executors must write identical bytes.
mod support;

use support::*;
use swath_codecs::{png_load, png_save, webp_save, FailOn, PngBitDepth, PngFilter};
use swath_core::{Interpretation, Sequential};

#[test]
fn png_bytes_do_not_depend_on_the_executor() {
    // Large enough for several filter bands and DEFLATE blocks (1 MiB each).
    let img = image_u8(1100, 700, 3, Interpretation::Srgb, 11);
    let img16 = image_u16(300, 500, 4, Interpretation::Rgb16, 3);
    for (filter, interlace, compression) in [
        (PngFilter::All, false, 6),
        (PngFilter::Paeth, true, 1),
        (PngFilter::None, false, 0),
    ] {
        let mut o = png_save_opts();
        (o.filter, o.interlace, o.compression) = (filter, interlace, compression);
        for image in [&img, &img16] {
            let seq = png_save(image, &o, &Sequential).unwrap();
            assert_eq!(seq, png_save(image, &o, &Threads(8)).unwrap(), "{filter:?}");
            assert_eq!(
                seq,
                png_save(image, &o, &Reversed(3)).unwrap(),
                "{filter:?}"
            );
            let back = png_load(&seq, &png_load_opts(FailOn::Warning)).unwrap();
            assert_eq!(
                back.image.pixels(),
                image.pixels(),
                "band seams must not change pixels"
            );
        }
    }
    let mut o = png_save_opts();
    o.bitdepth = PngBitDepth::Bits(8);
    assert_eq!(
        png_save(&img16, &o, &Sequential).unwrap(),
        png_save(&img16, &o, &Threads(5)).unwrap()
    );
}

#[test]
fn webp_bytes_do_not_depend_on_the_executor() {
    let img = image_u16(200, 150, 3, Interpretation::Rgb16, 4);
    for lossless in [true, false] {
        let o = webp_save_opts(lossless);
        assert_eq!(
            webp_save(&img, &o, &Sequential).unwrap(),
            webp_save(&img, &o, &Threads(4)).unwrap()
        );
    }
}
