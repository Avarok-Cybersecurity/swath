//! Each contender turns input bytes into output bytes for a [`Job`].
mod imagers;
pub mod swath_api;
pub mod vips;

use crate::workloads::{Input, Job, MASK, MASK_SCALE};

/// A contender's entry point.
pub type Run = fn(&Job, Input, &[u8]) -> Vec<u8>;

/// Looks a contender up by its command-line name.
pub fn pick(name: &str) -> Option<Run> {
    match name {
        "swath" => Some(swath_api::run),
        "libvips" => Some(vips::run),
        "image" => Some(imagers::run_image),
        "fast_image_resize" => Some(imagers::run_fir),
        _ => None,
    }
}

/// Writes the vips-bench 3×3 mask in the matrix text format both libraries load, once per
/// process, and returns its path.
pub fn mask_file() -> String {
    let rows: Vec<String> = MASK
        .chunks(3)
        .map(|r| r.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "))
        .collect();
    let text = format!("3 3 {MASK_SCALE} 0\n{}\n", rows.join("\n"));
    let path = std::env::temp_dir().join(format!("swath-bench-{}.con", std::process::id()));
    std::fs::write(&path, text).expect("write mask");
    path.to_string_lossy().into_owned()
}
