//! jpegsave, pngsave, webpsave and their buffer forms. Plain saves embed no ICC profile and
//! write PNG at the image's depth; `_with_opts` saves pass every field, so their defaults embed
//! sRGB (D3) and write 8-bit PNG (docs/spec/01c).
use super::check::or;
use super::{
    JpegsaveBufferOptions, JpegsaveOptions, PngsaveBufferOptions, PngsaveOptions,
    WebpsaveBufferOptions, WebpsaveOptions,
};
use crate::error::Error;
use crate::foreign::{self, Format, Save};
use crate::{Result, VipsImage};

fn to_file(inp: &VipsImage, filename: &str, save: &Save, err: Error) -> Result<()> {
    let bytes = foreign::encode(inp.as_image(), save).map_err(or(err))?;
    foreign::write(filename, &bytes).map_err(or(err))
}

fn to_buffer(inp: &VipsImage, save: &Save, err: Error) -> Result<Vec<u8>> {
    foreign::encode(inp.as_image(), save).map_err(or(err))
}

fn png(opts: PngsaveOptions) -> Save {
    Save::Png {
        opts,
        bitdepth_given: true,
    }
}

/// Saves as JPEG (Q 75, no ICC profile).
pub fn jpegsave(inp: &VipsImage, filename: &str) -> Result<()> {
    to_file(
        inp,
        filename,
        &Save::plain(Format::Jpeg),
        Error::JpegsaveError,
    )
}

/// Saves as JPEG with options.
pub fn jpegsave_with_opts(
    inp: &VipsImage,
    filename: &str,
    jpegsave_options: &JpegsaveOptions,
) -> Result<()> {
    to_file(
        inp,
        filename,
        &Save::Jpeg(jpegsave_options.clone()),
        Error::JpegsaveError,
    )
}

/// Encodes as JPEG.
pub fn jpegsave_buffer(inp: &VipsImage) -> Result<Vec<u8>> {
    to_buffer(inp, &Save::plain(Format::Jpeg), Error::JpegsaveBufferError)
}

/// Encodes as JPEG with options.
pub fn jpegsave_buffer_with_opts(
    inp: &VipsImage,
    jpegsave_buffer_options: &JpegsaveBufferOptions,
) -> Result<Vec<u8>> {
    let save = Save::Jpeg(JpegsaveOptions::from(jpegsave_buffer_options));
    to_buffer(inp, &save, Error::JpegsaveBufferError)
}

/// Saves as PNG at the image's bit depth.
pub fn pngsave(inp: &VipsImage, filename: &str) -> Result<()> {
    to_file(
        inp,
        filename,
        &Save::plain(Format::Png),
        Error::PngsaveError,
    )
}

/// Saves as PNG with options (`bitdepth` is used as given).
pub fn pngsave_with_opts(
    inp: &VipsImage,
    filename: &str,
    pngsave_options: &PngsaveOptions,
) -> Result<()> {
    to_file(
        inp,
        filename,
        &png(pngsave_options.clone()),
        Error::PngsaveError,
    )
}

/// Encodes as PNG.
pub fn pngsave_buffer(inp: &VipsImage) -> Result<Vec<u8>> {
    to_buffer(inp, &Save::plain(Format::Png), Error::PngsaveBufferError)
}

/// Encodes as PNG with options.
pub fn pngsave_buffer_with_opts(
    inp: &VipsImage,
    pngsave_buffer_options: &PngsaveBufferOptions,
) -> Result<Vec<u8>> {
    let save = png(PngsaveOptions::from(pngsave_buffer_options));
    to_buffer(inp, &save, Error::PngsaveBufferError)
}

/// Saves as WebP (lossy, Q 75).
pub fn webpsave(inp: &VipsImage, filename: &str) -> Result<()> {
    to_file(
        inp,
        filename,
        &Save::plain(Format::Webp),
        Error::WebpsaveError,
    )
}

/// Saves as WebP with options.
pub fn webpsave_with_opts(
    inp: &VipsImage,
    filename: &str,
    webpsave_options: &WebpsaveOptions,
) -> Result<()> {
    to_file(
        inp,
        filename,
        &Save::Webp(webpsave_options.clone()),
        Error::WebpsaveError,
    )
}

/// Encodes as WebP.
pub fn webpsave_buffer(inp: &VipsImage) -> Result<Vec<u8>> {
    to_buffer(inp, &Save::plain(Format::Webp), Error::WebpsaveBufferError)
}

/// Encodes as WebP with options.
pub fn webpsave_buffer_with_opts(
    inp: &VipsImage,
    webpsave_buffer_options: &WebpsaveBufferOptions,
) -> Result<Vec<u8>> {
    let save = Save::Webp(WebpsaveOptions::from(webpsave_buffer_options));
    to_buffer(inp, &save, Error::WebpsaveBufferError)
}
