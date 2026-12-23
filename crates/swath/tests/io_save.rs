//! Saving through files and buffers: suffix option strings, their error texts (measured with
//! the libvips 8.19 CLI, e.g. `vips copy b.png 'o.jpg[q=90]'`) and the embedded profile (D3).
use libvips::error::Error;
use libvips::ops;
use libvips::VipsApp;
use swath as libvips;

mod support;
use support::{buffer_after, rgb};

#[test]
fn savers_take_suffix_options_and_report_bad_ones() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("io", false).unwrap();
    let img = rgb(8, 8);
    let to_buffer =
        Error::IOError("VipsImage:image_write_to_buffer - Cannot write content to buffer");
    let mut r = None;
    assert_eq!(
        buffer_after(&app, || r = Some(img.image_write_to_buffer("png"))),
        "VipsForeignSave: \"png\" is not a known file format\n"
    );
    assert_eq!(r.unwrap().unwrap_err(), to_buffer);
    for (suffix, text) in [
        (
            ".jpg[bogus=1]",
            "jpegsave_buffer: no property named `bogus'\n",
        ),
        (".jpg[q=90]", "jpegsave_buffer: no property named `q'\n"),
        (".jpg[Q=abc]", "jpegsave_buffer: 'abc' is not an integer\n"),
        (
            ".jpg[keep=bogus]",
            "jpegsave_buffer: flags 'VipsForeignKeep' has no member 'bogus'\n",
        ),
    ] {
        assert_eq!(
            buffer_after(&app, || assert!(img.image_write_to_buffer(suffix).is_err())),
            text,
            "{suffix}"
        );
    }
    let small = img.image_write_to_buffer(".jpg[Q=10,strip]").unwrap();
    let big = img.image_write_to_buffer(".JPG[Q=100]").unwrap();
    assert!(small.len() < big.len());
    let to_file = Error::IOError("VipsImage:image_write_to_file - Cannot write content to file");
    let text = buffer_after(&app, || {
        assert_eq!(
            img.image_write_to_file("/nonexist/o.jpg").unwrap_err(),
            to_file
        )
    });
    let system = support::system_text(std::fs::File::create("/nonexist/o.jpg").unwrap_err());
    assert_eq!(
        text,
        format!("/nonexist/o.jpg: unable to open for write\nsystem error: {system}\n")
    );
    let text = buffer_after(&app, || {
        assert_eq!(img.image_write_to_file("o.xyz").unwrap_err(), to_file)
    });
    assert_eq!(
        text,
        "VipsForeignSave: \"o.xyz\" is not a known file format\n"
    );
}

#[test]
fn with_opts_saves_embed_srgb_and_plain_saves_do_not() {
    let img = rgb(8, 8);
    let has_icc = |b: &[u8]| {
        b.windows(12).any(|w| w == b"ICC_PROFILE\0")
            || b.windows(4).any(|w| w == b"iCCP" || w == b"ICCP")
    };
    assert!(!has_icc(&ops::jpegsave_buffer(&img).unwrap()));
    assert!(has_icc(
        &ops::jpegsave_buffer_with_opts(&img, &Default::default()).unwrap()
    ));
    assert!(!has_icc(&ops::pngsave_buffer(&img).unwrap()));
    assert!(has_icc(
        &ops::pngsave_buffer_with_opts(&img, &Default::default()).unwrap()
    ));
    assert!(has_icc(
        &ops::webpsave_buffer_with_opts(&img, &Default::default()).unwrap()
    ));
    let none = ops::JpegsaveBufferOptions {
        keep: ops::ForeignKeep::None,
        ..Default::default()
    };
    assert!(!has_icc(
        &ops::jpegsave_buffer_with_opts(&img, &none).unwrap()
    ));
}
