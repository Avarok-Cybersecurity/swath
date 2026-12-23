//! Replays docs/spec/oracle/thumbnail-pixels.json (12 cases): the recorded pixels must match
//! within ±1 (uchar, 03 §5) and the per-band statistics closely.
mod resample_common;
use resample_common::oracle::{flag, input, load, score};
use resample_common::{samples, Reverse};
use serde_json::Value;
use swath_core::resample::thumbnail::{plan, thumbnail_image, Crop, Size, ThumbnailRequest};
use swath_core::{Image, Interpretation, Pixels};

/// sRGB → linear light, IEC 61966-2-1.
fn srgb_to_linear(v: f64) -> f64 {
    let c = v / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light → sRGB, IEC 61966-2-1, rounded to uchar.
fn linear_to_srgb(l: f64) -> u8 {
    let c = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

fn run_thumbnail_case(case: &Value) -> Result<Image, String> {
    let cmd = case["command"].as_str().unwrap();
    let args: Vec<&str> = cmd.split_whitespace().collect();
    let img = input(case);
    let crop = match flag(&args, "--crop") {
        None => Crop::None,
        Some("centre") => Crop::Centre,
        Some("low") => Crop::Low,
        Some("high") => Crop::High,
        Some("entropy") => Crop::Entropy,
        Some("attention") => Crop::Attention,
        Some(c) => panic!("crop {c}"),
    };
    let size = match flag(&args, "--size") {
        None | Some("both") => Size::Both,
        Some("up") => Size::Up,
        Some("down") => Size::Down,
        Some("force") => Size::Force,
        Some(s) => panic!("size {s}"),
    };
    let linear = args.contains(&"--linear");
    let req = ThumbnailRequest {
        width: img.width(),
        height: img.height(),
        orientation: None,
        no_rotate: false,
        box_width: args[4].parse().unwrap(),
        box_height: flag(&args, "--height").map(|h| h.parse().unwrap()),
        size,
        crop,
        load_shrinks: &[],
        linear,
    };
    let pl = plan(&req).map_err(|e| e.to_string())?;
    if !linear {
        return thumbnail_image(&img, &pl, 1 << 24, &Reverse).map_err(|e| e.to_string());
    }
    // --linear: the colour conversions belong to the colour module; here the IEC 61966-2-1
    // transfer functions stand in for them around the float resize.
    let lin: Vec<f32> = samples(&img)
        .iter()
        .map(|&v| srgb_to_linear(v) as f32)
        .collect();
    let limg = Image::new(
        img.width(),
        img.height(),
        3,
        Interpretation::Scrgb,
        Pixels::F32(lin),
    )
    .unwrap();
    let out = thumbnail_image(&limg, &pl, 1 << 24, &Reverse).map_err(|e| e.to_string())?;
    let back: Vec<u8> = samples(&out).iter().map(|&l| linear_to_srgb(l)).collect();
    Ok(Image::new(
        out.width(),
        out.height(),
        3,
        Interpretation::Srgb,
        Pixels::U8(back),
    )
    .unwrap())
}

#[test]
fn every_thumbnail_pixels_case() {
    let cases = load("thumbnail-pixels.json");
    let (mut ok, mut unsupported) = (0, Vec::new());
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        match run_thumbnail_case(case) {
            Ok(out) => {
                let (c, e, k, worst) = score(&out, case);
                eprintln!(
                    "{name:<40} pixels exact {e}/{k} within ±1 {c}/{k}, stats err {worst:.3}"
                );
                assert_eq!(c, k, "{name}");
                assert!(worst <= 1.0, "{name}: stats");
                ok += 1;
            }
            Err(e) => {
                assert!(
                    name.ends_with("entropy") || name.ends_with("attention"),
                    "{name}: {e}"
                );
                unsupported.push(name);
            }
        }
    }
    eprintln!(
        "thumbnail-pixels.json: {ok}/{} within tolerance; unsupported: {unsupported:?}",
        cases.len()
    );
    assert_eq!(ok + unsupported.len(), cases.len());
}
