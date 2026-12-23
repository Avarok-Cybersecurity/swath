//! Loading oracle cases and building their inputs through the public API.
use libvips::ops::BandFormat;
use libvips::VipsImage;
use serde_json::Value;
use swath as libvips;

/// One oracle case.
#[derive(Debug)]
pub struct Case {
    pub name: String,
    pub command: String,
    pub input: Value,
    pub output: Option<Value>,
    pub error: Option<String>,
}

/// Some files store nested values as Python literals in strings; this turns them back into JSON.
fn lit(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('{') || s.starts_with('[') => {
            let json = s
                .replace('\'', "\"")
                .replace("True", "true")
                .replace("False", "false");
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("bad literal {s}: {e}"))
        }
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), lit(v))).collect()),
        other => other.clone(),
    }
}

/// Reads `docs/spec/oracle/<file>`.
pub fn load(file: &str) -> Vec<Case> {
    let path = format!(
        "{}/../../docs/spec/oracle/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let all: Vec<Value> = serde_json::from_str(&text).expect("oracle json");
    all.iter()
        .map(|c| Case {
            name: c["name"].as_str().unwrap_or("").to_string(),
            command: c["command"].as_str().unwrap_or("").to_string(),
            input: lit(&c["input"]),
            output: c.get("output").map(lit),
            error: c.get("error").and_then(Value::as_str).map(str::to_string),
        })
        .collect()
}

/// Reads the raw JSON of an oracle file (for files that are not case lists of commands).
pub fn raw(file: &str) -> Value {
    let path = format!(
        "{}/../../docs/spec/oracle/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("oracle")).expect("json")
}

pub fn format_named(name: &str) -> BandFormat {
    match name {
        "uchar" => BandFormat::Uchar,
        "char" => BandFormat::Char,
        "ushort" => BandFormat::Ushort,
        "short" => BandFormat::Short,
        "uint" => BandFormat::Uint,
        "int" => BandFormat::Int,
        "float" => BandFormat::Float,
        "double" => BandFormat::Double,
        other => panic!("format {other}"),
    }
}

/// Samples in row-major interleaved order, as `f64`.
pub fn samples_hwc(array: &Value) -> (i32, i32, i32, Vec<f64>) {
    let rows = array.as_array().expect("rows");
    let cols = rows[0].as_array().expect("cols");
    let bands = cols[0].as_array().expect("bands").len();
    let flat: Vec<f64> = rows
        .iter()
        .flat_map(|r| r.as_array().unwrap().iter())
        .flat_map(|p| p.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()))
        .collect();
    (cols.len() as i32, rows.len() as i32, bands as i32, flat)
}

/// Native-endian bytes of `samples` in `format` (the layout `new_from_memory` takes).
pub fn bytes_of(samples: &[f64], format: BandFormat) -> Vec<u8> {
    match format {
        BandFormat::Uchar => samples.iter().map(|&v| v as u8).collect(),
        BandFormat::Char => samples.iter().map(|&v| v as i8 as u8).collect(),
        BandFormat::Ushort => samples
            .iter()
            .flat_map(|&v| (v as u16).to_ne_bytes())
            .collect(),
        BandFormat::Float => samples
            .iter()
            .flat_map(|&v| (v as f32).to_ne_bytes())
            .collect(),
        BandFormat::Double => samples.iter().flat_map(|&v| v.to_ne_bytes()).collect(),
        other => panic!("no fixture layout for {other:?}"),
    }
}

/// The two generators the oracle files use (docs/spec/oracle/index.json).
pub fn generate(formula: &str, width: i32, height: i32) -> Vec<f64> {
    let sine = formula.contains("sin(");
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            for k in 0..3 {
                let (xf, yf, kf) = (f64::from(x), f64::from(y), f64::from(k));
                out.push(if sine {
                    (128.0 + 100.0 * (xf / 7.0 + kf).sin() * (yf / 5.0).cos() + 0.5).floor()
                } else {
                    f64::from((7 * x + 13 * y + 50 * k).rem_euclid(256))
                });
            }
        }
    }
    out
}

/// Builds a case's input the way a crate user would: `VipsImage::new_from_memory`.
/// `Err` carries the reason a fixture cannot be expressed (formats swath does not store).
pub fn input_image(input: &Value) -> Result<VipsImage, String> {
    let format = format_named(input["format"].as_str().unwrap_or("uchar"));
    let (w, h, b, samples) = if let Some(formula) = input.get("generator").and_then(Value::as_str) {
        let (w, h) = (
            input["width"].as_i64().unwrap() as i32,
            input["height"].as_i64().unwrap() as i32,
        );
        (w, h, 3, generate(formula, w, h))
    } else {
        samples_hwc(&input["array_hwc"])
    };
    if !matches!(
        format,
        BandFormat::Uchar | BandFormat::Ushort | BandFormat::Float | BandFormat::Double
    ) {
        return Err(format!("input format {format:?} is not stored by swath"));
    }
    VipsImage::new_from_memory(&bytes_of(&samples, format), w, h, b, format)
        .map_err(|e| e.to_string())
}

/// True when `new_from_memory` gave `img` another interpretation than the oracle input names.
pub fn interpretation_guess_differs(input: &Value, img: &VipsImage) -> bool {
    let want = input
        .get("interpretation")
        .and_then(Value::as_str)
        .unwrap_or("srgb");
    let got = format!("{:?}", img.get_interpretation().unwrap()).to_ascii_lowercase();
    want.replace('-', "") != got
}
