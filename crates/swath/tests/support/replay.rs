//! Replaying a whole oracle file and judging each case against docs/compat/status.json: an
//! operation marked `same` must pass every case it has; others are reported, not failed.
use libvips::VipsApp;
use serde_json::Value;
use swath as libvips;

use super::{cli, cli_ops, compare, oracle};

/// What happened to one case.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Pass,
    Mismatch(String),
    NotWired,
    Inexpressible(String),
}

/// The status.json entry of an `ops::` function.
pub fn status(function: &str) -> String {
    let path = format!(
        "{}/../../docs/compat/status.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let all: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("status.json")).expect("json");
    all["ops"][function]
        .as_str()
        .unwrap_or("absent in 0.1")
        .to_string()
}

/// Oracle cases whose difference is documented in docs/compat/status.json ("differs: ...").
/// Every other case of a wired function must pass.
pub const KNOWN: &[(&str, &str)] = &[
    (
        "thumbnail_50_height_50_crop_entropy",
        "entropy crop uses swath's own window heuristic",
    ),
    (
        "colourspace_srgb_to_lch",
        "lch hue differs by up to 0.06 degrees",
    ),
    ("colourspace_srgb_to_oklab", "no oklab target"),
    ("colourspace_srgb_to_cmyk", "no cmyk target"),
];

/// The `ops::` function a CLI command of the oracle is replayed with (the `_with_opts` form
/// when the command has options, as in `support::cli_ops`).
pub fn function_of(cmd: &cli::Command) -> String {
    let base = match cmd.op.as_str() {
        "crop" => "extract_area",
        "thumbnail" => "thumbnail_image",
        other => other,
    };
    let plain_only = matches!(
        base,
        "extract_area"
            | "flip"
            | "rot"
            | "invert"
            | "reduce"
            | "shrink"
            | "gravity"
            | "smartcrop"
            | "colourspace"
    );
    if cmd.flags.is_empty() || plain_only {
        base.to_string()
    } else {
        format!("{base}_with_opts")
    }
}

fn tolerance(op: &str) -> f64 {
    match op {
        "embed" | "gravity" | "flip" | "rot" | "extract_area" | "crop" | "smartcrop" | "invert"
        | "cast" | "linear" => 0.0,
        _ => 1.0,
    }
}

fn strip(want: &Value, drop_interpretation: bool) -> Value {
    let mut w = want.clone();
    if let (true, Some(m)) = (drop_interpretation, w.as_object_mut()) {
        m.remove("interpretation");
    }
    w
}

/// Runs one case.
pub fn run_case(app: &VipsApp, case: &oracle::Case) -> Outcome {
    let input = match oracle::input_image(&case.input) {
        Ok(i) => i,
        Err(why) => return Outcome::Inexpressible(why),
    };
    if let Some(Value::String(f)) = case.output.as_ref().and_then(|o| o.get("format")) {
        if matches!(f.as_str(), "char" | "short" | "int" | "uint") {
            return Outcome::Inexpressible(format!("output format {f} is not stored by swath"));
        }
    }
    // `new_from_memory` guesses the interpretation (ushort 1-band is grey16); when the oracle's
    // input says otherwise the expected interpretation cannot be compared.
    let guessed = oracle::interpretation_guess_differs(&case.input, &input);
    let cmd = cli::parse(&case.command);
    app.error_clear();
    let result = cli_ops::run(&cmd, &input);
    if super::not_wired(app) {
        return Outcome::NotWired;
    }
    match (result, &case.error, &case.output) {
        (Err(_), Some(text), _) => {
            let buf = app.error_buffer().unwrap_or("").to_string();
            if buf.contains(text.as_str()) {
                Outcome::Pass
            } else {
                Outcome::Mismatch(format!("buffer {buf:?}, expected {text:?}"))
            }
        }
        (Ok(_), Some(text), _) => Outcome::Mismatch(format!("succeeded, expected error {text:?}")),
        (Err(e), None, _) => {
            Outcome::Mismatch(format!("{e}: {}", app.error_buffer().unwrap_or("")))
        }
        (Ok(img), None, Some(want)) => {
            match compare::against(&img, &strip(want, guessed), tolerance(&cmd.op)) {
                Ok(()) => Outcome::Pass,
                Err(why) => Outcome::Mismatch(why),
            }
        }
        (Ok(_), None, None) => Outcome::Mismatch("case has neither output nor error".into()),
    }
}

/// Replays `file`; panics if a wired operation (`same` or `differs`) has a case that does not
/// pass and is not in [`KNOWN`].
pub fn replay(file: &str) {
    let _g = super::buffer_lock();
    let app = VipsApp::new("replay", false).expect("app");
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<String, [usize; 4]>::new();
    for case in oracle::load(file) {
        let function = function_of(&cli::parse(&case.command));
        let outcome = run_case(&app, &case);
        let slot = match &outcome {
            Outcome::Pass => 0,
            Outcome::Mismatch(_) => 1,
            Outcome::NotWired => 2,
            Outcome::Inexpressible(_) => 3,
        };
        counts.entry(function.clone()).or_default()[slot] += 1;
        let st = status(&function);
        let same = (st.starts_with("same") || st.starts_with("differs"))
            && !KNOWN.iter().any(|(n, _)| *n == case.name);
        match outcome {
            Outcome::Mismatch(why) if same => failures.push(format!("{}: {why}", case.name)),
            Outcome::NotWired if same => {
                failures.push(format!("{}: marked same but not wired", case.name))
            }
            Outcome::Mismatch(why) => println!("  (not yet same) {}: {why}", case.name),
            Outcome::Inexpressible(why) => println!("  inexpressible {}: {why}", case.name),
            _ => {}
        }
    }
    println!("{file}: function -> [pass, mismatch, not wired, inexpressible]");
    for (f, c) in &counts {
        println!("  {f:<16} {c:?}  status: {}", status(f));
    }
    app.error_clear();
    assert!(
        failures.is_empty(),
        "{} case(s) of `same` operations fail:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
