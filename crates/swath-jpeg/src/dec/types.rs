//! The decoder's public types. Every option is explicit: there is no `Default` for
//! [`DecodeOptions`] (the facade chooses libvips' defaults and passes them in).
use alloc::vec::Vec;

use super::colour::ColourModel;
use super::frame::Component;
use swath_core::image::{Interpretation, Metadata};

/// When damaged input is an error (libvips `FailOn`, docs/spec/01d-api-enums.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailOn {
    /// Never: decode what exists, fill the rest with grey (libvips' default).
    None,
    /// Fail when the data ends early.
    Truncated,
    /// Fail on truncation or undecodable data.
    Error,
    /// Fail on anything a warning would be printed for, extraneous bytes included.
    Warning,
}

/// How to decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeOptions {
    /// DCT-domain downscaling: 1, 2, 4 or 8. Output is `floor(W / d) × floor(H / d)`.
    pub scale_denom: u8,
    /// Largest `width × height` (of the full-size frame) the decoder will allocate for.
    pub pixel_limit: u64,
    /// Which problems are errors.
    pub fail_on: FailOn,
}

/// What [`super::read_header`] learns without decoding any scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// The frame components with their sampling factors.
    pub components: Vec<Component>,
    /// SOF2 (progressive) rather than sequential.
    pub progressive: bool,
    /// Restart interval in MCUs current at the first scan (0 = none).
    pub restart_interval: u16,
    /// How the components are stored.
    pub colour: ColourModel,
    /// The interpretation of the decoded output.
    pub interpretation: Interpretation,
    /// `jpeg-chroma-subsample`, e.g. `4:2:0`.
    pub chroma_subsample: &'static str,
    /// Metadata from the application segments before the first scan.
    pub meta: Metadata,
}

/// A decoded image: interleaved, row-major 8-bit samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    /// Width in pixels (after scaling).
    pub width: u32,
    /// Height in pixels (after scaling).
    pub height: u32,
    /// 1 (grey), 3 (RGB) or 4 (CMYK).
    pub bands: u32,
    /// `BW`, `Srgb` or `Cmyk`.
    pub interpretation: Interpretation,
    /// `width × height × bands` samples.
    pub pixels: Vec<u8>,
    /// Metadata from the application segments.
    pub meta: Metadata,
    /// The data ended early (or could not be decoded to the end); missing parts are grey.
    pub truncated: bool,
    /// Progressive (more than one scan per component), libvips `jpeg-multiscan`.
    pub progressive: bool,
    /// Scans whose entropy-coded data was decoded split across workers (restart intervals or
    /// speculative synchronisation); the others were decoded in one piece.
    pub parallel_scans: u32,
}
