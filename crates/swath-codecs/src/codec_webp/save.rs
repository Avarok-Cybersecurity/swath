//! WebP save (docs/spec/05-codecs.md "WebP save") with `image-webp`'s VP8L (lossless) and VP8
//! (lossy) encoders. The container is VP8X whenever metadata is written or lossy output has
//! alpha, as the reference library's is. Samples go to 8 bits by the rules in `samples.rs`;
//! grey input is written as grey, which WebP stores as RGB (it loads back as 3 bands).
use image_webp::{ColorType, EncoderParams, WebPEncoder};
use swath_core::{Error, Executor, Image};

use crate::exif::strip_exif_prefix;
use crate::options::WebpsaveOptions;
use crate::samples::to_u8;

/// Largest width or height a VP8 frame can hold (14 bits).
const MAX_SIDE: u32 = 16383;

fn fail(message: impl Into<String>) -> Error {
    Error::new("webpsave", message)
}

fn check(o: &WebpsaveOptions) -> Result<(), Error> {
    if o.q > 100 || o.alpha_q > 100 || o.effort > 6 || !(1..=10).contains(&o.passes) {
        return Err(fail(
            "Q and alpha_q must be in 0..=100, effort in 0..=6, passes in 1..=10",
        ));
    }
    let unsupported = [
        (o.near_lossless, "near_lossless"),
        (o.smart_subsample, "smart_subsample"),
        (o.smart_deblock, "smart_deblock"),
        (o.min_size, "min_size"),
        (o.mixed, "mixed"),
        (o.target_size != 0, "target_size"),
    ];
    match unsupported.iter().find(|(set, _)| *set) {
        Some((_, name)) => Err(fail(format!("{name} is not supported"))),
        None => Ok(()),
    }
}

fn colour(bands: u32) -> Result<ColorType, Error> {
    match bands {
        1 => Ok(ColorType::L8),
        2 => Ok(ColorType::La8),
        3 => Ok(ColorType::Rgb8),
        4 => Ok(ColorType::Rgba8),
        n => Err(fail(format!("{n}-band images cannot be saved as WebP"))),
    }
}

/// Encodes `image` (1 to 4 bands, any stored format) as a WebP file.
pub fn webp_save(
    image: &Image,
    o: &WebpsaveOptions,
    exec: &dyn Executor,
) -> Result<Vec<u8>, Error> {
    check(o)?;
    let colour = colour(image.bands())?;
    let (w, h) = (image.width(), image.height());
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(fail(format!(
            "image is {w}x{h}; WebP allows at most {MAX_SIDE} on each side"
        )));
    }
    let samples = to_u8(image, exec);
    let mut out = Vec::new();
    let mut enc = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_predictor_transform = true;
    params.use_lossy = !o.lossless;
    params.lossy_quality = o.q;
    enc.set_params(params);
    let meta = &image.meta;
    if let Some(icc) = o
        .profile
        .as_ref()
        .or(meta.icc.as_ref().filter(|_| o.keep.icc))
    {
        enc.set_icc_profile(icc.clone());
    }
    if let Some(exif) = meta.exif.as_ref().filter(|_| o.keep.exif) {
        enc.set_exif_metadata(strip_exif_prefix(exif).to_vec());
    }
    if let Some(xmp) = meta.xmp.as_ref().filter(|_| o.keep.xmp) {
        enc.set_xmp_metadata(xmp.clone());
    }
    enc.encode(&samples, w, h, colour)
        .map_err(|e| fail(e.to_string()))?;
    Ok(out)
}
