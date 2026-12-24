//! `VipsImage`: an immutable, cheaply cloned handle on a [`swath_core::Image`], or on a chain
//! of operations computed when read (`lazy`). Unlike the reference it is `Send + Sync`
//! (decision D4).
use std::sync::Arc;

use swath_core::image::{has_alpha, Metadata};
use swath_core::strip::RowSource;
use swath_core::{BandFormat as CoreFormat, Image, Interpretation as CoreInterp};
use swath_jpeg::dec::{Planar, PlanarRows};

use crate::convert::{format_from_core, interp_from_core};
use crate::ops::{BandFormat, Coding, Interpretation};
use crate::Result;

mod files;
mod lazy;
mod memory;

use lazy::{Lazy, Pix};

/// An image. Operations never change it; each returns a new one.
#[derive(Clone, Debug)]
pub struct VipsImage {
    inner: Pix,
    /// The header's scale field: a mask's divisor.
    scale: f64,
    /// The header's offset field: added after a mask's division.
    offset: f64,
}

/// An image with the reference's default header fields: scale 1, offset 0.
impl From<Image> for VipsImage {
    fn from(image: Image) -> Self {
        Self {
            inner: Pix::Ready(Arc::new(image)),
            scale: 1.0,
            offset: 0.0,
        }
    }
}

impl VipsImage {
    /// An image computed from `rows` when read, with the default header fields.
    pub(crate) fn lazy(rows: Arc<dyn RowSource>, interp: CoreInterp, meta: Metadata) -> Self {
        Self::lazy_from(Lazy::new(rows, interp, meta, None))
    }

    /// A decoded JPEG, its pixels computed on demand from its planes.
    pub(crate) fn decoded_jpeg(planar: Arc<Planar>) -> Self {
        let (interp, meta) = (planar.interpretation, planar.meta.clone());
        let rows = Arc::new(PlanarRows::new(Arc::clone(&planar)));
        Self::lazy_from(Lazy::new(rows, interp, meta, Some(planar)))
    }

    fn lazy_from(lazy: Lazy) -> Self {
        Self {
            inner: Pix::Lazy(Arc::new(lazy)),
            scale: 1.0,
            offset: 0.0,
        }
    }

    /// The decoded JPEG this image is, untouched by any operation.
    pub(crate) fn decoded(&self) -> Option<&Arc<Planar>> {
        match &self.inner {
            Pix::Lazy(l) => l.jpeg.as_ref(),
            Pix::Ready(_) => None,
        }
    }

    /// The pixels as rows for a fused operation (`None` unless uchar).
    pub(crate) fn rows(&self) -> Option<Arc<dyn RowSource>> {
        self.inner.rows()
    }

    /// The chain of a lazy image not computed yet.
    pub(crate) fn pending(&self) -> Option<&Arc<dyn RowSource>> {
        self.inner.pending()
    }

    /// The underlying native image (swath's own API, not in the reference). A lazy image is
    /// computed here, once.
    pub fn as_image(&self) -> &Image {
        self.inner.image()
    }

    /// The shared native image (swath's own API, not in the reference).
    pub fn to_arc(&self) -> Arc<Image> {
        Arc::clone(self.inner.image())
    }

    fn dims(&self) -> (u32, u32, u32) {
        match &self.inner {
            Pix::Ready(i) => (i.width(), i.height(), i.bands()),
            Pix::Lazy(l) => l.dims(),
        }
    }

    /// The metadata, whether or not the pixels are computed.
    pub(crate) fn meta(&self) -> &Metadata {
        match &self.inner {
            Pix::Ready(i) => &i.meta,
            Pix::Lazy(l) => &l.meta,
        }
    }

    /// The interpretation, whether or not the pixels are computed.
    pub(crate) fn interp(&self) -> CoreInterp {
        match &self.inner {
            Pix::Ready(i) => i.interpretation,
            Pix::Lazy(l) => l.interpretation,
        }
    }

    /// Width in pixels.
    pub fn get_width(&self) -> i32 {
        self.dims().0 as i32
    }

    /// Height in pixels.
    pub fn get_height(&self) -> i32 {
        self.dims().1 as i32
    }

    /// Samples per pixel.
    pub fn get_bands(&self) -> i32 {
        self.dims().2 as i32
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
        self.meta().xres
    }

    /// Vertical resolution in pixels per millimetre.
    pub fn get_yres(&self) -> f64 {
        self.meta().yres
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
        Ok(format_from_core(match &self.inner {
            Pix::Ready(i) => i.format(),
            Pix::Lazy(_) => CoreFormat::Uchar,
        }))
    }

    /// Same as [`VipsImage::get_format`]: the stored format is never ambiguous.
    pub fn guess_format(&self) -> Result<BandFormat> {
        self.get_format()
    }

    /// EXIF orientation 1..=8; 1 when the image has none.
    pub fn get_orientation(&self) -> i32 {
        self.meta().orientation.map_or(1, i32::from)
    }

    /// How the bands are to be understood.
    pub fn get_interpretation(&self) -> Result<Interpretation> {
        Ok(interp_from_core(self.interp()))
    }

    /// Same as [`VipsImage::get_interpretation`].
    pub fn guess_interpretation(&self) -> Result<Interpretation> {
        self.get_interpretation()
    }

    /// True when the last band is alpha (2 bands grey, 4 bands colour, 5 bands CMYK).
    pub fn image_hasalpha(&self) -> bool {
        has_alpha(self.interp(), self.dims().2)
    }
}
