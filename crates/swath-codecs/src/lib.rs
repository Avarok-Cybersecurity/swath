//! PNG and WebP load/save and format sniffing for swath.
//!
//! Bytes in, bytes out: no file or network I/O. The codecs are the permissive pure-Rust crates
//! `png` and `image-webp`, used through their public APIs; PNG row filtering and DEFLATE are
//! done here, in parallel bands on a [`swath_core::Executor`]. Behaviour follows
//! docs/spec/05-codecs.md; departures are listed in each module and in COMPAT.
//!
//! Unlike the other pure crates this one needs `std`: both codec crates read through
//! `std::io` traits (here only over in-memory `Cursor`s).
#![forbid(unsafe_code)]

mod codec_png;
mod codec_webp;
pub mod exif;
pub mod inflate;
pub mod options;
mod samples;
pub mod sniff;

pub use codec_png::{png_load, png_save, PngLoaded};
pub use codec_webp::{webp_load, webp_save, WebpLoaded};
pub use options::{
    FailOn, Keep, PngBitDepth, PngFilter, PngloadOptions, PngsaveOptions, WebpPreset,
    WebploadOptions, WebpsaveOptions,
};
pub use sniff::{sniff, sniff_supported, Format};
