//! `VipsApp`, `VipsImage` constructors and getters, option defaults and enums, as a crate user
//! sees them (docs/spec/01, 01c, 01d).
use libvips::ops::{self, *};
use libvips::{VipsApp, VipsImage};
use num_traits::{FromPrimitive, ToPrimitive};
use swath as libvips;

mod support;

#[test]
fn app_reports_version_and_takes_cache_settings() {
    let app = VipsApp::new("api", false).unwrap();
    assert_eq!(app.version_string().unwrap(), "8.19.0");
    app.cache_set_max(0);
    app.cache_set_max_mem(1 << 20);
    assert_eq!(app.cache_get_max(), 0);
    assert_eq!(app.cache_get_max_mem(), 1 << 20);
    assert_eq!(app.cache_get_size(), 0);
}

#[test]
fn concurrency_set_and_get_round_trip() {
    let app = VipsApp::default("api").unwrap();
    app.concurrency_set(3);
    assert_eq!(app.concurrency_get(), 3);
    app.concurrency_set(0);
    let default = app.concurrency_get();
    assert!(default >= 1);
    if std::env::var_os("SWATH_CONCURRENCY").is_none()
        && std::env::var_os("VIPS_CONCURRENCY").is_none()
    {
        let host = std::thread::available_parallelism().map_or(1, |n| n.get()) as i32;
        assert_eq!(default, host);
    }
}

#[test]
fn images_are_send_and_sync_and_clone() {
    fn check<T: Send + Sync + Clone + std::fmt::Debug>() {}
    fn send_sync<T: Send + Sync>() {}
    check::<VipsImage>();
    send_sync::<VipsApp>();
    let img = VipsImage::new_from_memory(&[1, 2, 3, 4], 2, 2, 1, BandFormat::Uchar).unwrap();
    let copy = img.clone();
    let h = std::thread::spawn(move || copy.get_width());
    assert_eq!(h.join().unwrap(), 2);
}

#[test]
fn memory_images_guess_the_interpretation_and_round_trip() {
    let px: Vec<u8> = (0..12).collect();
    let img = VipsImage::new_from_memory(&px, 2, 2, 3, BandFormat::Uchar).unwrap();
    assert_eq!(img.get_interpretation().unwrap(), Interpretation::Srgb);
    assert_eq!(
        (img.get_width(), img.get_height(), img.get_bands()),
        (2, 2, 3)
    );
    assert_eq!(img.get_format().unwrap(), BandFormat::Uchar);
    assert_eq!(img.get_orientation(), 1);
    assert_eq!((img.get_xres(), img.get_yres()), (1.0, 1.0));
    assert!(!img.image_hasalpha());
    assert_eq!(img.image_write_to_memory(), px);
    let copy = VipsImage::new_from_memory_copy(&px, 2, 2, 3, BandFormat::Uchar).unwrap();
    assert_eq!(copy.image_write_to_memory(), px);
    let grey = VipsImage::new_from_memory(&[0, 255, 0, 255], 2, 1, 2, BandFormat::Uchar).unwrap();
    assert_eq!(grey.get_interpretation().unwrap(), Interpretation::BW);
    assert!(grey.image_hasalpha());
    let f: Vec<u8> = [0.5f32, -1.0]
        .iter()
        .flat_map(|v| v.to_ne_bytes())
        .collect();
    let fi = VipsImage::new_from_memory(&f, 2, 1, 1, BandFormat::Float).unwrap();
    assert_eq!(fi.image_write_to_memory(), f);
}

#[test]
fn memory_images_refuse_bad_sizes_and_unstored_formats() {
    let _g = support::buffer_lock();
    let app = VipsApp::default("api").unwrap();
    let init = libvips::error::Error::InitializationError(
        "VipsImage:new_from_memory - Could not initialise VipsImage",
    );
    app.error_clear();
    assert_eq!(
        VipsImage::new_from_memory(&[0; 5], 2, 2, 1, BandFormat::Uchar).unwrap_err(),
        init
    );
    assert_eq!(
        app.error_buffer().unwrap(),
        "VipsImage: buffer has 5 bytes, the image needs 4\n"
    );
    assert_eq!(
        VipsImage::new_from_memory(&[0; 4], 2, 2, 1, BandFormat::Char).unwrap_err(),
        init
    );
    assert_eq!(
        VipsImage::new_from_memory(&[], 0, 2, 1, BandFormat::Uchar).unwrap_err(),
        init
    );
    app.error_clear();
}

#[test]
fn matrix_images_are_one_band_double() {
    let _g = support::buffer_lock(); // the refused matrix below writes the error buffer
    let m = VipsImage::image_new_matrix_from_array(3, 1, &[1.0, 2.0, 1.0]).unwrap();
    assert_eq!((m.get_width(), m.get_height(), m.get_bands()), (3, 1, 1));
    assert_eq!(m.get_format().unwrap(), BandFormat::Double);
    assert_eq!(m.get_interpretation().unwrap(), Interpretation::Matrix);
    assert!(VipsImage::image_new_matrix_from_array(2, 2, &[1.0]).is_err());
    assert_eq!(
        VipsImage::image_new_matrix(2, 2)
            .unwrap()
            .image_write_to_memory(),
        vec![0u8; 32]
    );
}

#[test]
fn option_defaults_print_as_the_probe_measured() {
    let probe = [
        (format!("{:?}", ThumbnailOptions::default()), "ThumbnailOptions { height: 1, size: Both, no_rotate: false, crop: None, linear: false, input_profile: None, output_profile: None, intent: Relative, fail_on: None }"),
        (format!("{:?}", ResizeOptions::default()), "ResizeOptions { kernel: Lanczos3, gap: 2.0, vscale: 0.0 }"),
        (format!("{:?}", SmartcropOptions::default()), "SmartcropOptions { attention_x: 0, attention_y: 0, interesting: Attention, premultiplied: false }"),
        (format!("{:?}", EmbedOptions::default()), "EmbedOptions { extend: Black, background: [] }"),
        (format!("{:?}", SharpenOptions::default()), "SharpenOptions { sigma: 0.5, x1: 2.0, y2: 10.0, y3: 20.0, m1: 0.0, m2: 3.0 }"),
        (format!("{:?}", GaussblurOptions::default()), "GaussblurOptions { min_ampl: 0.2, precision: Integer }"),
        (format!("{:?}", ConvOptions::default()), "ConvOptions { precision: Float, layers: 5, cluster: 1 }"),
        (format!("{:?}", FlattenOptions::default()), "FlattenOptions { background: [], max_alpha: 255.0 }"),
        (format!("{:?}", JpegloadOptions::default()), "JpegloadOptions { shrink: 1, autorotate: false, unlimited: false, flags: None, memory: false, access: Random, fail_on: None, revalidate: false }"),
        (format!("{:?}", JpegsaveOptions::default()), "JpegsaveOptions { q: 75, optimize_coding: false, interlace: false, trellis_quant: false, overshoot_deringing: false, optimize_scans: false, quant_table: 0, subsample_mode: Auto, restart_interval: 0, keep: All, background: [], page_height: 0, profile: Some(\"sRGB\") }"),
        (format!("{:?}", PngsaveOptions::default()), "PngsaveOptions { compression: 6, interlace: false, filter: None, palette: false, q: 100, dither: 1.0, bitdepth: 8, effort: 7, keep: All, background: [], page_height: 0, profile: Some(\"sRGB\") }"),
        (format!("{:?}", WebpsaveOptions::default()), "WebpsaveOptions { q: 75, lossless: false, exact: false, preset: Default, smart_subsample: false, near_lossless: false, alpha_q: 100, min_size: false, kmin: 2147483646, kmax: 2147483647, effort: 4, target_size: 0, mixed: false, smart_deblock: false, passes: 1, keep: All, background: [], page_height: 0, profile: Some(\"sRGB\") }"),
    ];
    for (got, want) in probe {
        assert_eq!(got, want);
    }
    assert_eq!(ThumbnailBufferOptions::default().option_string, None);
    assert_eq!(ThumbnailImageOptions::default().height, 1);
    assert_eq!(ReduceOptions::default().gap, 0.0);
    assert!(!ShrinkOptions::default().ceil);
    assert_eq!(
        ColourspaceOptions::default().source_space,
        Interpretation::Srgb
    );
    assert!(!LinearOptions::default().uchar && !CastOptions::default().shift);
    assert_eq!(
        format!("{:?}", AutorotOptions::default()),
        "AutorotOptions { angle: D0, flip: false }"
    );
    assert_eq!(WebploadOptions::default().n, 1);
}

#[test]
fn enums_have_the_reference_discriminants() {
    assert_eq!(Kernel::Lanczos3 as i32, 5);
    assert_eq!(Interpretation::Srgb.to_i32(), Some(22));
    assert_eq!(Interpretation::from_i32(26), Some(Interpretation::Grey16));
    assert_eq!(BandFormat::from_i32(-1), Some(BandFormat::Notset));
    assert_eq!(BandFormat::Double as i32, 8);
    assert_eq!(Intent::Auto as i32, 32);
    assert_eq!(ForeignKeep::All as i32, 63);
    assert_eq!(ForeignPngFilter::All.to_u8(), Some(248));
    assert_eq!(CompassDirection::NorthWest as i32, 8);
    assert_eq!(Angle45::D315 as i32, 7);
    assert_eq!(Coding::Rad as i32, 6);
    assert_eq!(Access::from_i32(2), Some(Access::SequentialUnbuffered));
    assert_eq!(FailOn::from_i32(4), None);
    assert_eq!(PCS::Xyz as i32, 1);
    let _ = (
        ops::Align::High,
        ops::ForeignWebpPreset::Text,
        ops::ForeignSubsample::Off,
        ops::Size::Force,
    );
}
