//! Options of the loaders and savers. The `_Buffer` structs have the same fields as the file
//! ones. Saver `profile` defaults to `Some("sRGB")` (D3): `*_with_opts` saves embed an sRGB
//! profile, plain saves do not.
use crate::ops::{
    Access, FailOn, ForeignFlags, ForeignKeep, ForeignPngFilter, ForeignSubsample,
    ForeignWebpPreset,
};

fn srgb() -> Option<String> {
    Some(String::from("sRGB"))
}

options!(
    /// `jpegload_with_opts` / `jpegload_buffer_with_opts`.
    JpegloadOptions,
    JpegloadBufferOptions {
        /// Decode at 1/1, 1/2, 1/4 or 1/8 size.
        shrink: i32 = 1,
        /// Apply the EXIF orientation.
        autorotate: bool = false,
        /// Remove denial-of-service limits.
        unlimited: bool = false,
        /// Loader flags (output).
        flags: ForeignFlags = ForeignFlags::None,
        /// Force the image into memory.
        memory: bool = false,
        /// Access pattern.
        access: Access = Access::Random,
        /// Error level to fail on.
        fail_on: FailOn = FailOn::None,
        /// Do not use a cached result.
        revalidate: bool = false,
    }
);

options!(
    /// `pngload_with_opts` / `pngload_buffer_with_opts`.
    PngloadOptions,
    PngloadBufferOptions {
        /// Remove denial-of-service limits.
        unlimited: bool = false,
        /// Loader flags (output).
        flags: ForeignFlags = ForeignFlags::None,
        /// Force the image into memory.
        memory: bool = false,
        /// Access pattern.
        access: Access = Access::Random,
        /// Error level to fail on.
        fail_on: FailOn = FailOn::None,
        /// Do not use a cached result.
        revalidate: bool = false,
    }
);

options!(
    /// `webpload_with_opts` / `webpload_buffer_with_opts`.
    WebploadOptions,
    WebploadBufferOptions {
        /// First frame to load.
        page: i32 = 0,
        /// Number of frames (-1 = all).
        n: i32 = 1,
        /// Scale factor on load.
        scale: f64 = 1.0,
        /// Loader flags (output).
        flags: ForeignFlags = ForeignFlags::None,
        /// Force the image into memory.
        memory: bool = false,
        /// Access pattern.
        access: Access = Access::Random,
        /// Error level to fail on.
        fail_on: FailOn = FailOn::None,
        /// Do not use a cached result.
        revalidate: bool = false,
    }
);

options!(
    /// `jpegsave_with_opts` / `jpegsave_buffer_with_opts`.
    JpegsaveOptions, JpegsaveBufferOptions {
        /// Quality 1..=100.
        q: i32 = 75,
        /// Compute optimal Huffman tables.
        optimize_coding: bool = false,
        /// Write a progressive file.
        interlace: bool = false,
        /// Trellis quantisation (mozjpeg; ignored).
        trellis_quant: bool = false,
        /// Overshoot deringing (mozjpeg; ignored).
        overshoot_deringing: bool = false,
        /// Optimise progressive scans (mozjpeg; ignored).
        optimize_scans: bool = false,
        /// Quantisation table preset (mozjpeg; 0 = standard).
        quant_table: i32 = 0,
        /// Chroma subsampling.
        subsample_mode: ForeignSubsample = ForeignSubsample::Auto,
        /// Restart interval in MCUs (0 = none).
        restart_interval: i32 = 0,
        /// Metadata to keep.
        keep: ForeignKeep = ForeignKeep::All,
        /// Background for flattening alpha.
        background: Vec<f64> = Vec::new(),
        /// Page height for multi-page images.
        page_height: i32 = 0,
        /// ICC profile to embed.
        profile: Option<String> = srgb(),
    }
);

options!(
    /// `pngsave_with_opts` / `pngsave_buffer_with_opts`.
    PngsaveOptions, PngsaveBufferOptions {
        /// zlib level 0..=9.
        compression: i32 = 6,
        /// Adam7 interlacing.
        interlace: bool = false,
        /// Row filters.
        filter: ForeignPngFilter = ForeignPngFilter::None,
        /// Quantise to a palette.
        palette: bool = false,
        /// Palette quality.
        q: i32 = 100,
        /// Palette dithering.
        dither: f64 = 1.0,
        /// Bits per sample; the default 8 is passed through (16-bit images are written 8-bit).
        bitdepth: i32 = 8,
        /// Quantiser effort.
        effort: i32 = 7,
        /// Metadata to keep.
        keep: ForeignKeep = ForeignKeep::All,
        /// Background for flattening alpha.
        background: Vec<f64> = Vec::new(),
        /// Page height for multi-page images.
        page_height: i32 = 0,
        /// ICC profile to embed.
        profile: Option<String> = srgb(),
    }
);

options!(
    /// `webpsave_with_opts` / `webpsave_buffer_with_opts`.
    WebpsaveOptions, WebpsaveBufferOptions {
        /// Lossy quality 0..=100.
        q: i32 = 75,
        /// Lossless (VP8L).
        lossless: bool = false,
        /// Keep RGB under alpha 0.
        exact: bool = false,
        /// Encoder preset.
        preset: ForeignWebpPreset = ForeignWebpPreset::Default,
        /// Smart chroma subsampling.
        smart_subsample: bool = false,
        /// Near-lossless pre-quantisation by `q`.
        near_lossless: bool = false,
        /// Alpha plane quality.
        alpha_q: i32 = 100,
        /// Minimise animation size.
        min_size: bool = false,
        /// Minimum keyframe spacing.
        kmin: i32 = 2147483646,
        /// Maximum keyframe spacing.
        kmax: i32 = 2147483647,
        /// Encoder effort 0..=6.
        effort: i32 = 4,
        /// Target size in bytes (0 = off).
        target_size: i32 = 0,
        /// Mixed lossy/lossless animation.
        mixed: bool = false,
        /// Smart deblocking.
        smart_deblock: bool = false,
        /// Entropy passes.
        passes: i32 = 1,
        /// Metadata to keep.
        keep: ForeignKeep = ForeignKeep::All,
        /// Background for flattening alpha.
        background: Vec<f64> = Vec::new(),
        /// Page height for multi-page images.
        page_height: i32 = 0,
        /// ICC profile to embed.
        profile: Option<String> = srgb(),
    }
);
