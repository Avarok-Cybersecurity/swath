//! The pure-Rust alternatives: the `image` crate alone, and `fast_image_resize` with `image`'s
//! codecs. Both decode with `image`'s JPEG decoder and encode with its JPEG encoder.
use std::io::Cursor;

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::{self, FilterType as ImageFilter};
use image::{DynamicImage, RgbImage};

use crate::workloads::{Input, Job, CROP, MASK, QUALITY, SHRINK};

fn decode(bytes: &[u8]) -> RgbImage {
    image::load_from_memory(bytes).expect("decode").to_rgb8()
}

fn encode(img: &RgbImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, QUALITY).encode_image(img).expect("encode");
    out.into_inner()
}

/// `image`'s PNG encoder at its defaults (the transcode output for PNG input).
fn encode_png(img: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    img.write_with_encoder(PngEncoder::new(&mut out)).expect("encode png");
    out
}

fn transcode(input: Input, img: &RgbImage) -> Vec<u8> {
    match input {
        Input::Jpeg => encode(img),
        Input::Png => encode_png(img),
    }
}

fn fit(w: u32, h: u32, size: u32) -> (u32, u32) {
    let f = (w as f64 / size as f64).max(h as f64 / size as f64);
    (((w as f64 / f).round() as u32).max(1), ((h as f64 / f).round() as u32).max(1))
}

fn sharpen(img: &RgbImage) -> RgbImage {
    let kernel: Vec<f32> = MASK.iter().map(|&v| v as f32).collect();
    imageops::filter3x3(img, &kernel)
}

fn shrunk(w: u32, h: u32) -> (u32, u32) {
    ((w as f64 / SHRINK).round() as u32, (h as f64 / SHRINK).round() as u32)
}

/// `image` 0.25 alone: `resize` with Lanczos3 for thumbnails (its `thumbnail` is a box filter of
/// lower quality, so the like-for-like kernel is used), Triangle for the 10% shrink.
pub fn run_image(job: &Job, input: Input, bytes: &[u8]) -> Vec<u8> {
    let img = decode(bytes);
    match *job {
        Job::Thumbnail { size } => {
            let (w, h) = fit(img.width(), img.height(), size);
            encode(&imageops::resize(&img, w, h, ImageFilter::Lanczos3))
        }
        Job::Transcode => transcode(input, &img),
        Job::VipsBench => {
            let (w, h) = (img.width() - 2 * CROP, img.height() - 2 * CROP);
            let cropped = imageops::crop_imm(&img, CROP, CROP, w, h).to_image();
            let (sw, sh) = shrunk(w, h);
            encode(&sharpen(&imageops::resize(&cropped, sw, sh, ImageFilter::Triangle)))
        }
    }
}

fn fir_resize(img: RgbImage, w: u32, h: u32, alg: ResizeAlg, crop: Option<u32>) -> RgbImage {
    let src = DynamicImage::ImageRgb8(img);
    let mut dst = FirImage::new(w, h, fast_image_resize::PixelType::U8x3);
    let mut opts = ResizeOptions::new().resize_alg(alg);
    if let Some(c) = crop {
        let (cw, ch) = (src.width() - 2 * c, src.height() - 2 * c);
        opts = opts.crop(c as f64, c as f64, cw as f64, ch as f64);
    }
    Resizer::new().resize(&src, &mut dst, &opts).expect("resize");
    RgbImage::from_raw(w, h, dst.into_vec()).expect("buffer size")
}

/// `fast_image_resize` 6.2 (with its rayon feature) for resampling, `image` for codecs and the
/// 3×3 convolution.
pub fn run_fir(job: &Job, input: Input, bytes: &[u8]) -> Vec<u8> {
    let img = decode(bytes);
    match *job {
        Job::Thumbnail { size } => {
            let (w, h) = fit(img.width(), img.height(), size);
            let lanczos = ResizeAlg::Convolution(FilterType::Lanczos3);
            encode(&fir_resize(img, w, h, lanczos, None))
        }
        Job::Transcode => transcode(input, &img),
        Job::VipsBench => {
            let (sw, sh) = shrunk(img.width() - 2 * CROP, img.height() - 2 * CROP);
            let bilinear = ResizeAlg::Convolution(FilterType::Bilinear);
            encode(&sharpen(&fir_resize(img, sw, sh, bilinear, Some(CROP))))
        }
    }
}
