//! `thumbnail`, `thumbnail_buffer`, `thumbnail_image` end to end (docs/spec/02, 04 §autorot,
//! oracle/codecs.json `autorot_corners`).
use libvips::image::{Image, Interpretation as CoreInterp, Pixels};
use libvips::ops::{
    self, BandFormat, Interesting, Interpretation, ThumbnailBufferOptions, ThumbnailOptions,
};
use libvips::VipsImage;
use swath as libvips;

mod support;

fn gradient(w: i32, h: i32) -> VipsImage {
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            px.extend([(x * 255 / w) as u8, (y * 255 / h) as u8, 128]);
        }
    }
    VipsImage::new_from_memory(&px, w, h, 3, BandFormat::Uchar).unwrap()
}

#[test]
fn file_and_buffer_thumbnails_fit_the_box() {
    let jpg = gradient(400, 300).image_write_to_buffer(".jpg").unwrap();
    let t = ops::thumbnail_buffer(&jpg, 100).unwrap();
    assert_eq!((t.get_width(), t.get_height()), (100, 75));
    let path = support::scratch("thumb")
        .join("g.jpg")
        .to_string_lossy()
        .into_owned();
    std::fs::write(&path, &jpg).unwrap();
    let t = ops::thumbnail(&path, 30).unwrap();
    assert_eq!((t.get_width(), t.get_height(), t.get_bands()), (30, 23, 3));
    assert_eq!(t.get_interpretation().unwrap(), Interpretation::Srgb);
    let o = ThumbnailOptions {
        height: 30,
        crop: Interesting::Centre,
        ..Default::default()
    };
    let t = ops::thumbnail_with_opts(&path, 30, &o).unwrap();
    assert_eq!((t.get_width(), t.get_height()), (30, 30));
    let o = ThumbnailBufferOptions {
        height: 20,
        option_string: Some("fail_on=truncated".into()),
        ..Default::default()
    };
    assert_eq!(
        ops::thumbnail_buffer_with_opts(&jpg, 200, &o)
            .unwrap()
            .get_height(),
        20
    );
}

#[test]
fn default_options_give_a_one_pixel_high_box_as_in_the_reference() {
    // Decision D1: ThumbnailOptions::default() has height 1.
    let t = ops::thumbnail_image_with_opts(&gradient(40, 30), 20, &Default::default()).unwrap();
    assert_eq!((t.get_width(), t.get_height()), (1, 1));
    let t = ops::thumbnail_image(&gradient(40, 30), 20).unwrap();
    assert_eq!((t.get_width(), t.get_height()), (20, 15));
}

/// The 60x40 test card of docs/spec/04: TL yellow, TR green, BL red, BR black.
fn card(orientation: u8) -> VipsImage {
    let (w, h) = (60u32, 40u32);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend(match (x < w / 2, y < h / 2) {
                (true, true) => [255, 255, 0],
                (false, true) => [0, 255, 0],
                (true, false) => [255, 0, 0],
                (false, false) => [0, 0, 0],
            });
        }
    }
    let mut img = Image::new(w, h, 3, CoreInterp::Srgb, Pixels::U8(px)).unwrap();
    img.meta.orientation = Some(orientation);
    VipsImage::from(img)
}

fn corners(img: &VipsImage) -> String {
    let (w, h) = (img.get_width() as usize, img.get_height() as usize);
    let px = img.image_write_to_memory();
    let name = |x: usize, y: usize| match &px[(y * w + x) * 3..(y * w + x) * 3 + 3] {
        [255, 255, 0] => 'Y',
        [0, 255, 0] => 'G',
        [255, 0, 0] => 'R',
        [0, 0, 0] => 'K',
        _ => '?',
    };
    format!(
        "{}{}/{}{} {w}x{h}",
        name(0, 0),
        name(w - 1, 0),
        name(0, h - 1),
        name(w - 1, h - 1)
    )
}

#[test]
fn autorot_matches_the_orientation_corner_table() {
    let oracle = support::oracle::raw("codecs.json");
    let table = oracle
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "autorot_corners")
        .unwrap();
    for n in 1..=8u8 {
        let out = ops::autorot(&card(n)).unwrap();
        assert_eq!(
            corners(&out),
            table["result"][n.to_string()].as_str().unwrap(),
            "orientation {n}"
        );
        assert_eq!(out.get_orientation(), 1);
    }
}

#[test]
fn thumbnail_applies_orientation_before_fitting_unless_told_not_to() {
    let o = ThumbnailOptions {
        height: 100,
        ..Default::default()
    };
    let jpg = card(6);
    let t = ops::thumbnail_image_with_opts(
        &jpg,
        30,
        &ops::ThumbnailImageOptions {
            height: o.height,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((t.get_width(), t.get_height()), (30, 45));
    let keep = ops::ThumbnailImageOptions {
        height: 100,
        no_rotate: true,
        ..Default::default()
    };
    let t = ops::thumbnail_image_with_opts(&jpg, 30, &keep).unwrap();
    assert_eq!(
        (t.get_width(), t.get_height(), t.get_orientation()),
        (30, 20, 6)
    );
}

#[test]
fn alpha_is_premultiplied_around_the_resize() {
    // docs/spec/02 §5: left half opaque red, right half transparent green; no green bleeds.
    let mut px = Vec::new();
    for _y in 0..8 {
        for x in 0..16 {
            px.extend(if x < 8 {
                [255, 0, 0, 255]
            } else {
                [0, 255, 0, 0]
            });
        }
    }
    let img = VipsImage::new_from_memory(&px, 16, 8, 4, BandFormat::Uchar).unwrap();
    let t = ops::thumbnail_image(&img, 4).unwrap();
    let out = t.image_write_to_memory();
    assert_eq!((t.get_width(), t.get_height(), t.get_bands()), (4, 2, 4));
    for p in out.chunks_exact(4) {
        assert!(p[1] <= 1, "green bled: {p:?}");
    }
    // Measured boundary pixels [254,0,0,241] and [255,0,0,14], integer resampling ±1 (spec 03 §5).
    let near = |got: &[u8], want: [u8; 4]| got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 1);
    assert!(near(&out[4..8], [254, 0, 0, 241]), "{:?}", &out[4..8]);
    assert!(near(&out[8..12], [255, 0, 0, 14]), "{:?}", &out[8..12]);
}

#[test]
fn one_worker_and_many_give_identical_bytes() {
    let app = libvips::VipsApp::new("threads", false).unwrap();
    let jpg = gradient(640, 480).image_write_to_buffer(".jpg").unwrap();
    let run = |n: i32| {
        app.concurrency_set(n);
        let t = ops::thumbnail_buffer(&jpg, 123).unwrap();
        let b = ops::gaussblur(&t, 2.0).unwrap();
        (
            t.image_write_to_memory(),
            b.image_write_to_memory(),
            ops::resize(&b, 0.37).unwrap().image_write_to_memory(),
        )
    };
    let one = run(1);
    assert_eq!(one, run(7));
    assert_eq!(one, run(16));
    app.concurrency_set(0);
}
