//! The error type and the global error buffer behave as the reference crate's
//! (docs/spec/01-api-libvips-crate.md, "Errors"; docs/spec/04-behaviour-ops.md).
use libvips::error::Error;
use libvips::ops;
use libvips::{VipsApp, VipsImage};
use swath as libvips;

mod support;

fn grey(w: i32, h: i32) -> VipsImage {
    let px: Vec<u8> = (0..w * h).map(|i| i as u8).collect();
    VipsImage::new_from_memory(&px, w, h, 1, ops::BandFormat::Uchar).unwrap()
}

#[test]
fn display_and_debug_texts_are_the_measured_ones() {
    assert_eq!(
        Error::ExtractAreaError.to_string(),
        "vips error: ExtractAreaError. Check error buffer for more details"
    );
    let e = Error::InitializationError("VipsImage:new_from_file - Could not initialise VipsImage");
    assert_eq!(
        e.to_string(),
        "vips error: InitializationError - VipsImage:new_from_file - Could not initialise VipsImage"
    );
    assert_eq!(
        format!("{e:?}"),
        "InitializationError(\"VipsImage:new_from_file - Could not initialise VipsImage\")"
    );
    let io = Error::IOError("VipsImage:image_write_to_buffer - Cannot write content to buffer");
    assert_eq!(
        format!("{io:?}"),
        "IOError(\"VipsImage:image_write_to_buffer - Cannot write content to buffer\")"
    );
    assert_eq!(format!("{:?}", Error::ThumbnailError), "ThumbnailError");
}

#[test]
fn error_is_a_std_error_and_send_sync() {
    fn check<T: std::error::Error + Send + Sync + 'static>() {}
    check::<Error>();
    let boxed: Box<dyn std::error::Error> = Box::new(Error::ResizeError);
    assert!(boxed.to_string().contains("ResizeError"));
}

#[test]
fn every_op_family_has_a_unit_variant() {
    let names: Vec<String> = Error::unit_variants()
        .iter()
        .map(|e| format!("{e:?}"))
        .collect();
    assert_eq!(names.len(), 289);
    for expect in [
        "ThumbnailError",
        "ThumbnailBufferError",
        "ThumbnailImageError",
        "ResizeError",
        "ReduceError",
        "ReducehError",
        "ReducevError",
        "ShrinkError",
        "ExtractAreaError",
        "SmartcropError",
        "EmbedError",
        "GravityError",
        "FlipError",
        "RotError",
        "Rot45Error",
        "RotateError",
        "AutorotError",
        "SharpenError",
        "GaussblurError",
        "ConvError",
        "ColourspaceError",
        "FlattenError",
        "InvertError",
        "LinearError",
        "CastError",
        "JpegloadError",
        "JpegloadBufferError",
        "PngloadError",
        "PngloadBufferError",
        "WebploadError",
        "WebploadBufferError",
        "JpegsaveError",
        "JpegsaveBufferError",
        "PngsaveError",
        "PngsaveBufferError",
        "WebpsaveError",
        "WebpsaveBufferError",
    ] {
        assert!(names.iter().any(|n| n == expect), "{expect} missing");
    }
}

#[test]
fn messages_accumulate_until_cleared() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("errors", false).unwrap();
    app.error_clear();
    assert_eq!(app.error_buffer().unwrap(), "");
    app.error("extract_area", "bad extract area").unwrap();
    app.error("extract_area", "bad extract area").unwrap();
    assert_eq!(
        app.error_buffer().unwrap(),
        "extract_area: bad extract area\nextract_area: bad extract area\n"
    );
    app.error_clear();
    assert_eq!(app.error_buffer().unwrap(), "");
}

#[test]
fn frozen_buffer_records_nothing_until_thawed() {
    let _g = support::buffer_lock();
    let app = VipsApp::default("errors").unwrap();
    app.error_clear();
    app.freeze_error_buffer();
    app.error("a", "dropped").unwrap();
    assert_eq!(app.error_buffer().unwrap(), "");
    app.error_thaw();
    app.error("a", "kept").unwrap();
    assert_eq!(app.error_buffer().unwrap(), "a: kept\n");
    app.error_clear();
}

#[test]
fn error_system_appends_the_system_line() {
    let _g = support::buffer_lock();
    let app = VipsApp::default("errors").unwrap();
    app.error_clear();
    app.error_system(2, "x.jpg", "unable to open for read")
        .unwrap();
    // The system line is the platform's own text for the code, as libvips prints strerror().
    let text = support::system_text(std::io::Error::from_raw_os_error(2));
    #[cfg(unix)]
    assert_eq!(text, "No such file or directory");
    assert_eq!(
        app.error_buffer().unwrap(),
        format!("x.jpg: unable to open for read\nsystem error: {text}\n")
    );
    app.error_clear();
}

#[test]
fn linear_with_unequal_lengths_fails_with_an_empty_buffer() {
    let _g = support::buffer_lock();
    let app = VipsApp::default("errors").unwrap();
    app.error_clear();
    let r = ops::linear(&grey(2, 2), &mut [1.0, 2.0], &mut [0.0]);
    assert_eq!(r.unwrap_err(), Error::LinearError);
    assert_eq!(app.error_buffer().unwrap(), "");
}

#[test]
fn required_arguments_out_of_range_name_the_parameter() {
    let _g = support::buffer_lock();
    let app = VipsApp::default("errors").unwrap();
    let img = grey(6, 5);
    type Call = Box<dyn Fn() -> libvips::Result<VipsImage>>;
    let cases: Vec<(Call, Error, &str)> = vec![
        (
            Box::new(|| ops::gaussblur(&grey(6, 5), -1.0)),
            Error::GaussblurError,
            "gaussblur: parameter sigma not set\n",
        ),
        (
            Box::new(|| ops::gaussblur(&grey(6, 5), 1001.0)),
            Error::GaussblurError,
            "gaussblur: parameter sigma not set\n",
        ),
        (
            Box::new(|| ops::extract_area(&grey(6, 5), 0, 0, 0, 1)),
            Error::ExtractAreaError,
            "extract_area: parameter width not set\n",
        ),
        (
            Box::new(|| ops::embed(&grey(6, 5), 0, 0, 0, 5)),
            Error::EmbedError,
            "embed: parameter width not set\n",
        ),
        (
            Box::new(|| ops::thumbnail_image(&grey(6, 5), 0)),
            Error::ThumbnailImageError,
            "thumbnail_image: parameter width not set\n",
        ),
        (
            Box::new(|| ops::resize(&grey(6, 5), f64::NAN)),
            Error::ResizeError,
            "resize: parameter scale not set\n",
        ),
        (
            Box::new(|| ops::reduce(&grey(6, 5), 0.5, 1.0)),
            Error::ReduceError,
            "reduce: parameter hshrink not set\n",
        ),
        (
            Box::new(|| ops::shrinkv(&grey(6, 5), 0)),
            Error::ShrinkvError,
            "shrinkv: parameter vshrink not set\n",
        ),
    ];
    for (call, want, text) in cases {
        app.error_clear();
        assert_eq!(call().unwrap_err(), want);
        assert_eq!(app.error_buffer().unwrap(), text);
    }
    app.error_clear();
    let _ = ops::gaussblur(&img, -1.0);
    assert_eq!(
        app.error_buffer().unwrap(),
        "gaussblur: parameter sigma not set\n"
    );
    app.error_clear();
    let _ = ops::thumbnail("missing.jpg", 0);
    assert_eq!(
        app.error_buffer().unwrap(),
        "thumbnail: parameter width not set\n"
    );
    app.error_clear();
}
