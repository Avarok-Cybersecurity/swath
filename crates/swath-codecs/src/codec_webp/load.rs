//! WebP load (docs/spec/05-codecs.md "WebP load").
//!
//! Lossy and lossless both load as uchar sRGB, 3 bands, or 4 with alpha. Measured rules: there
//! is no `fail_on` grading (a truncated file never loads, a corrupted one that still decodes
//! always does); `page` and `n` are ignored for still images; resolution is 1 px/mm unless EXIF
//! says otherwise.
use std::io::Cursor;

use image_webp::WebPDecoder;
use swath_core::image::Metadata;
use swath_core::{Error, Image, Interpretation, Pixels};

use crate::exif;
use crate::options::WebploadOptions;

/// Resolution of a WebP without EXIF resolution (measured).
const DEFAULT_PER_MM: f64 = 1.0;

/// A decoded WebP.
#[derive(Clone, Debug, PartialEq)]
pub struct WebpLoaded {
    /// The pixels (first frame when animated) and metadata, at full size.
    pub image: Image,
    /// When `scale` is not 1: the size the reference library would have decoded to
    /// (`rint(width × scale)` × `rint(height × scale)`, ties to even). The caller resizes.
    pub scaled_size: Option<(u32, u32)>,
    /// Number of frames in the file (1 for a still image).
    pub frames: u32,
}

fn fail(message: impl Into<String>) -> Error {
    Error::new("webpload", message)
}

fn check(o: &WebploadOptions) -> Result<(), Error> {
    if !(o.scale > 0.0 && o.scale <= 1024.0) {
        return Err(fail("scale must be in (0, 1024]"));
    }
    if o.page > 100_000 || !(o.n == -1 || (1..=100_000).contains(&o.n)) {
        return Err(fail("page must be in 0..=100000 and n -1 or 1..=100000"));
    }
    Ok(())
}

fn scaled(w: u32, h: u32, o: &WebploadOptions) -> Result<Option<(u32, u32)>, Error> {
    if o.scale == 1.0 {
        return Ok(None);
    }
    let sw = (f64::from(w) * o.scale).round_ties_even();
    let sh = (f64::from(h) * o.scale).round_ties_even();
    if sw < 1.0 || sh < 1.0 || sw * sh > o.max_pixels as f64 {
        return Err(Error::new("webp", "bad image dimensions"));
    }
    Ok(Some((sw as u32, sh as u32)))
}

fn metadata(dec: &mut WebPDecoder<Cursor<&[u8]>>) -> Result<Metadata, Error> {
    let e = |e: image_webp::DecodingError| fail(e.to_string());
    let exif_block = dec
        .exif_metadata()
        .map_err(e)?
        .map(|b| exif::strip_exif_prefix(&b).to_vec());
    let fields = exif_block.as_deref().map(exif::parse);
    let (xres, yres) = fields
        .and_then(|f| f.resolution)
        .unwrap_or((DEFAULT_PER_MM, DEFAULT_PER_MM));
    Ok(Metadata {
        orientation: fields.and_then(|f| f.orientation),
        icc: dec.icc_profile().map_err(e)?,
        exif: exif_block,
        xmp: dec.xmp_metadata().map_err(e)?,
        xres,
        yres,
    })
}

/// Decodes a WebP file held in memory.
pub fn webp_load(data: &[u8], o: &WebploadOptions) -> Result<WebpLoaded, Error> {
    check(o)?;
    let mut dec = WebPDecoder::new(Cursor::new(data)).map_err(|e| fail(e.to_string()))?;
    dec.set_memory_limit(data.len());
    let (w, h) = dec.dimensions();
    if u64::from(w) * u64::from(h) > o.max_pixels {
        return Err(fail(format!(
            "image is {w}x{h}, more than {} pixels",
            o.max_pixels
        )));
    }
    let frames = if dec.is_animated() {
        dec.num_frames()
    } else {
        1
    };
    if dec.is_animated() && (o.page != 0 || o.n != 1) {
        return Err(fail(
            "only the first frame of an animated WebP can be loaded",
        ));
    }
    let scaled_size = scaled(w, h, o)?;
    let meta = metadata(&mut dec)?;
    let size = dec
        .output_buffer_size()
        .ok_or_else(|| fail("image too large"))?;
    let mut buf = vec![0u8; size];
    dec.read_image(&mut buf).map_err(|e| fail(e.to_string()))?;
    let bands = if dec.has_alpha() { 4 } else { 3 };
    let mut image = Image::new(w, h, bands, Interpretation::Srgb, Pixels::U8(buf))?;
    image.meta = meta;
    Ok(WebpLoaded {
        image,
        scaled_size,
        frames,
    })
}
