//! Replays every non-resampling case of docs/spec/oracle/ops.json (generated with the reference
//! CLI, `vips <op> in.v out.v …`, each case recording its command) and reports how many match.
#[path = "ops_common/mod.rs"]
mod ops_common;

use ops_common::{dispatch, format_name, input_image, oracle, samples};
use serde_json::Value;
use swath_core::colour::lab::lab_to_labs;

#[derive(Debug, PartialEq)]
enum Verdict {
    Exact,
    WithinOne,
    Mismatch(String),
    NotApplicable(&'static str),
}

fn judge(case: &Value) -> Verdict {
    let name = case["name"].as_str().unwrap();
    if name.starts_with("resize") {
        return Verdict::NotApplicable("resampling (resample module)");
    }
    let cmd = case["command"].as_str().unwrap();
    let Some(img) = input_image(&case["input"]) else {
        return Verdict::NotApplicable("input format not stored");
    };
    let got = dispatch::run(cmd, case["note"].as_str().unwrap_or(""), &img);
    if let Some(err) = case["error"].as_str() {
        return match got {
            Err(e) if e.to_string() == err => Verdict::Exact,
            other => Verdict::Mismatch(format!("want error {err:?}, got {other:?}")),
        };
    }
    let out = match got {
        Ok(Some(o)) => o,
        Ok(None) => return Verdict::NotApplicable("feature not implemented"),
        Err(e) => return Verdict::Mismatch(format!("error {e}")),
    };
    let want = &case["output"];
    let (w, h, b, expect) = ops_common::flat(&want["array_hwc"]);
    let mut have = samples(&out);
    let fmt = want["format"].as_str().unwrap();
    if fmt == "short" && cmd.contains("labs") {
        have = have
            .chunks_exact(3)
            .flat_map(|p| lab_to_labs([p[0], p[1], p[2]]).map(f64::from))
            .collect();
    } else if !matches!(fmt, "uchar" | "ushort" | "float" | "double") {
        return Verdict::NotApplicable("output format not stored");
    } else if fmt != format_name(&out) {
        return Verdict::Mismatch(format!("format {} want {fmt}", format_name(&out)));
    }
    if (out.width(), out.height(), out.bands()) != (w, h, b) {
        return Verdict::Mismatch(format!(
            "dims {}x{}x{} want {w}x{h}x{b}",
            out.width(),
            out.height(),
            out.bands()
        ));
    }
    let float = matches!(fmt, "float" | "double");
    let hue = cmd.ends_with(" lch");
    let mut worst = 0.0f64;
    for (i, (g, e)) in have.iter().zip(&expect).enumerate() {
        let tol = if hue && i % 3 == 2 && expect[i - 1].abs() < 0.05 {
            1.0
        } else {
            1e-4 * e.abs().max(1.0)
        };
        let d = (g - e).abs();
        worst = worst.max(if float { d / tol } else { d });
    }
    match worst {
        x if float && x <= 1.0 => Verdict::Exact,
        x if !float && x == 0.0 => Verdict::Exact,
        x if !float && x <= 1.0 => Verdict::WithinOne,
        x => Verdict::Mismatch(format!(
            "worst {x} (float tol units: {float})\n have {have:?}\n want {expect:?}"
        )),
    }
}

#[test]
fn replay_ops_oracle() {
    let cases = oracle("ops.json");
    assert_eq!(cases.len(), 102);
    let (mut exact, mut one, mut bad, mut na) = (0, 0, Vec::new(), Vec::new());
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        match judge(case) {
            Verdict::Exact => exact += 1,
            Verdict::WithinOne => one += 1,
            Verdict::Mismatch(why) => bad.push(format!("{name}: {why}")),
            Verdict::NotApplicable(why) => na.push(format!("{name}: {why}")),
        }
    }
    println!(
        "ops oracle: {exact} exact, {one} within ±1, {} mismatching, {} not applicable",
        bad.len(),
        na.len()
    );
    for n in &na {
        println!("  n/a {n}");
    }
    assert!(bad.is_empty(), "mismatches:\n{}", bad.join("\n"));
    // Ratchet: every applicable case is exact today, so a ±1 drift is a regression too.
    assert_eq!(
        (exact, one, na.len()),
        (63, 0, 39),
        "oracle verdicts changed"
    );
}
