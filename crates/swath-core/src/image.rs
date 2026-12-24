//! The image model: interleaved, row-major pixels with a band format and an interpretation.
use alloc::vec::Vec;

use crate::Error;

/// Numeric type of one band of one pixel. Discriminants follow the reference enum
/// (docs/spec/01d-api-enums.md); swath stores `Uchar`, `Ushort`, `Float` and `Double`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandFormat {
    /// 8-bit unsigned.
    Uchar,
    /// 16-bit unsigned.
    Ushort,
    /// 32-bit float.
    Float,
    /// 64-bit float.
    Double,
}

/// How the bands are to be understood (docs/spec/01d-api-enums.md, `Interpretation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interpretation {
    /// No particular meaning.
    Multiband,
    /// Grey, 8-bit range (plus optional alpha).
    BW,
    /// CIE XYZ, float.
    Xyz,
    /// CIE L*a*b*, float.
    Lab,
    /// L*a*b* packed as signed short.
    Labs,
    /// CIE LCh, float.
    Lch,
    /// CMYK.
    Cmyk,
    /// Generic RGB.
    Rgb,
    /// sRGB, 8-bit range.
    Srgb,
    /// sRGB, 16-bit range.
    Rgb16,
    /// Grey, 16-bit range.
    Grey16,
    /// Linear-light scRGB, float.
    Scrgb,
    /// HSV.
    Hsv,
    /// A matrix (convolution masks).
    Matrix,
}

/// Pixel storage, one variant per stored band format.
#[derive(Clone, Debug, PartialEq)]
pub enum Pixels {
    /// 8-bit samples.
    U8(Vec<u8>),
    /// 16-bit samples.
    U16(Vec<u16>),
    /// 32-bit float samples.
    F32(Vec<f32>),
    /// 64-bit float samples.
    F64(Vec<f64>),
}

impl Pixels {
    /// Number of samples (width × height × bands).
    pub fn len(&self) -> usize {
        match self {
            Pixels::U8(v) => v.len(),
            Pixels::U16(v) => v.len(),
            Pixels::F32(v) => v.len(),
            Pixels::F64(v) => v.len(),
        }
    }

    /// True when there are no samples.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The band format these samples have.
    pub fn format(&self) -> BandFormat {
        match self {
            Pixels::U8(_) => BandFormat::Uchar,
            Pixels::U16(_) => BandFormat::Ushort,
            Pixels::F32(_) => BandFormat::Float,
            Pixels::F64(_) => BandFormat::Double,
        }
    }
}

/// Metadata carried alongside the pixels and kept by operations that do not change geometry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata {
    /// EXIF orientation 1..=8, or `None` when the source had none.
    pub orientation: Option<u8>,
    /// Embedded ICC profile bytes.
    pub icc: Option<Vec<u8>>,
    /// Raw EXIF block (TIFF header onwards).
    pub exif: Option<Vec<u8>>,
    /// Raw XMP packet.
    pub xmp: Option<Vec<u8>>,
    /// Horizontal resolution, pixels per millimetre.
    pub xres: f64,
    /// Vertical resolution, pixels per millimetre.
    pub yres: f64,
}

/// An image: `width × height` pixels of `bands` samples each, interleaved and row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    width: u32,
    height: u32,
    bands: u32,
    /// How the bands are to be understood.
    pub interpretation: Interpretation,
    pixels: Pixels,
    /// Metadata that travels with the image.
    pub meta: Metadata,
}

impl Image {
    /// Wraps `pixels`, checking that their count is `width × height × bands`.
    pub fn new(
        width: u32,
        height: u32,
        bands: u32,
        interpretation: Interpretation,
        pixels: Pixels,
    ) -> Result<Self, Error> {
        let expect = (width as u64) * (height as u64) * (bands as u64);
        if width == 0 || height == 0 || bands == 0 || pixels.len() as u64 != expect {
            return Err(Error::new("image", "bad dimensions"));
        }
        Ok(Self {
            width,
            height,
            bands,
            interpretation,
            pixels,
            meta: Metadata::default(),
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Samples per pixel.
    pub fn bands(&self) -> u32 {
        self.bands
    }

    /// Band format of the samples.
    pub fn format(&self) -> BandFormat {
        self.pixels.format()
    }

    /// The samples.
    pub fn pixels(&self) -> &Pixels {
        &self.pixels
    }

    /// Consumes the image and returns its samples.
    pub fn into_pixels(self) -> Pixels {
        self.pixels
    }

    /// Samples in one row.
    pub fn row_len(&self) -> usize {
        self.width as usize * self.bands as usize
    }

    /// True when the last band is alpha by the reference library's rule: 2 bands for grey
    /// interpretations, 4 for colour ones (`image_hasalpha`).
    pub fn has_alpha(&self) -> bool {
        has_alpha(self.interpretation, self.bands)
    }
}

/// [`Image::has_alpha`] for an image of `bands` bands understood as `interpretation`.
pub fn has_alpha(interpretation: Interpretation, bands: u32) -> bool {
    match interpretation {
        Interpretation::BW | Interpretation::Grey16 => bands == 2,
        Interpretation::Cmyk => bands == 5,
        _ => bands == 4,
    }
}
