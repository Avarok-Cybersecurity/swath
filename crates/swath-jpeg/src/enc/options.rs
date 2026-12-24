//! Encoder input and options (docs/spec/01c-api-options.md `JpegsaveOptions`,
//! docs/spec/05-codecs.md "JPEG save"). Every field is explicit; there is no `Default`.
use alloc::format;

use swath_core::image::Metadata;
use swath_core::strip::RowSource;
use swath_core::Error;

/// How the samples of [`EncodeInput::pixels`] are to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputColour {
    /// One band, grey.
    Grey,
    /// Three bands, R G B (written as JFIF YCbCr).
    Rgb,
    /// Four bands, C M Y K. Not supported yet: encoding returns an error.
    Cmyk,
}

impl InputColour {
    /// Samples per pixel.
    pub fn bands(self) -> usize {
        match self {
            InputColour::Grey => 1,
            InputColour::Rgb => 3,
            InputColour::Cmyk => 4,
        }
    }
}

/// The image to encode: interleaved, row-major 8-bit samples plus metadata.
#[derive(Clone, Copy, Debug)]
pub struct EncodeInput<'a> {
    /// Width in pixels, 1..=65535.
    pub width: u32,
    /// Height in pixels, 1..=65535.
    pub height: u32,
    /// Band layout of `pixels`.
    pub colour: InputColour,
    /// `width × height × colour.bands()` samples.
    pub pixels: &'a [u8],
    /// Density (JFIF APP0), EXIF, XMP and ICC come from here.
    pub meta: &'a Metadata,
}

/// The image to encode as rows on demand (a fused pipeline's last stage), plus metadata.
#[derive(Clone, Copy, Debug)]
pub struct EncodeRows<'a> {
    /// Band layout of the rows; must match the source's bands.
    pub colour: InputColour,
    /// The rows; 1..=65535 pixels each way.
    pub source: &'a dyn RowSource,
    /// Density (JFIF APP0), EXIF, XMP and ICC come from here.
    pub meta: &'a Metadata,
}

/// Chroma subsampling choice (`ForeignSubsample`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subsample {
    /// 4:2:0 for quality below 90, 4:4:4 from 90 up (the reference library's measured rule).
    Auto,
    /// Always 4:2:0.
    On,
    /// Always 4:4:4.
    Off,
}

/// Which metadata blocks of [`EncodeInput::meta`] are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keep {
    /// Write `meta.exif` as APP1 `Exif`.
    pub exif: bool,
    /// Write `meta.xmp` as APP1 XMP.
    pub xmp: bool,
    /// Write `meta.icc` as APP2 `ICC_PROFILE` chunks.
    pub icc: bool,
}

/// Whether a JFIF APP0 segment is written. The reference library writes none (spec 05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jfif {
    /// No APP0.
    Omit,
    /// APP0 with dots-per-inch density from `meta.xres` / `meta.yres` (pixels per mm).
    FromMetadata,
}

/// Everything the encoder needs to know; mirrors `JpegsaveOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodeOptions {
    /// Quality 1..=100.
    pub quality: u32,
    /// Build optimal Huffman tables from the image (Annex K.2) instead of the Annex K tables.
    pub optimize_coding: bool,
    /// Progressive encoding. Not supported yet: `true` is an error.
    pub interlace: bool,
    /// mozjpeg trellis quantisation. Not supported: `true` is an error.
    pub trellis_quant: bool,
    /// mozjpeg overshoot deringing. Not supported: `true` is an error.
    pub overshoot_deringing: bool,
    /// mozjpeg scan optimisation. Not supported: `true` is an error.
    pub optimize_scans: bool,
    /// Quantisation table set 0..=8; only 0 (T.81 Annex K) is supported.
    pub quant_table: u32,
    /// Chroma subsampling.
    pub subsample: Subsample,
    /// MCUs per restart interval, 0 = no restart markers, at most 65535.
    pub restart_interval: u32,
    /// Metadata to write.
    pub keep: Keep,
    /// JFIF APP0 policy.
    pub jfif: Jfif,
}

/// Options after validation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plan {
    pub(crate) quality: u32,
    pub(crate) chroma_420: bool,
    pub(crate) restart: u16,
    pub(crate) optimize: bool,
}

fn unsupported(what: &str) -> Error {
    Error::new("jpegsave", format!("{what} is not supported"))
}

impl EncodeOptions {
    /// Checks every option and resolves the subsampling rule.
    pub(crate) fn plan(&self) -> Result<Plan, Error> {
        if !(1..=100).contains(&self.quality) {
            return Err(Error::new("jpegsave", "quality must be in 1..=100"));
        }
        if self.interlace {
            return Err(unsupported("interlace (progressive)"));
        }
        if self.trellis_quant {
            return Err(unsupported("trellis_quant"));
        }
        if self.overshoot_deringing {
            return Err(unsupported("overshoot_deringing"));
        }
        if self.optimize_scans {
            return Err(unsupported("optimize_scans"));
        }
        if self.quant_table > 8 {
            return Err(Error::new("jpegsave", "quant_table must be in 0..=8"));
        }
        if self.quant_table != 0 {
            return Err(unsupported(&format!("quant_table {}", self.quant_table)));
        }
        let restart = u16::try_from(self.restart_interval)
            .map_err(|_| Error::new("jpegsave", "restart_interval must be at most 65535"))?;
        let chroma_420 = match self.subsample {
            Subsample::Auto => self.quality < 90,
            Subsample::On => true,
            Subsample::Off => false,
        };
        Ok(Plan {
            quality: self.quality,
            chroma_420,
            restart,
            optimize: self.optimize_coding,
        })
    }
}

/// The checks every input passes: colour, then dimensions.
pub(crate) fn check_shape(colour: InputColour, width: u64, height: u64) -> Result<(), Error> {
    if colour == InputColour::Cmyk {
        return Err(unsupported("CMYK input"));
    }
    if width == 0 || height == 0 || width > 65535 || height > 65535 {
        return Err(Error::new(
            "jpegsave",
            "width and height must be in 1..=65535",
        ));
    }
    Ok(())
}

impl EncodeRows<'_> {
    /// Checks colour, dimensions and bands.
    pub(crate) fn check(&self) -> Result<(), Error> {
        let s = self.source;
        check_shape(self.colour, s.width() as u64, s.height() as u64)?;
        if s.bands() != self.colour.bands() {
            return Err(Error::new(
                "jpegsave",
                "pixel count does not match the dimensions",
            ));
        }
        Ok(())
    }
}

impl EncodeInput<'_> {
    /// Checks dimensions and sample count.
    pub(crate) fn check(&self) -> Result<(), Error> {
        check_shape(self.colour, self.width.into(), self.height.into())?;
        let expect = self.width as u64 * self.height as u64 * self.colour.bands() as u64;
        if self.pixels.len() as u64 != expect {
            return Err(Error::new(
                "jpegsave",
                "pixel count does not match the dimensions",
            ));
        }
        Ok(())
    }
}
