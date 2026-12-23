//! `VipsImage` constructors and writers that go through a codec.
use super::VipsImage;
use crate::error::Error;
use crate::foreign::{self, Content, Failed};
use crate::Result;
use swath_core::Interpretation as CoreInterp;

const FROM_FILE: Error =
    Error::InitializationError("VipsImage:new_from_file - Could not initialise VipsImage");
const FROM_BUFFER: Error =
    Error::InitializationError("VipsImage:new_from_buffer - Could not initialise VipsImage");
const TO_FILE: Error =
    Error::IOError("VipsImage:image_write_to_file - Cannot write content to file");
const TO_BUFFER: Error =
    Error::IOError("VipsImage:image_write_to_buffer - Cannot write content to buffer");

impl VipsImage {
    /// Loads a JPEG, PNG or WebP file, or a matrix text file (`W H [scale [offset]]` then rows;
    /// a one-band double image with that scale and offset); the format is sniffed from the content. `filename` may
    /// end in loader options, e.g. `"photo.jpg[shrink=2,autorotate]"`.
    pub fn new_from_file(filename: &str) -> Result<VipsImage> {
        match foreign::open_any(filename).map_err(|Failed| FROM_FILE)? {
            Content::Image(open) => {
                let image = foreign::decode(open.format, &open.bytes, &open.load)
                    .map_err(|Failed| FROM_FILE)?;
                Ok(image.into())
            }
            Content::Matrix(m) => VipsImage::matrix(m.width, m.height, m.coeffs, CoreInterp::BW)
                .map(|img| img.with_scale_offset(m.scale, m.offset))
                .map_err(|Failed| FROM_FILE),
        }
    }

    /// Loads an image from encoded bytes; `option_str` holds loader options (`""`, `"shrink=2"`).
    pub fn new_from_buffer(buffer: &[u8], option_str: &str) -> Result<VipsImage> {
        let (format, load) =
            foreign::open_buffer(buffer, option_str).map_err(|Failed| FROM_BUFFER)?;
        let image = foreign::decode(format, buffer, &load).map_err(|Failed| FROM_BUFFER)?;
        Ok(image.into())
    }

    /// Saves to a file; the format comes from the suffix, which may carry saver options
    /// (`"out.jpg[Q=90,strip]"`).
    pub fn image_write_to_file(&self, filename: &str) -> Result<()> {
        let (path, save) = foreign::saver_for(filename, "_target").map_err(|Failed| TO_FILE)?;
        let bytes = foreign::encode(self.as_image(), &save).map_err(|Failed| TO_FILE)?;
        foreign::write(&path, &bytes).map_err(|Failed| TO_FILE)
    }

    /// Encodes to memory; `suffix` names the format and may carry options (`".jpg[Q=90]"`).
    /// The leading dot is required, as in the reference.
    pub fn image_write_to_buffer(&self, suffix: &str) -> Result<Vec<u8>> {
        let (_, save) = foreign::saver_for(suffix, "_buffer").map_err(|Failed| TO_BUFFER)?;
        foreign::encode(self.as_image(), &save).map_err(|Failed| TO_BUFFER)
    }
}
