//! Operations with a row form (docs/design/08-pipeline.md) give, chained lazily, the bytes and
//! the errors of the same operations run one at a time on computed images: pixels, JPEG output
//! and error buffer texts, at several worker counts.
use libvips::error::Error;
use libvips::ops::{self, BandFormat, ConvOptions, Kernel, Precision, ReduceOptions};
use libvips::{VipsApp, VipsImage};
use swath as libvips;

mod support;
use support::{buffer_after, cli::conv_mask};

/// A computed (not lazy) copy: `cast` to the same format is not fused.
fn settle(img: &VipsImage) -> VipsImage {
    ops::cast(img, BandFormat::Uchar).expect("cast")
}

/// A photograph-like JPEG of `w × h` with `bands` bands.
fn jpeg(w: i32, h: i32, bands: i32) -> Vec<u8> {
    let px: Vec<u8> = (0..w * h * bands)
        .map(|i| ((i % (w * bands)) / bands + 3 * (i / (w * bands)) + 40 * (i % bands)) as u8)
        .collect();
    let img = VipsImage::new_from_memory(&px, w, h, bands, BandFormat::Uchar).unwrap();
    img.image_write_to_buffer(".jpg").expect("encode")
}

/// The benchmark's chain: crop, reduce, sharpen; each step's input `settle`d when `eager`.
fn chain(bytes: &[u8], kernel: Kernel, eager: bool) -> VipsImage {
    let step = |i: VipsImage| if eager { settle(&i) } else { i };
    let img = step(VipsImage::new_from_buffer(bytes, "").expect("load"));
    let (w, h) = (img.get_width(), img.get_height());
    let c = step(ops::extract_area(&img, 3, 5, w - 7, h - 6).expect("crop"));
    let opts = ReduceOptions { kernel, gap: 0.0 };
    let r = step(ops::reduce_with_opts(&c, 1.0 / 0.9, 1.3, &opts).expect("reduce"));
    let r = step(
        ops::reduceh_with_opts(&r, 1.5, &ops::ReducehOptions { kernel, gap: 0.0 })
            .expect("reduceh"),
    );
    let conv = ConvOptions {
        precision: Precision::Integer,
        ..ConvOptions::default()
    };
    ops::conv_with_opts(&r, &conv_mask(), &conv).expect("conv")
}

#[test]
fn lazy_chains_give_the_bytes_of_computed_steps() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("lazy", false).unwrap();
    for workers in [1, 3, 8] {
        app.concurrency_set(workers);
        for (w, h, b) in [(301, 237, 3), (64, 48, 3), (40, 129, 1), (17, 33, 3)] {
            let bytes = jpeg(w, h, b);
            for kernel in [Kernel::Linear, Kernel::Lanczos3, Kernel::Nearest] {
                let what = format!("{w}x{h}x{b} {kernel:?} on {workers}");
                let (lazy, eager) = (chain(&bytes, kernel, false), chain(&bytes, kernel, true));
                let shape = |i: &VipsImage| {
                    let f = i.get_format().unwrap();
                    (
                        i.get_width(),
                        i.get_height(),
                        i.get_bands(),
                        f,
                        i.get_interpretation().unwrap(),
                    )
                };
                assert_eq!(shape(&lazy), shape(&eager), "{what}");
                let loaded = VipsImage::new_from_buffer(&bytes, "").unwrap();
                assert_eq!(
                    lazy.get_interpretation(),
                    loaded.get_interpretation(),
                    "{what}"
                );
                let saved = ops::jpegsave_buffer(&lazy).unwrap();
                assert!(
                    saved == ops::jpegsave_buffer(&eager).unwrap(),
                    "{what}: jpeg"
                );
                assert!(
                    saved == ops::jpegsave_buffer(&settle(&lazy)).unwrap(),
                    "{what}: settled"
                );
                let px = lazy.image_write_to_memory();
                assert!(px == eager.image_write_to_memory(), "{what}: pixels");
                assert!(px == lazy.image_write_to_memory(), "{what}: read twice");
                let png = ops::pngsave_buffer(&lazy).unwrap();
                assert!(png == ops::pngsave_buffer(&eager).unwrap(), "{what}: png");
            }
            let plain = VipsImage::new_from_buffer(&bytes, "").unwrap();
            let decoded = VipsImage::new_from_buffer(&bytes, "")
                .map(|i| settle(&i))
                .unwrap();
            assert!(
                ops::jpegsave_buffer(&plain).unwrap() == ops::jpegsave_buffer(&decoded).unwrap()
            );
        }
    }
    app.concurrency_set(0);
}

/// Crop then reduce, lazily through the facade, equals the core operations run eagerly on the
/// decoded pixels: the reference here is not built from row sources at all.
#[test]
fn lazy_chains_give_the_bytes_of_the_core_operations() {
    use swath_core::{ops as core_ops, resample, Image, Interpretation, Pixels, Sequential};
    let _g = support::buffer_lock();
    for (w, h, b) in [(301, 237, 3), (40, 129, 1)] {
        let bytes = jpeg(w, h, b);
        let img = VipsImage::new_from_buffer(&bytes, "").unwrap();
        let px = img.image_write_to_memory();
        let core = Image::new(
            w as u32,
            h as u32,
            b as u32,
            Interpretation::Multiband,
            Pixels::U8(px),
        );
        let c = core_ops::extract_area(&core.unwrap(), 3, 5, w - 7, h - 6).unwrap();
        for kernel in [Kernel::Linear, Kernel::Cubic, Kernel::Lanczos3] {
            let k = match kernel {
                Kernel::Linear => resample::Kernel::Linear,
                Kernel::Cubic => resample::Kernel::Cubic,
                _ => resample::Kernel::Lanczos3,
            };
            let want = resample::reduce(&c, 1.0 / 0.9, 1.3, k, 0.0, &Sequential).unwrap();
            let opts = ReduceOptions { kernel, gap: 0.0 };
            let lazy = ops::extract_area(&img, 3, 5, w - 7, h - 6).unwrap();
            let got = ops::reduce_with_opts(&lazy, 1.0 / 0.9, 1.3, &opts).unwrap();
            let Pixels::U8(want) = want.pixels() else {
                unreachable!("uchar in, uchar out")
            };
            assert!(
                got.image_write_to_memory() == *want,
                "{w}x{h}x{b} {kernel:?}"
            );
        }
    }
}

#[test]
fn lazy_inputs_raise_the_errors_of_computed_ones() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("lazy", false).unwrap();
    let bytes = jpeg(40, 30, 3);
    let lazy = VipsImage::new_from_buffer(&bytes, "").unwrap();
    let ready = settle(&lazy);
    let approx = ConvOptions {
        precision: Precision::Approximate,
        ..ConvOptions::default()
    };
    type Case = (
        &'static str,
        Box<dyn Fn(&VipsImage) -> Result<VipsImage, Error>>,
    );
    let cases: [Case; 5] = [
        ("crop", Box::new(|i| ops::extract_area(i, 30, 0, 20, 10))),
        ("crop0", Box::new(|i| ops::extract_area(i, 0, 0, 0, 10))),
        ("reduce", Box::new(|i| ops::reduce(i, 0.5, 2.0))),
        ("reduceh", Box::new(|i| ops::reduceh(i, 1e9))),
        (
            "approx",
            Box::new(move |i| ops::conv_with_opts(i, &conv_mask(), &approx)),
        ),
    ];
    for (name, op) in cases {
        let (mut a, mut b) = (None, None);
        let ta = buffer_after(&app, || a = Some(op(&lazy).map(|_| ())));
        let tb = buffer_after(&app, || b = Some(op(&ready).map(|_| ())));
        assert!(!ta.is_empty(), "{name}: no error text");
        assert_eq!((ta, a), (tb, b), "{name}");
    }
}
