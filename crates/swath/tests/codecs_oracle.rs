//! docs/spec/oracle/codecs.json through the public savers and loaders.
use libvips::ops::{self, BandFormat, ForeignKeep, JpegsaveBufferOptions, PngsaveBufferOptions};
use libvips::VipsImage;
use swath as libvips;

mod support;

fn noise(w: i32, h: i32) -> VipsImage {
    let px: Vec<u8> = (0..w * h * 3)
        .map(|i: i32| (i.wrapping_mul(2654435761u32 as i32) >> 13) as u8)
        .collect();
    VipsImage::new_from_memory(&px, w, h, 3, BandFormat::Uchar).unwrap()
}

/// `"4:2:0"` or `"4:4:4"` from the luma sampling factors of the SOF segment.
fn chroma_subsample(jpg: &[u8]) -> &'static str {
    let at = jpg
        .windows(2)
        .position(|w| w == [0xFF, 0xC0] || w == [0xFF, 0xC2])
        .expect("SOF");
    match jpg[at + 11] {
        0x22 => "4:2:0",
        0x11 => "4:4:4",
        other => panic!("sampling {other:#x}"),
    }
}

fn case(name: &str) -> serde_json::Value {
    let all = support::oracle::raw("codecs.json");
    all.as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap()
        .clone()
}

#[test]
fn auto_subsampling_switches_at_q90() {
    let img = noise(64, 48);
    let want = case("jpegsave_auto_subsample");
    for (q, mode) in want["result"].as_object().unwrap() {
        let o = JpegsaveBufferOptions {
            q: q.parse().unwrap(),
            profile: None,
            ..Default::default()
        };
        let jpg = ops::jpegsave_buffer_with_opts(&img, &o).unwrap();
        assert_eq!(chroma_subsample(&jpg), mode.as_str().unwrap(), "Q {q}");
    }
    let on = JpegsaveBufferOptions {
        q: 95,
        subsample_mode: ops::ForeignSubsample::On,
        ..Default::default()
    };
    assert_eq!(
        chroma_subsample(&ops::jpegsave_buffer_with_opts(&img, &on).unwrap()),
        "4:2:0"
    );
    let off = JpegsaveBufferOptions {
        q: 50,
        subsample_mode: ops::ForeignSubsample::Off,
        ..Default::default()
    };
    assert_eq!(
        chroma_subsample(&ops::jpegsave_buffer_with_opts(&img, &off).unwrap()),
        "4:4:4"
    );
}

#[test]
fn keep_none_writes_no_application_segments() {
    let o = JpegsaveBufferOptions {
        keep: ForeignKeep::None,
        ..Default::default()
    };
    let jpg = ops::jpegsave_buffer_with_opts(&noise(16, 16), &o).unwrap();
    assert_eq!(&jpg[..4], &[0xFF, 0xD8, 0xFF, 0xDB]);
}

#[test]
fn png_bit_depth_follows_the_measured_rules() {
    let px: Vec<u8> = (0..4 * 4 * 3)
        .flat_map(|i| ((i * 4000) as u16).to_ne_bytes())
        .collect();
    let rgb16 = VipsImage::new_from_memory(&px, 4, 4, 3, BandFormat::Ushort).unwrap();
    let depth = |png: &[u8]| png[24];
    assert_eq!(
        depth(&ops::pngsave_buffer(&rgb16).unwrap()),
        16,
        "plain save keeps 16 bits"
    );
    let default = ops::pngsave_buffer_with_opts(&rgb16, &PngsaveBufferOptions::default()).unwrap();
    assert_eq!(depth(&default), 8, "_with_opts passes bitdepth 8");
    assert_eq!(
        depth(&rgb16.image_write_to_buffer(".png[bitdepth=8]").unwrap()),
        8
    );
}

#[test]
fn jpeg_shrink_on_load_sizes() {
    let jpg = noise(1001, 667).image_write_to_buffer(".jpg").unwrap();
    let want = case("jpegload_shrink_size");
    for s in [2, 4, 8] {
        let img = VipsImage::new_from_buffer(&jpg, &format!("shrink={s}")).unwrap();
        let size = format!("{}x{}", img.get_width(), img.get_height());
        assert_eq!(
            size,
            want["result"][format!("shrink {s}")].as_str().unwrap()
        );
    }
}
