//! swath through its `libvips`-crate-compatible API, called exactly as the libvips contender is.
use std::sync::OnceLock;

use swath::ops::{self, ConvOptions, Kernel, Precision, ReduceOptions};
use swath::{VipsApp, VipsImage};

use crate::workloads::{Input, Job, CROP, SHRINK};

/// The process's one library handle (also used by the stage breakdown).
pub fn app() -> &'static VipsApp {
    static APP: OnceLock<VipsApp> = OnceLock::new();
    APP.get_or_init(|| VipsApp::new("swath-bench", false).expect("swath init"))
}

fn mask() -> &'static VipsImage {
    static MASK_IMAGE: OnceLock<VipsImage> = OnceLock::new();
    MASK_IMAGE.get_or_init(|| VipsImage::new_from_file(&super::mask_file()).expect("load mask"))
}

/// Runs `job` with swath.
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
            let sharp = ops::conv_with_opts(&small, mask(), &conv).expect("conv");
            ops::jpegsave_buffer(&sharp).expect("save")
        }
    }
}
