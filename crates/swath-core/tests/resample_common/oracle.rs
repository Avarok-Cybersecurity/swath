//! Loading the resample oracle cases (docs/spec/oracle) and scoring an output against one.
use serde_json::Value;
use swath_core::resample::Kernel;
use swath_core::Image;

use super::{mod_pattern, samples, sin_pattern};

pub fn load(name: &str) -> Vec<Value> {
    let path = format!(
        "{}/../../docs/spec/oracle/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v.as_array().unwrap().clone()
}

pub fn input(case: &Value) -> Image {
    let i = &case["input"];
    let (w, h) = (
        i["width"].as_u64().unwrap() as u32,
        i["height"].as_u64().unwrap() as u32,
    );
    let g = i["generator"].as_str().unwrap();
    if g.contains("sin(") {
        sin_pattern(w, h, 3)
    } else if g.contains("mod 256") {
        mod_pattern(w, h, 3)
    } else {
        panic!("unknown generator {g}")
    }
}

pub fn kernel(name: &str) -> Kernel {
    match name {
        "nearest" => Kernel::Nearest,
        "linear" => Kernel::Linear,
        "cubic" => Kernel::Cubic,
        "mitchell" => Kernel::Mitchell,
        "lanczos2" => Kernel::Lanczos2,
        "lanczos3" => Kernel::Lanczos3,
        "mks2013" => Kernel::Mks2013,
        "mks2021" => Kernel::Mks2021,
        k => panic!("kernel {k}"),
    }
}

/// Value of `--flag` in a CLI argument list.
pub fn flag<'a>(args: &'a [&'a str], name: &str) -> Option<&'a str> {
    args.iter().position(|a| *a == name).map(|i| args[i + 1])
}

/// (pixels within ±1, pixels exact, pixels) and the largest statistics error, for one case.
pub fn score(out: &Image, expect: &Value) -> (usize, usize, usize, f64) {
    let o = &expect["output"];
    assert_eq!(
        (out.width() as u64, out.height() as u64),
        (o["width"].as_u64().unwrap(), o["height"].as_u64().unwrap())
    );
    let v = samples(out);
    let bands = out.bands() as usize;
    let (mut close, mut exact, mut n) = (0, 0, 0);
    for p in o["pixels"].as_array().unwrap() {
        let (x, y) = (
            p["x"].as_u64().unwrap() as usize,
            p["y"].as_u64().unwrap() as usize,
        );
        for (b, want) in p["v"].as_array().unwrap().iter().enumerate() {
            let got = v[(y * out.width() as usize + x) * bands + b];
            let want = want.as_f64().unwrap();
            n += 1;
            close += ((got - want).abs() <= 1.0) as usize;
            exact += (got == want) as usize;
        }
    }
    let mut worst: f64 = 0.0;
    for (b, st) in o["stats_per_band"].as_array().unwrap().iter().enumerate() {
        let band: Vec<f64> = v.iter().skip(b).step_by(bands).copied().collect();
        let mean = band.iter().sum::<f64>() / band.len() as f64;
        let min = band.iter().copied().fold(f64::MAX, f64::min);
        let max = band.iter().copied().fold(f64::MIN, f64::max);
        worst = worst.max((mean - st["avg"].as_f64().unwrap()).abs());
        worst = worst
            .max((min - st["min"].as_f64().unwrap()).abs())
            .max((max - st["max"].as_f64().unwrap()).abs());
    }
    (close, exact, n, worst)
}
