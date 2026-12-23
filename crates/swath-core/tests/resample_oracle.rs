//! Replays docs/spec/oracle/resize.json (29 cases): the recorded pixels must match within ±1
//! (uchar, 03 §5) and the per-band statistics closely.
mod resample_common;
use resample_common::oracle::{flag, input, kernel, load, score};
use resample_common::Reverse;
use serde_json::Value;
use swath_core::resample::{reduce, resize, shrink, Resize};
use swath_core::Image;

fn run_resize_case(case: &Value) -> Image {
    let cmd = case["command"].as_str().unwrap();
    let args: Vec<&str> = cmd.split_whitespace().collect();
    let img = input(case);
    let num = |s: &str| s.parse::<f64>().unwrap();
    match args[1] {
        "resize" => {
            let scale = num(args[4]);
            let opts = Resize {
                scale,
                vscale: flag(&args, "--vscale").map_or(scale, num),
                kernel: kernel(flag(&args, "--kernel").unwrap_or("lanczos3")),
                gap: flag(&args, "--gap").map_or(2.0, num),
                max_pixels: 1 << 24,
            };
            resize(&img, &opts, &Reverse).unwrap()
        }
        "reduce" => {
            let k = kernel(flag(&args, "--kernel").unwrap_or("lanczos3"));
            reduce(&img, num(args[4]), num(args[5]), k, 0.0, &Reverse).unwrap()
        }
        "shrink" => shrink(&img, num(args[4]), num(args[5]), false, &Reverse).unwrap(),
        op => panic!("op {op}"),
    }
}

#[test]
fn every_resize_oracle_case() {
    let (mut close, mut exact, mut n, mut cases_ok) = (0, 0, 0, 0);
    let cases = load("resize.json");
    for case in &cases {
        let out = run_resize_case(case);
        let (c, e, k, worst) = score(&out, case);
        eprintln!(
            "{:<28} pixels exact {e}/{k} within ±1 {c}/{k}, stats err {worst:.3}",
            case["name"].as_str().unwrap()
        );
        let nearest = case["command"].as_str().unwrap().contains("nearest");
        if c == k && (worst <= 1.0 || nearest) {
            cases_ok += 1;
        }
        (close, exact, n) = (close + c, exact + e, n + k);
    }
    eprintln!("resize.json: {cases_ok}/{} cases within tolerance, samples exact {exact}/{n}, within ±1 {close}/{n}", cases.len());
    assert_eq!(cases_ok, cases.len());
}
