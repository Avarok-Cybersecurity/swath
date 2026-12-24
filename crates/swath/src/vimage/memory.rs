//! Images from and to raw memory, and matrix images.
use swath_core::{BandFormat as CoreFormat, Image, Interpretation as CoreInterp, Pixels};

use super::VipsImage;
use crate::convert::{format_to_core, guess_interpretation, sample_size};
use crate::error::Error;
use crate::foreign::Failed;
use crate::ops::BandFormat;
use crate::{errbuf, Result};

const MEMORY_ERR: Error =
    Error::InitializationError("VipsImage:new_from_memory - Could not initialise VipsImage");
const MATRIX_ERR: Error = Error::InitializationError(
    "VipsImage:image_new_matrix_from_array - Could not initialise VipsImage",
);

/// Decodes native-endian samples of `format`.
fn pixels_from_bytes(bytes: &[u8], format: CoreFormat) -> Pixels {
    match format {
        CoreFormat::Uchar => Pixels::U8(bytes.to_vec()),
        CoreFormat::Ushort => Pixels::U16(
            bytes
                .chunks_exact(2)
                .map(|c| u16::from_ne_bytes([c[0], c[1]]))
                .collect(),
        ),
        CoreFormat::Float => Pixels::F32(
            bytes
                .chunks_exact(4)
                .map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
        ),
        CoreFormat::Double => Pixels::F64(
            bytes
                .chunks_exact(8)
                .map(|c| f64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
                .collect(),
        ),
    }
}

/// Native-endian bytes of the samples.
fn pixels_to_bytes(pixels: &Pixels) -> Vec<u8> {
    match pixels {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
        Pixels::F32(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
        Pixels::F64(v) => v.iter().flat_map(|s| s.to_ne_bytes()).collect(),
    }
}

/// A fresh image with the reference's default header: 1 pixel per millimetre, no orientation.
pub(crate) fn fresh(
    width: u32,
    height: u32,
    bands: u32,
    interpretation: CoreInterp,
    pixels: Pixels,
) -> std::result::Result<Image, swath_core::Error> {
    let mut image = Image::new(width, height, bands, interpretation, pixels)?;
    image.meta.xres = 1.0;
    image.meta.yres = 1.0;
    Ok(image)
}

impl VipsImage {
    /// Wraps `width × height × bands` samples of `format`, native-endian, row-major and
    /// interleaved. The interpretation is guessed as the reference does (3-band uchar → sRGB).
    pub fn new_from_memory(
        buffer: &[u8],
        width: i32,
        height: i32,
        bands: i32,
        format: BandFormat,
    ) -> Result<VipsImage> {
        let Some(core) = format_to_core(format) else {
            errbuf::push(
                "VipsImage",
                &format!("format {format:?} is not supported by swath"),
            );
            return Err(MEMORY_ERR);
        };
        if width < 1 || height < 1 || bands < 1 {
            errbuf::push("VipsImage", "width, height and bands must be at least 1");
            return Err(MEMORY_ERR);
        }
        let (w, h, b) = (width as u32, height as u32, bands as u32);
        let need = u64::from(w) * u64::from(h) * u64::from(b) * sample_size(core) as u64;
        if buffer.len() as u64 != need {
            let msg = format!("buffer has {} bytes, the image needs {need}", buffer.len());
            errbuf::push("VipsImage", &msg);
            return Err(MEMORY_ERR);
        }
        let pixels = pixels_from_bytes(buffer, core);
        match fresh(w, h, b, guess_interpretation(b, core), pixels) {
            Ok(image) => Ok(image.into()),
            Err(e) => {
                errbuf::push_core(&e);
                Err(MEMORY_ERR)
            }
        }
    }

    /// The same as [`VipsImage::new_from_memory`]: swath always copies the buffer.
    pub fn new_from_memory_copy(
        buffer: &[u8],
        width: i32,
        height: i32,
        bands: i32,
        format: BandFormat,
    ) -> Result<VipsImage> {
        Self::new_from_memory(buffer, width, height, bands, format)
    }

    /// A one-band double matrix image (a convolution mask) with scale 1 and offset 0, `array`
    /// in row-major order.
    pub fn image_new_matrix_from_array(
        width: i32,
        height: i32,
        array: &[f64],
    ) -> Result<VipsImage> {
        if width < 1 || height < 1 || array.len() as u64 != width as u64 * height as u64 {
            errbuf::push("VipsImage", "bad array length");
            return Err(MATRIX_ERR);
        }
        Self::matrix(
            width as u32,
            height as u32,
            array.to_vec(),
            CoreInterp::Matrix,
        )
        .map_err(|Failed| MATRIX_ERR)
    }

    /// A one-band double image of `coeffs`, scale 1 and offset 0.
    pub(crate) fn matrix(
        width: u32,
        height: u32,
        coeffs: Vec<f64>,
        interpretation: CoreInterp,
    ) -> std::result::Result<VipsImage, Failed> {
        fresh(width, height, 1, interpretation, Pixels::F64(coeffs))
            .map(VipsImage::from)
            .map_err(|e| {
                errbuf::push_core(&e);
                Failed
            })
    }

    /// A `width × height` matrix image of zeros.
    pub fn image_new_matrix(width: i32, height: i32) -> Result<VipsImage> {
        let n = (width.max(0) as usize).saturating_mul(height.max(0) as usize);
        Self::image_new_matrix_from_array(width, height, &vec![0.0; n])
    }

    /// The raw samples, native-endian, row-major, interleaved.
    pub fn image_write_to_memory(&self) -> Vec<u8> {
        match &self.inner {
            super::Pix::Ready(image) => pixels_to_bytes(image.pixels()),
            super::Pix::Lazy(lazy) => lazy.bytes(),
        }
    }
}
