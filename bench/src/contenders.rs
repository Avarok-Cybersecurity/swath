//! Each contender turns input bytes into output bytes for a [`Job`].
mod imagers;
mod vips;

use crate::workloads::Job;

/// A contender's entry point.
pub type Run = fn(&Job, &[u8]) -> Vec<u8>;

/// Looks a contender up by its command-line name.
pub fn pick(name: &str) -> Option<Run> {
    match name {
        "libvips" => Some(vips::run),
        "image" => Some(imagers::run_image),
        "fast_image_resize" => Some(imagers::run_fir),
        _ => None,
    }
}
