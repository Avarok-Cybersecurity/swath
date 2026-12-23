//! docs/spec/oracle/thumbnail-dims.json: 125 input sizes and boxes, replayed through
//! `ops::thumbnail_image_with_opts` exactly as a crate user would set the options.
use libvips::ops::{self, BandFormat, ThumbnailImageOptions};
use libvips::VipsImage;
use serde_json::Value;
use swath as libvips;

mod support;
use support::cli::{crop, size};

#[test]
fn every_size_case_gives_the_measured_output_size() {
    let app = libvips::VipsApp::new("dims", false).unwrap();
    let cases = support::oracle::raw("thumbnail-dims.json");
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 125);
    let mut wrong = Vec::new();
    for c in cases {
        let dim = |v: &Value, i: usize| v[i].as_i64().unwrap() as i32;
        let (w, h) = (dim(&c["in"], 0), dim(&c["in"], 1));
        let width = c["width"].as_i64().unwrap() as i32;
        let img =
            VipsImage::new_from_memory(&vec![128u8; (w * h) as usize], w, h, 1, BandFormat::Uchar)
                .unwrap();
        let o = ThumbnailImageOptions {
            height: c["height"].as_i64().map_or(width, |v| v as i32),
            size: size(c["size"].as_str().unwrap()),
            crop: crop(c["crop"].as_str().unwrap()),
            ..Default::default()
        };
        let out = match ops::thumbnail_image_with_opts(&img, width, &o) {
            Ok(out) => out,
            Err(e) => {
                wrong.push(format!("{c}: {e} {}", app.error_buffer().unwrap_or("")));
                app.error_clear();
                continue;
            }
        };
        let got = (out.get_width(), out.get_height());
        let want = (dim(&c["out"], 0), dim(&c["out"], 1));
        if got != want {
            wrong.push(format!("{c}: got {got:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
