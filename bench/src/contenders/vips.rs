//! libvips 8.19 through the `libvips` crate, called exactly as its documentation describes.
use std::sync::OnceLock;

use libvips::ops::{self, ConvOptions, Kernel, Precision, ReduceOptions};
use libvips::{VipsApp, VipsImage};

use crate::workloads::{Input, Job, CROP, SHRINK};

/// The process's one library handle (also used by the stage breakdown).
pub fn app() -> &'static VipsApp {
    static APP: OnceLock<VipsApp> = OnceLock::new();
    APP.get_or_init(|| VipsApp::new("swath-bench", false).expect("libvips init"))
}

thread_local! {
    // VipsImage is !Send, so the mask lives per thread; the benchmark is single-threaded.
    static MASK_IMAGE: VipsImage = VipsImage::new_from_file(&super::mask_file()).expect("load mask");
}

/// Runs `job` with libvips.
pub fn run(job: &Job, input: Input, bytes: &[u8]) -> Vec<u8> {
    app();
    match *job {
        Job::Thumbnail { size } => {
            let t = ops::thumbnail_buffer(bytes, size as i32).expect("thumbnail");
            ops::jpegsave_buffer(&t).expect("save")
        }
        Job::Transcode => {
            let img = VipsImage::new_from_buffer(bytes, "").expect("load");
            match input {
                Input::Jpeg => ops::jpegsave_buffer(&img).expect("save"),
                Input::Png => ops::pngsave_buffer(&img).expect("save"),
            }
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
