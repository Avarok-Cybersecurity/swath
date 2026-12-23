//! Property tests: loaders never panic on mutated files, and lossless round trips are exact.
mod support;

use proptest::prelude::*;
use support::*;
use swath_codecs::{png_load, png_save, sniff, webp_load, webp_save, FailOn, PngFilter};
use swath_core::{Image, Interpretation, Pixels, Sequential};

fn interp(bands: u32, sixteen: bool) -> Interpretation {
    match (bands < 3, sixteen) {
        (true, false) => Interpretation::BW,
        (false, false) => Interpretation::Srgb,
        (true, true) => Interpretation::Grey16,
        (false, true) => Interpretation::Rgb16,
    }
}

fn arb_image() -> impl Strategy<Value = Image> {
    (1u32..24, 1u32..24, 1u32..=4, any::<bool>()).prop_flat_map(|(w, h, b, sixteen)| {
        let n = (w * h * b) as usize;
        let pixels = if sixteen {
            proptest::collection::vec(any::<u16>(), n)
                .prop_map(Pixels::U16)
                .boxed()
        } else {
            proptest::collection::vec(any::<u8>(), n)
                .prop_map(Pixels::U8)
                .boxed()
        };
        pixels.prop_map(move |p| Image::new(w, h, b, interp(b, sixteen), p).unwrap())
    })
}

fn arb_filter() -> impl Strategy<Value = PngFilter> {
    prop_oneof![
        Just(PngFilter::None),
        Just(PngFilter::Sub),
        Just(PngFilter::Up),
        Just(PngFilter::Avg),
        Just(PngFilter::Paeth),
        Just(PngFilter::All)
    ]
}

fn mutate(mut file: Vec<u8>, edits: &[(usize, u8)], cut: usize) -> Vec<u8> {
    for &(at, v) in edits {
        let n = file.len();
        file[at % n] ^= v;
    }
    file.truncate(file.len().saturating_sub(cut % 64));
    file
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn png_round_trip_is_exact(img in arb_image(), filter in arb_filter(), interlace: bool, level in 0u8..=9) {
        let mut o = png_save_opts();
        (o.filter, o.interlace, o.compression) = (filter, interlace, level);
        let file = png_save(&img, &o, &Sequential).unwrap();
        let back = png_load(&file, &png_load_opts(FailOn::Warning)).unwrap();
        prop_assert_eq!(back.image.pixels(), img.pixels());
        prop_assert_eq!(back.image.interpretation, img.interpretation);
    }

    #[test]
    fn webp_lossless_round_trip_is_exact(w in 1u32..40, h in 1u32..40, alpha: bool, seed: u32) {
        let img = image_u8(w, h, if alpha { 4 } else { 3 }, Interpretation::Srgb, seed);
        let file = webp_save(&img, &webp_save_opts(true), &Sequential).unwrap();
        let back = webp_load(&file, &webp_load_opts()).unwrap();
        prop_assert_eq!(back.image.pixels(), img.pixels());
    }

    #[test]
    fn png_load_never_panics(img in arb_image(), interlace: bool,
                             edits in proptest::collection::vec((any::<usize>(), 1u8..), 1..6), cut: usize) {
        let mut o = png_save_opts();
        o.interlace = interlace;
        let file = mutate(png_save(&img, &o, &Sequential).unwrap(), &edits, cut);
        for level in [FailOn::None, FailOn::Warning] {
            let _ = png_load(&file, &png_load_opts(level));
        }
        let _ = sniff(&file);
    }

    #[test]
    fn webp_load_never_panics(w in 1u32..30, h in 1u32..30, lossless: bool, seed: u32,
                              edits in proptest::collection::vec((any::<usize>(), 1u8..), 1..6), cut: usize) {
        let img = image_u8(w, h, 4, Interpretation::Srgb, seed);
        let file = mutate(webp_save(&img, &webp_save_opts(lossless), &Sequential).unwrap(), &edits, cut);
        let _ = webp_load(&file, &webp_load_opts());
    }

    #[test]
    fn arbitrary_bytes_never_panic(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        let _ = png_load(&data, &png_load_opts(FailOn::None));
        let _ = webp_load(&data, &webp_load_opts());
        let _ = sniff(&data);
    }
}
