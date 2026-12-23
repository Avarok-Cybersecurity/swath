//! `VipsImage`: an immutable, cheaply cloned handle on a [`swath_core::Image`].
//! Unlike the reference it is `Send + Sync` (decision D4).
use std::sync::Arc;

use swath_core::Image;

use crate::convert::{format_from_core, interp_from_core};
use crate::ops::{BandFormat, Coding, Interpretation};
use crate::Result;

mod files;
mod memory;

/// An image. Operations never change it; each returns a new one.
#[derive(Clone, Debug)]
pub struct VipsImage {
    inner: Arc<Image>,
    /// The header's scale field: a mask's divisor.
    scale: f64,
    /// The header's offset field: added after a mask's division.
    offset: f64,
}

/// An image with the reference's default header fields: scale 1, offset 0.
impl From<Image> for VipsImage {
    fn from(image: Image) -> Self {
        Self {
            inner: Arc::new(image),
            scale: 1.0,
            offset: 0.0,
        }
    }
}

impl VipsImage {
    /// The underlying native image (swath's own API, not in the reference).
    pub fn as_image(&self) -> &Image {
        &self.inner
    }

    /// The shared native image (swath's own API, not in the reference).
    pub fn to_arc(&self) -> Arc<Image> {
        Arc::clone(&self.inner)
    }

    /// Width in pixels.
    pub fn get_width(&self) -> i32 {
        self.inner.width() as i32
    }

    /// Height in pixels.
    pub fn get_height(&self) -> i32 {
        self.inner.height() as i32
    }

    /// Samples per pixel.
    pub fn get_bands(&self) -> i32 {
        self.inner.bands() as i32
    }

    /// Always 0: swath images have no origin offset.
    pub fn get_xoffset(&self) -> i32 {
        0
    }

    /// Always 0: swath images have no origin offset.
    pub fn get_yoffset(&self) -> i32 {
        0
    }

    /// The header's scale field: a matrix file's divisor, otherwise 1.0.
    pub fn get_scale(&self) -> f64 {
        self.scale
    }

    /// The header's offset field: a matrix file's offset, otherwise 0.0.
    pub fn get_offset(&self) -> f64 {
        self.offset
    }

    /// The same image with other header scale and offset fields.
    pub(crate) fn with_scale_offset(mut self, scale: f64, offset: f64) -> Self {
        (self.scale, self.offset) = (scale, offset);
        self
    }

    /// Horizontal resolution in pixels per millimetre.
    pub fn get_xres(&self) -> f64 {
        self.inner.meta.xres
    }

    /// Vertical resolution in pixels per millimetre.
    pub fn get_yres(&self) -> f64 {
        self.inner.meta.yres
    }

    /// The image height: swath images have one page.
    pub fn get_page_height(&self) -> i32 {
        self.get_height()
    }

    /// Always 1: swath images have one page.
    pub fn get_n_pages(&self) -> i32 {
        1
    }

    /// Always [`Coding::None`].
    pub fn get_coding(&self) -> Result<Coding> {
        Ok(Coding::None)
    }

    /// Band format of the samples.
    pub fn get_format(&self) -> Result<BandFormat> {
        Ok(format_from_core(self.inner.format()))
    }

    /// Same as [`VipsImage::get_format`]: the stored format is never ambiguous.
    pub fn guess_format(&self) -> Result<BandFormat> {
        self.get_format()
    }

    /// EXIF orientation 1..=8; 1 when the image has none.
    pub fn get_orientation(&self) -> i32 {
        self.inner.meta.orientation.map_or(1, i32::from)
    }

    /// How the bands are to be understood.
    pub fn get_interpretation(&self) -> Result<Interpretation> {
        Ok(interp_from_core(self.inner.interpretation))
    }

    /// Same as [`VipsImage::get_interpretation`].
    pub fn guess_interpretation(&self) -> Result<Interpretation> {
        self.get_interpretation()
    }

    /// True when the last band is alpha (2 bands grey, 4 bands colour, 5 bands CMYK).
    pub fn image_hasalpha(&self) -> bool {
        self.inner.has_alpha()
    }
}
