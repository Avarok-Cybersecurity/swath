//! The stages of each workload, written once against the libvips crate API and compiled twice:
//! for swath (a drop-in for that API) and for libvips itself, so both run the same calls.

macro_rules! flow {
    ($module:ident, $lib:ident, $app:path) => {
        /// The stage breakdown on this library.
        pub mod $module {
            use $lib::ops::{
                self, BandFormat, ConvOptions, JpegloadBufferOptions, Kernel, Precision,
                ReduceOptions,
            };
            use $lib::VipsImage;

            use crate::stages::{load_shrink, Recorder};
            use crate::workloads::{Input, Job, CROP, SHRINK};

            /// Evaluates `img` into a fresh buffer and wraps that as a memory image.
            fn force(img: &VipsImage) -> VipsImage {
                let buf = img.image_write_to_memory();
                let (w, h, b) = (img.get_width(), img.get_height(), img.get_bands());
                VipsImage::new_from_memory_copy(&buf, w, h, b, BandFormat::Uchar)
                    .expect("memory image")
            }

            /// Evaluates `img`; returns the size of its pixels.
            fn pixels(img: VipsImage) -> usize {
                img.image_write_to_memory().len()
            }

            fn decode(bytes: &[u8]) -> VipsImage {
                VipsImage::new_from_buffer(bytes, "").expect("load")
            }

            fn shrunk(bytes: &[u8], shrink: i32) -> VipsImage {
                let opts = JpegloadBufferOptions {
                    shrink,
                    ..JpegloadBufferOptions::default()
                };
                ops::jpegload_buffer_with_opts(bytes, &opts).expect("shrink-on-load")
            }

            fn save(img: &VipsImage, input: Input) -> usize {
                match input {
                    Input::Jpeg => ops::jpegsave_buffer(img).expect("jpegsave").len(),
                    Input::Png => ops::pngsave_buffer(img).expect("pngsave").len(),
                }
            }

            /// Times every stage of `job` on `bytes` into `rec`.
            pub fn run(job: &Job, input: Input, bytes: &[u8], rec: &mut Recorder<'_>) {
                $app().cache_set_max(0);
                let full = force(&decode(bytes));
                rec.stage("materialise", || full.image_write_to_memory().len());
                rec.stage("decode", || pixels(decode(bytes)));
                match *job {
                    Job::Thumbnail { size } => {
                        let (w, h) = (full.get_width() as u32, full.get_height() as u32);
                        let shrink = load_shrink(w, h, size) as i32;
                        let src = if input == Input::Jpeg && shrink > 1 {
                            rec.stage("shrink-on-load", || pixels(shrunk(bytes, shrink)));
                            force(&shrunk(bytes, shrink))
                        } else {
                            full
                        };
                        let thumb = |s: &VipsImage| {
                            ops::thumbnail_image(s, size as i32).expect("thumbnail_image")
                        };
                        rec.stage("resample", || pixels(thumb(&src)));
                        let small = force(&thumb(&src));
                        rec.stage("encode", || save(&small, Input::Jpeg));
                    }
                    Job::VipsBench => {
                        let (w, h) = (full.get_width(), full.get_height());
                        let c = CROP as i32;
                        let crop = |s: &VipsImage| {
                            ops::extract_area(s, c, c, w - 2 * c, h - 2 * c).expect("crop")
                        };
                        rec.stage("crop", || pixels(crop(&full)));
                        let cropped = force(&crop(&full));
                        let opts = ReduceOptions {
                            kernel: Kernel::Linear,
                            gap: 0.0,
                        };
                        let reduce = |s: &VipsImage| {
                            ops::reduce_with_opts(s, SHRINK, SHRINK, &opts).expect("reduce")
                        };
                        rec.stage("resample", || pixels(reduce(&cropped)));
                        let small = force(&reduce(&cropped));
                        let mask = VipsImage::new_from_file(&crate::contenders::mask_file())
                            .expect("load mask");
                        let conv_opts = ConvOptions {
                            precision: Precision::Integer,
                            ..ConvOptions::default()
                        };
                        let conv = |s: &VipsImage| {
                            ops::conv_with_opts(s, &mask, &conv_opts).expect("conv")
                        };
                        rec.stage("sharpen", || pixels(conv(&small)));
                        let sharp = force(&conv(&small));
                        rec.stage("encode", || save(&sharp, Input::Jpeg));
                    }
                    Job::Transcode => rec.stage("encode", || save(&full, input)),
                }
            }
        }
    };
}

flow!(swath, swath, crate::contenders::swath_api::app);
flow!(libvips, libvips, crate::contenders::vips::app);
