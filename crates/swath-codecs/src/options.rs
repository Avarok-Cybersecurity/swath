//! Loader and saver options (docs/spec/01c-api-options.md, docs/spec/05-codecs.md).
//!
//! Every field is explicit and there is no `Default`: the facade owns the reference library's
//! defaults and passes them in (PCND).

/// Error level a loader fails on (`FailOn`). Ordered: a level fails on everything at or below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FailOn {
    /// Never fail on damaged image data; load what decodes and report a warning.
    None,
    /// Fail on truncated or undecodable image data.
    Truncated,
    /// Fail on any error, including checksum errors.
    Error,
    /// Fail on anything a warning would be raised for.
    Warning,
}

/// Which metadata blocks a saver writes (`ForeignKeep`, the subset PNG and WebP can carry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keep {
    /// Write `meta.exif` (PNG `eXIf`, WebP `EXIF`).
    pub exif: bool,
    /// Write `meta.xmp` (PNG `iTXt XML:com.adobe.xmp`, WebP `XMP `).
    pub xmp: bool,
    /// Write `meta.icc` (PNG `iCCP`, WebP `ICCP`).
    pub icc: bool,
}

/// PNG row filter choice (`ForeignPngFilter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngFilter {
    /// Filter type 0 on every row (the reference library's default).
    None,
    /// Filter type 1 (Sub) on every row.
    Sub,
    /// Filter type 2 (Up) on every row.
    Up,
    /// Filter type 3 (Average) on every row.
    Avg,
    /// Filter type 4 (Paeth) on every row.
    Paeth,
    /// Per row, the filter with the smallest sum of absolute signed residuals (PNG spec 12.8).
    All,
}

/// PNG bit depth to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngBitDepth {
    /// The reference library's rule when the option is absent: 16 for images tagged `rgb16`,
    /// and for `grey16` except ushort with 3 or 4 bands; else 8 (docs/spec/01c-api-options.md,
    /// PngsaveOptions; the full rule measured, `tests/differential.rs`).
    FromImage,
    /// An explicit depth: 1, 2, 4, 8 or 16.
    Bits(u8),
}

/// Options of the PNG loader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngloadOptions {
    /// Error level to fail on.
    pub fail_on: FailOn,
    /// Largest `width × height` accepted; checked before any pixel buffer is allocated.
    pub max_pixels: u64,
    /// Bytes the decoder may allocate for ancillary data (iCCP, text, eXIf) on top of the
    /// pixels. The facade maps `unlimited` onto this.
    pub max_metadata_bytes: usize,
}

/// Options of the PNG saver (`PngsaveOptions`).
#[derive(Clone, Debug, PartialEq)]
pub struct PngsaveOptions {
    /// zlib level 0..=9; 0 writes stored (uncompressed) deflate blocks.
    pub compression: u8,
    /// Adam7 interlacing.
    pub interlace: bool,
    /// Row filters.
    pub filter: PngFilter,
    /// Quantise to a palette. Not supported: `true` is an error (no permissive quantiser).
    pub palette: bool,
    /// Palette quality 0..=100 (range-checked; only meaningful with `palette`).
    pub q: u8,
    /// Palette dithering 0..=1 (range-checked; only meaningful with `palette`).
    pub dither: f64,
    /// Bit depth.
    pub bitdepth: PngBitDepth,
    /// Quantiser effort 1..=10 (range-checked; only meaningful with `palette`).
    pub effort: u8,
    /// Metadata to write.
    pub keep: Keep,
    /// ICC profile bytes to embed instead of `meta.icc`; written whatever `keep.icc` says.
    pub profile: Option<Vec<u8>>,
}

/// Options of the WebP loader. WebP has no checksums and a truncated stream never decodes, so
/// there is no `fail_on`: every decoding error fails (measured, see `tests/webp_load.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebploadOptions {
    /// First frame, 0..=100000. Ignored for still images, as the reference library does.
    pub page: u32,
    /// Number of frames, -1 (all) or 1..=100000. Ignored for still images.
    pub n: i32,
    /// Scale factor, (0, 1024]. The decoder has no scaled decode, so the image comes back at
    /// full size and [`crate::WebpLoaded::scaled_size`] says what to resize it to.
    pub scale: f64,
    /// Largest `width × height` accepted (both for the file and for the scaled size).
    pub max_pixels: u64,
}

/// WebP encoder preset (`ForeignWebpPreset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebpPreset {
    /// Default tuning.
    Default,
    /// Digital picture.
    Picture,
    /// Outdoor photograph.
    Photo,
    /// Hand or line drawing.
    Drawing,
    /// Small colourful image.
    Icon,
    /// Text-like.
    Text,
}

/// Options of the WebP saver (`WebpsaveOptions`).
///
/// The encoder has one speed/size trade-off, so the tuning knobs `effort`, `preset`, `alpha_q`
/// and `passes` are range-checked and have no further effect (COMPAT). Feature switches it
/// cannot honour (`near_lossless`, `smart_subsample`, `smart_deblock`, `min_size`, `mixed`,
/// `target_size`) are errors when set.
#[derive(Clone, Debug, PartialEq)]
pub struct WebpsaveOptions {
    /// Lossy quality 0..=100.
    pub q: u8,
    /// Lossless (VP8L) instead of lossy (VP8).
    pub lossless: bool,
    /// Near-lossless pre-quantisation. Not supported.
    pub near_lossless: bool,
    /// Keep RGB under alpha 0. Lossless output always keeps it.
    pub exact: bool,
    /// Encoder preset (no effect).
    pub preset: WebpPreset,
    /// Sharp YUV conversion. Not supported.
    pub smart_subsample: bool,
    /// Adaptive deblocking. Not supported.
    pub smart_deblock: bool,
    /// Alpha plane quality 0..=100 (no effect: alpha is always stored losslessly).
    pub alpha_q: u8,
    /// Minimise animation size. Not supported.
    pub min_size: bool,
    /// Mixed lossy/lossless animation. Not supported.
    pub mixed: bool,
    /// Effort 0..=6 (no effect).
    pub effort: u8,
    /// Target size in bytes; 0 = off. Non-zero is not supported.
    pub target_size: u32,
    /// Entropy passes 1..=10 (no effect).
    pub passes: u8,
    /// Metadata to write.
    pub keep: Keep,
    /// ICC profile bytes to embed instead of `meta.icc`; written whatever `keep.icc` says.
    pub profile: Option<Vec<u8>>,
}
