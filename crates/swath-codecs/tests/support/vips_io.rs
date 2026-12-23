//! Exchanging pixels and headers with the `vips` oracle: `vips rawsave` (native-endian
//! samples) and `vipsheader -f field`.
use std::path::Path;

use swath_core::Pixels;

use super::run;

pub fn raw_of(path: &Path) -> Vec<u8> {
    let out = path.with_extension("raw");
    run(
        "vips",
        &["rawsave", path.to_str().unwrap(), out.to_str().unwrap()],
    );
    std::fs::read(out).unwrap()
}

pub fn bytes_of(p: &Pixels) -> Vec<u8> {
    match p {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
        _ => panic!("float"),
    }
}

pub fn field(path: &Path, name: &str) -> String {
    run("vipsheader", &["-f", name, path.to_str().unwrap()])
        .trim()
        .to_string()
}

pub fn write(dir: &Path, name: &str, data: &[u8]) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, data).unwrap();
    p
}
