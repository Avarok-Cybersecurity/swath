//! Replays all 125 cases of docs/spec/oracle/thumbnail-dims.json, plus the measured pairs and
//! the shrink-on-load table of docs/spec/02-behaviour-thumbnail.md.
use swath_core::resample::thumbnail::{plan, thumbnail_resize, Crop, Rect, Size, ThumbnailRequest};
use swath_core::{Image, Interpretation, Pixels, Sequential};

const JPEG: &[u32] = &[1, 2, 4, 8];

fn request(
    w: u32,
    h: u32,
    bw: u32,
    bh: Option<u32>,
    size: Size,
    crop: Crop,
) -> ThumbnailRequest<'static> {
    ThumbnailRequest {
        width: w,
        height: h,
        orientation: None,
        no_rotate: false,
        box_width: bw,
        box_height: bh,
        size,
        crop,
        load_shrinks: &[],
        linear: false,
    }
}

#[test]
fn every_dims_oracle_case() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec/oracle/thumbnail-dims.json"
    ))
    .unwrap();
    let cases: serde_json::Value = serde_json::from_str(&text).unwrap();
    let cases = cases.as_array().unwrap();
    let mut ok = 0;
    for c in cases {
        let dim = |v: &serde_json::Value, i: usize| v[i].as_u64().unwrap() as u32;
        let size = match c["size"].as_str().unwrap() {
            "both" => Size::Both,
            "up" => Size::Up,
            "down" => Size::Down,
            "force" => Size::Force,
            s => panic!("size {s}"),
        };
        let crop = match c["crop"].as_str().unwrap() {
            "none" => Crop::None,
            "centre" => Crop::Centre,
            s => panic!("crop {s}"),
        };
        let bh = c["height"].as_u64().map(|h| h as u32);
        let req = request(
            dim(&c["in"], 0),
            dim(&c["in"], 1),
            c["width"].as_u64().unwrap() as u32,
            bh,
            size,
            crop,
        );
        let planned = plan(&req).unwrap();
        // The residual resize (03 §1: max(1, round_half_up(N · scale))) must reach the plan.
        let len = |n: u32, s: f64| ((f64::from(n) * s + 0.5).floor() as u32).max(1);
        let reached = (
            len(planned.loaded.0, planned.hscale),
            len(planned.loaded.1, planned.vscale),
        );
        assert_eq!(reached, planned.resized, "{c}");
        let got = planned.output;
        let want = (dim(&c["out"], 0), dim(&c["out"], 1));
        assert_eq!(got, want, "{c}");
        ok += 1;
    }
    eprintln!("thumbnail-dims.json: {ok}/{} exact", cases.len());
    assert_eq!(ok, 125);
}

#[test]
fn measured_pairs_and_double_arithmetic() {
    let p = |w, h, bw, bh, size, crop| plan(&request(w, h, bw, bh, size, crop)).unwrap().output;
    assert_eq!(p(333, 777, 200, None, Size::Both, Crop::None), (86, 200));
    assert_eq!(p(750, 1000, 200, None, Size::Both, Crop::None), (150, 200));
    assert_eq!(p(2, 1, 99, None, Size::Both, Crop::None), (99, 49));
    assert_eq!(p(10, 5, 9, None, Size::Both, Crop::None), (9, 5));
    assert_eq!(
        p(1000, 750, 123, Some(45), Size::Both, Crop::Centre),
        (123, 45)
    );
    assert_eq!(p(1000, 750, 50, None, Size::Up, Crop::None), (1000, 750));
    assert_eq!(p(3, 2, 50, None, Size::Up, Crop::None), (50, 33));
}

#[test]
fn the_residual_resize_reaches_a_size_on_a_tie() {
    // 10x5 into 99: the height is 5 / f = 49.5 → 50, but 5 · (1 / f) = 49.4999… in double.
    let req = request(10, 5, 99, None, Size::Both, Crop::None);
    let p = plan(&req).unwrap();
    assert_eq!((p.output, p.resized), ((99, 50), (99, 50)));
    let img = Image::new(10, 5, 1, Interpretation::BW, Pixels::U8(vec![7; 50])).unwrap();
    let out = thumbnail_resize(&img, &p, 1 << 32, &Sequential).unwrap();
    assert_eq!((out.width(), out.height()), (99, 50));
}

#[test]
fn orientation_is_applied_before_fitting() {
    let mut r = request(60, 40, 30, Some(100), Size::Both, Crop::None);
    r.orientation = Some(6);
    let rotated = plan(&r).unwrap();
    assert_eq!(rotated.output, (30, 45));
    assert_eq!(
        rotated.resized,
        (45, 30),
        "resize runs in stored orientation"
    );
    assert_eq!(rotated.rotate, 6);
    r.no_rotate = true;
    let kept = plan(&r).unwrap();
    assert_eq!((kept.output, kept.rotate), ((30, 20), 1));
}

#[test]
fn jpeg_shrink_on_load_table() {
    for (target, s, loaded) in [
        (2000, 1, 4000),
        (1000, 2, 2000),
        (600, 2, 2000),
        (500, 4, 1000),
        (300, 4, 1000),
        (250, 8, 500),
        (200, 8, 500),
    ] {
        let mut r = request(4000, 3000, target, None, Size::Both, Crop::None);
        r.load_shrinks = JPEG;
        let pl = plan(&r).unwrap();
        assert_eq!(
            (pl.load_shrink, pl.loaded.0),
            (s, loaded),
            "target {target}"
        );
        r.linear = true;
        assert_eq!(
            plan(&r).unwrap().load_shrink,
            1,
            "linear disables shrink-on-load"
        );
    }
    let mut r = request(1001, 667, 125, None, Size::Both, Crop::None);
    r.load_shrinks = JPEG;
    assert_eq!(plan(&r).unwrap().loaded, (250, 166), "floor(W / 4)");
    r.box_width = 250;
    assert_eq!(plan(&r).unwrap().loaded, (500, 333), "floor(W / 2)");
}

#[test]
fn crop_windows() {
    let c = |crop| {
        plan(&request(10, 5, 5, None, Size::Both, crop))
            .unwrap()
            .crop
            .unwrap()
    };
    assert_eq!(
        c(Crop::Centre),
        Rect {
            left: 2,
            top: 0,
            width: 5,
            height: 5
        }
    );
    assert_eq!(
        c(Crop::Low),
        Rect {
            left: 0,
            top: 0,
            width: 5,
            height: 5
        }
    );
    assert_eq!(
        c(Crop::High),
        Rect {
            left: 5,
            top: 0,
            width: 5,
            height: 5
        }
    );
    let odd = plan(&request(11, 5, 5, None, Size::Both, Crop::Centre))
        .unwrap()
        .crop
        .unwrap();
    assert_eq!(odd.left, 3);
}

#[test]
fn unsupported_and_invalid_requests_fail() {
    for crop in [Crop::Entropy, Crop::Attention, Crop::All] {
        let e = plan(&request(100, 100, 10, None, Size::Both, crop)).unwrap_err();
        assert_eq!(e.message, "crop mode unsupported");
    }
    assert!(plan(&request(100, 100, 0, None, Size::Both, Crop::None)).is_err());
    assert!(plan(&request(0, 100, 10, None, Size::Both, Crop::None)).is_err());
    let mut r = request(100, 100, 10, None, Size::Both, Crop::None);
    r.orientation = Some(9);
    assert!(plan(&r).is_err());
}
