//! Black-box runs of the reference CLI (`vips` on PATH), used as an oracle. Inputs go in as raw
//! samples (`vips rawload`), outputs come back with `vips rawsave` and `vipsheader`.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use swath_core::{Image, Pixels};

use super::{interp, nickname, pixels};

static RUN: AtomicUsize = AtomicUsize::new(0);

/// True when `vips` runs; prints a notice otherwise.
pub fn available() -> bool {
    let ok = Command::new("vips")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("notice: `vips` not on PATH, black-box checks skipped");
    }
    ok
}

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "vips-{}-{}",
        std::process::id(),
        RUN.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn raw(img: &Image) -> (Vec<u8>, &'static str) {
    match img.pixels() {
        Pixels::U8(v) => (v.clone(), "uchar"),
        Pixels::U16(v) => (v.iter().flat_map(|x| x.to_le_bytes()).collect(), "ushort"),
        Pixels::F32(v) => (v.iter().flat_map(|x| x.to_le_bytes()).collect(), "float"),
        Pixels::F64(v) => (v.iter().flat_map(|x| x.to_le_bytes()).collect(), "double"),
    }
}

/// Runs `vips <args…>` with `IN`/`OUT` replaced by the input and output `.v` files; extra files
/// (e.g. a mask) can be written into the returned directory first by `prepare`. Returns the
/// output image, or the reference's error text.
pub fn run(img: &Image, args: &[&str], prepare: impl FnOnce(&PathBuf)) -> Result<Image, String> {
    let d = dir();
    prepare(&d);
    let (bytes, fmt) = raw(img);
    std::fs::write(d.join("in.raw"), bytes).unwrap();
    let (inv, outv) = (d.join("in.v"), d.join("out.v"));
    let s = |p: &PathBuf| p.to_str().unwrap().to_string();
    let load = Command::new("vips")
        .args(["rawload", &s(&d.join("in.raw")), &s(&inv)])
        .args([
            img.width().to_string(),
            img.height().to_string(),
            img.bands().to_string(),
        ])
        .args([
            "--format",
            fmt,
            "--interpretation",
            nickname(img.interpretation),
        ])
        .status()
        .unwrap();
    assert!(load.success());
    let args: Vec<String> = args
        .iter()
        .map(|a| {
            a.replace("IN", &s(&inv))
                .replace("OUT", &s(&outv))
                .replace("DIR", &s(&d))
        })
        .collect();
    let r = Command::new("vips").args(&args).output().unwrap();
    if !r.status.success() {
        let _ = std::fs::remove_dir_all(&d);
        return Err(String::from_utf8_lossy(&r.stderr).trim().to_string());
    }
    let head = Command::new("vipsheader")
        .args(["-a", &s(&outv)])
        .output()
        .unwrap();
    let head = String::from_utf8_lossy(&head.stdout).to_string();
    let field = |k: &str| {
        head.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}: ")))
            .unwrap()
            .trim()
            .to_string()
    };
    let (w, h, b) = (
        field("width").parse().unwrap(),
        field("height").parse().unwrap(),
        field("bands").parse().unwrap(),
    );
    let (format, it) = (field("format"), field("interpretation"));
    assert!(Command::new("vips")
        .args(["rawsave", &s(&outv), &s(&d.join("out.raw"))])
        .status()
        .unwrap()
        .success());
    let bytes = std::fs::read(d.join("out.raw")).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    let v: Vec<f64> = match format.as_str() {
        "uchar" => bytes.iter().map(|&x| x as f64).collect(),
        "ushort" => bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]) as f64)
            .collect(),
        "float" => bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64)
            .collect(),
        "double" => bytes
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
            .collect(),
        "short" => bytes
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f64)
            .collect(),
        other => panic!("format {other}"),
    };
    let px = pixels(if format == "short" { "double" } else { &format }, &v).unwrap();
    Ok(Image::new(w, h, b, interp(&it), px).unwrap())
}
