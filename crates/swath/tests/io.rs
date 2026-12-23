//! Loading and saving through files and buffers, with the reference's option strings and error
//! texts (docs/spec/01, 04 "Loader errors", 05; texts measured with the libvips 8.19 CLI, e.g.
//! `vips copy 'b.jpg[foo=1]' o.v`).
use libvips::error::Error;
use libvips::ops::{self, Interpretation};
use libvips::{VipsApp, VipsImage};
use swath as libvips;

mod support;
use support::{buffer_after, rgb};

type Case<'a> = (
    Box<dyn Fn() -> libvips::Result<VipsImage> + 'a>,
    Error,
    String,
);

#[test]
fn lossless_formats_round_trip_exactly_through_files_and_buffers() {
    let img = rgb(13, 7);
    let dir = support::scratch("io-roundtrip");
    for name in ["a.png", "a.webp[lossless]"] {
        let path = dir.join(name).to_string_lossy().into_owned();
        img.image_write_to_file(&path).unwrap();
        let back = VipsImage::new_from_file(path.split('[').next().unwrap()).unwrap();
        assert_eq!(
            back.image_write_to_memory(),
            img.image_write_to_memory(),
            "{name}"
        );
        assert_eq!(back.get_interpretation().unwrap(), Interpretation::Srgb);
    }
    let png = img.image_write_to_buffer(".png").unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert_eq!(
        VipsImage::new_from_buffer(&png, "")
            .unwrap()
            .image_write_to_memory(),
        img.image_write_to_memory()
    );
    assert_eq!(
        ops::pngload_buffer(&png).unwrap().image_write_to_memory(),
        img.image_write_to_memory()
    );
    let webp = ops::webpsave_buffer_with_opts(
        &img,
        &ops::WebpsaveBufferOptions {
            lossless: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        ops::webpload_buffer(&webp).unwrap().image_write_to_memory(),
        img.image_write_to_memory()
    );
}

#[test]
fn jpeg_round_trips_closely_and_shrinks_on_load() {
    let img = rgb(64, 48);
    let jpg = img.image_write_to_buffer(".jpg[Q=95]").unwrap();
    assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
    let back = ops::jpegload_buffer(&jpg).unwrap();
    assert_eq!(
        (back.get_width(), back.get_height(), back.get_bands()),
        (64, 48, 3)
    );
    let half = VipsImage::new_from_buffer(&jpg, "shrink=2").unwrap();
    assert_eq!((half.get_width(), half.get_height()), (32, 24));
    let eighth = ops::jpegload_buffer_with_opts(
        &jpg,
        &ops::JpegloadBufferOptions {
            shrink: 8,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((eighth.get_width(), eighth.get_height()), (8, 6));
    let path = support::scratch("io-jpeg")
        .join("x.jpg")
        .to_string_lossy()
        .into_owned();
    ops::jpegsave(&img, &path).unwrap();
    let quarter = VipsImage::new_from_file(&format!("{path}[shrink=4]")).unwrap();
    assert_eq!((quarter.get_width(), quarter.get_height()), (16, 12));
    assert_eq!(ops::jpegload(&path).unwrap().get_width(), 64);
}

#[test]
fn loaders_report_the_reference_texts() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("io", false).unwrap();
    let png = rgb(4, 4).image_write_to_buffer(".png").unwrap();
    let dir = support::scratch("io-errors");
    let png_path = dir.join("b.png").to_string_lossy().into_owned();
    std::fs::write(&png_path, &png).unwrap();
    let garbage = dir.join("g.jpg").to_string_lossy().into_owned();
    std::fs::write(&garbage, b"garbage").unwrap();
    let cases: Vec<Case> = vec![
        (
            Box::new(|| VipsImage::new_from_file("nonexistent.jpg")),
            Error::InitializationError("VipsImage:new_from_file - Could not initialise VipsImage"),
            "VipsForeignLoad: file \"nonexistent.jpg\" does not exist\n".into(),
        ),
        (
            Box::new(|| ops::thumbnail("nonexistent.jpg", 10)),
            Error::ThumbnailError,
            "VipsForeignLoad: file \"nonexistent.jpg\" does not exist\n".into(),
        ),
        (
            Box::new(|| ops::thumbnail(&garbage, 10)),
            Error::ThumbnailError,
            format!("VipsForeignLoad: \"{garbage}\" is not a known file format\n"),
        ),
        (
            Box::new(|| ops::jpegload_buffer(&png)),
            Error::JpegloadBufferError,
            "VipsJpeg: Not a JPEG file: starts with 0x89 0x50\n".into(),
        ),
        (
            Box::new(|| ops::webpload_buffer(&png)),
            Error::WebploadBufferError,
            "webp: unable to parse image\n".into(),
        ),
        (
            Box::new(|| ops::pngload_buffer(b"\xFF\xD8\xFF\xE0")),
            Error::PngloadBufferError,
            String::new(),
        ),
        (
            Box::new(|| ops::jpegload("nofile.jpg")),
            Error::JpegloadError,
            format!(
                "nofile.jpg: unable to open for read\nsystem error: {}\n",
                support::system_text(std::fs::File::open("nofile.jpg").unwrap_err())
            ),
        ),
        (
            Box::new(|| VipsImage::new_from_file(&format!("{png_path}[shrink=2]"))),
            Error::InitializationError("VipsImage:new_from_file - Could not initialise VipsImage"),
            "pngload: no property named `shrink'\n".into(),
        ),
        (
            Box::new(|| VipsImage::new_from_buffer(b"garbage", "")),
            Error::InitializationError(
                "VipsImage:new_from_buffer - Could not initialise VipsImage",
            ),
            "VipsForeignLoad: buffer is not in a known format\n".into(),
        ),
    ];
    for (call, want, text) in cases {
        let mut result = None;
        assert_eq!(buffer_after(&app, || result = Some(call())), text);
        assert_eq!(result.unwrap().unwrap_err(), want);
    }
}

#[test]
fn jpeg_option_strings_are_checked_like_the_reference() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("io", false).unwrap();
    let jpg = rgb(16, 16).image_write_to_buffer(".jpg").unwrap();
    for (opts, text) in [
        ("foo=1", "jpegload_buffer: no property named `foo'\n"),
        ("shrink=3", "VipsFormatLoadJpeg: bad shrink factor 3\n"),
        ("shrink=x", "jpegload_buffer: 'x' is not an integer\n"),
        ("fail_on=bogus", "jpegload_buffer: enum 'VipsFailOn' has no member 'bogus', should be one of: none, truncated, error, warning\n"),
    ] {
        assert_eq!(buffer_after(&app, || assert!(VipsImage::new_from_buffer(&jpg, opts).is_err())), text, "{opts}");
    }
    assert!(VipsImage::new_from_buffer(&jpg, "[autorotate,fail-on=truncated]").is_ok());
}
