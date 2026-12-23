//! libvips 8.19 through the `libvips` crate, called exactly as its documentation describes.
use std::sync::OnceLock;

use libvips::ops::{self, ConvOptions, Kernel, Precision, ReduceOptions};
use libvips::{VipsApp, VipsImage};

use crate::workloads::{Job, CROP, MASK, MASK_SCALE, SHRINK};

fn app() -> &'static VipsApp {
    static APP: OnceLock<VipsApp> = OnceLock::new();
    APP.get_or_init(|| VipsApp::new("swath-bench", false).expect("libvips init"))
}

fn mask_path() -> String {
    let rows: Vec<String> = MASK
        .chunks(3)
        .map(|r| r.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "))
        .collect();
    let text = format!("3 3 {MASK_SCALE} 0\n{}\n", rows.join("\n"));
    let path = std::env::temp_dir().join(format!("swath-bench-{}.con", std::process::id()));
    std::fs::write(&path, text).expect("write mask");
    path.to_string_lossy().into_owned()
}

thread_local! {
    // VipsImage is !Send, so the mask lives per thread; the benchmark is single-threaded.
    static MASK_IMAGE: VipsImage = VipsImage::new_from_file(&mask_path()).expect("load mask");
}

/// Runs `job` with libvips.
pub fn run(job: &Job, bytes: &[u8]) -> Vec<u8> {
    app();
    match *job {
        Job::Thumbnail { size } => {
            let t = ops::thumbnail_buffer(bytes, size as i32).expect("thumbnail");
            ops::jpegsave_buffer(&t).expect("save")
        }
        Job::Transcode => {
            let img = VipsImage::new_from_buffer(bytes, "").expect("load");
            ops::jpegsave_buffer(&img).expect("save")
        }
        Job::VipsBench => {
            let img = VipsImage::new_from_buffer(bytes, "").expect("load");
            let (w, h) = (img.get_width(), img.get_height());
            let c = CROP as i32;
            let cropped = ops::extract_area(&img, c, c, w - 2 * c, h - 2 * c).expect("crop");
            let reduce = ReduceOptions { kernel: Kernel::Linear, gap: 0.0 };
            let small = ops::reduce_with_opts(&cropped, SHRINK, SHRINK, &reduce).expect("reduce");
            let conv = ConvOptions { precision: Precision::Integer, ..ConvOptions::default() };
            let sharp = MASK_IMAGE.with(|m| ops::conv_with_opts(&small, m, &conv)).expect("conv");
            ops::jpegsave_buffer(&sharp).expect("save")
        }
    }
}
