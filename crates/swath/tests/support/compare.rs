//! Comparing an operation's result with an oracle's expected output.
use libvips::ops::BandFormat;
use libvips::VipsImage;
use serde_json::Value;
use swath as libvips;

/// The samples of `img` as `f64`, row-major interleaved, through `image_write_to_memory`.
pub fn samples(img: &VipsImage) -> Vec<f64> {
    let bytes = img.image_write_to_memory();
    match img.get_format().expect("format") {
        BandFormat::Uchar => bytes.iter().map(|&b| f64::from(b)).collect(),
        BandFormat::Ushort => bytes
            .chunks_exact(2)
            .map(|c| f64::from(u16::from_ne_bytes([c[0], c[1]])))
            .collect(),
        BandFormat::Float => bytes
            .chunks_exact(4)
            .map(|c| f64::from(f32::from_ne_bytes([c[0], c[1], c[2], c[3]])))
            .collect(),
        BandFormat::Double => bytes
            .chunks_exact(8)
            .map(|c| f64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
            .collect(),
        other => panic!("format {other:?} is never produced"),
    }
}

fn norm(name: &str) -> String {
    name.to_ascii_lowercase().replace(['_', '-'], "")
}

/// Allowed difference for one sample: integers `int_tol`, floats 1e-4 relative (oracle values
/// are rounded to 4 decimals).
fn close(got: f64, want: f64, float: bool, int_tol: f64) -> bool {
    if float {
        (got - want).abs() <= 1e-4 * want.abs().max(1.0) + 5e-5
    } else {
        (got - want).abs() <= int_tol
    }
}

/// Compares `img` with `expected` (an oracle `output`). `int_tol` is the tolerance for integer
/// samples (0 for geometry, 1 for resampling, blur and colour).
pub fn against(img: &VipsImage, expected: &Value, int_tol: f64) -> Result<(), String> {
    let format = format!("{:?}", img.get_format().unwrap());
    if let Some(want) = expected.get("format").and_then(Value::as_str) {
        if norm(want) != norm(&format) {
            return Err(format!("format {format}, expected {want}"));
        }
    }
    if let Some(want) = expected.get("interpretation").and_then(Value::as_str) {
        let got = format!("{:?}", img.get_interpretation().unwrap());
        if norm(want) != norm(&got) {
            return Err(format!("interpretation {got}, expected {want}"));
        }
    }
    let float = matches!(
        img.get_format().unwrap(),
        BandFormat::Float | BandFormat::Double
    );
    let got = samples(img);
    let (w, b) = (img.get_width() as usize, img.get_bands() as usize);
    if let Some(array) = expected.get("array_hwc") {
        let (ew, eh, eb, want) = super::oracle::samples_hwc(array);
        let dims = (img.get_width(), img.get_height(), img.get_bands());
        if dims != (ew, eh, eb) {
            return Err(format!("size {dims:?}, expected {:?}", (ew, eh, eb)));
        }
        for (i, (g, e)) in got.iter().zip(&want).enumerate() {
            if !close(*g, *e, float, int_tol) {
                return Err(format!(
                    "sample {i} (x {}, y {}): {g}, expected {e}",
                    i / b % w,
                    i / b / w
                ));
            }
        }
        return Ok(());
    }
    let dim = |k: &str| {
        expected[k]
            .as_i64()
            .or_else(|| expected[k].as_str()?.parse().ok())
            .unwrap() as i32
    };
    let dims = (img.get_width(), img.get_height(), img.get_bands());
    if dims != (dim("width"), dim("height"), dim("bands")) {
        return Err(format!(
            "size {dims:?}, expected {:?}",
            (dim("width"), dim("height"), dim("bands"))
        ));
    }
    for p in expected["pixels"].as_array().into_iter().flatten() {
        let (x, y) = (
            p["x"].as_u64().unwrap() as usize,
            p["y"].as_u64().unwrap() as usize,
        );
        for (k, e) in p["v"].as_array().unwrap().iter().enumerate() {
            let g = got[(y * w + x) * b + k];
            if !close(g, e.as_f64().unwrap(), float, int_tol) {
                return Err(format!("pixel ({x}, {y}) band {k}: {g}, expected {e}"));
            }
        }
    }
    for (k, s) in expected["stats_per_band"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let band: Vec<f64> = got.iter().skip(k).step_by(b).copied().collect();
        let n = band.len() as f64;
        let avg = band.iter().sum::<f64>() / n;
        let want = s["avg"].as_f64().unwrap();
        if (avg - want).abs() > 0.5 {
            return Err(format!("band {k} mean {avg}, expected {want}"));
        }
    }
    Ok(())
}
