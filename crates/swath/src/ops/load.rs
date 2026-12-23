//! jpegload, pngload, webpload and their buffer forms. A format-specific loader refuses other
//! formats with the reference's text (measured with the libvips 8.19 CLI:
//! `vips jpegload b.png o.v`, `vips webpload b.png o.v`, `vips pngload b.jpg o.v`).
use super::check::or;
use super::{
    JpegloadBufferOptions, JpegloadOptions, PngloadBufferOptions, PngloadOptions,
    WebploadBufferOptions, WebploadOptions,
};
use crate::backend::codecs::{self, Sniffed};
use crate::error::Error;
use crate::foreign::{self, Failed, Format, Load};
use crate::{errbuf, Result, VipsImage};

/// Refuses bytes that are not `format`, as each libvips loader does.
fn expect(format: Format, bytes: &[u8]) -> std::result::Result<(), Failed> {
    if matches!(codecs::sniff(bytes), Sniffed::Known(f) if f == format) {
        return Ok(());
    }
    match format {
        Format::Jpeg => {
            let b = |i: usize| bytes.get(i).copied().unwrap_or(0);
            let msg = format!("Not a JPEG file: starts with 0x{:02x} 0x{:02x}", b(0), b(1));
            errbuf::push("VipsJpeg", &msg);
        }
        Format::Webp => errbuf::push("webp", "unable to parse image"),
        // libvips only warns ("Not a PNG file") and leaves the buffer empty.
        Format::Png => {}
    }
    Err(Failed)
}

fn load_bytes(format: Format, bytes: &[u8], load: &Load, err: Error) -> Result<VipsImage> {
    expect(format, bytes).map_err(or(err))?;
    let image = foreign::decode(format, bytes, load).map_err(or(err))?;
    Ok(image.into())
}

fn load_file(format: Format, filename: &str, load: &Load, err: Error) -> Result<VipsImage> {
    let bytes = foreign::read_for_loader(filename).map_err(or(err))?;
    load_bytes(format, &bytes, load, err)
}

/// Loads a JPEG file.
pub fn jpegload(filename: &str) -> Result<VipsImage> {
    jpegload_with_opts(filename, &JpegloadOptions::default())
}

/// Loads a JPEG file with shrink-on-load, autorotate and fail-on options.
pub fn jpegload_with_opts(filename: &str, jpegload_options: &JpegloadOptions) -> Result<VipsImage> {
    load_file(
        Format::Jpeg,
        filename,
        &Load::from(jpegload_options),
        Error::JpegloadError,
    )
}

/// Loads a JPEG from memory.
pub fn jpegload_buffer(buffer: &[u8]) -> Result<VipsImage> {
    jpegload_buffer_with_opts(buffer, &JpegloadBufferOptions::default())
}

/// Loads a JPEG from memory with options.
pub fn jpegload_buffer_with_opts(
    buffer: &[u8],
    jpegload_buffer_options: &JpegloadBufferOptions,
) -> Result<VipsImage> {
    let load = Load::from(&JpegloadOptions::from(jpegload_buffer_options));
    load_bytes(Format::Jpeg, buffer, &load, Error::JpegloadBufferError)
}

/// Loads a PNG file.
pub fn pngload(filename: &str) -> Result<VipsImage> {
    pngload_with_opts(filename, &PngloadOptions::default())
}

/// Loads a PNG file with options.
pub fn pngload_with_opts(filename: &str, pngload_options: &PngloadOptions) -> Result<VipsImage> {
    load_file(
        Format::Png,
        filename,
        &Load::from(pngload_options),
        Error::PngloadError,
    )
}

/// Loads a PNG from memory.
pub fn pngload_buffer(buffer: &[u8]) -> Result<VipsImage> {
    pngload_buffer_with_opts(buffer, &PngloadBufferOptions::default())
}

/// Loads a PNG from memory with options.
pub fn pngload_buffer_with_opts(
    buffer: &[u8],
    pngload_buffer_options: &PngloadBufferOptions,
) -> Result<VipsImage> {
    let load = Load::from(&PngloadOptions::from(pngload_buffer_options));
    load_bytes(Format::Png, buffer, &load, Error::PngloadBufferError)
}

/// Loads a WebP file.
pub fn webpload(filename: &str) -> Result<VipsImage> {
    webpload_with_opts(filename, &WebploadOptions::default())
}

/// Loads a WebP file with options.
pub fn webpload_with_opts(filename: &str, webpload_options: &WebploadOptions) -> Result<VipsImage> {
    load_file(
        Format::Webp,
        filename,
        &Load::from(webpload_options),
        Error::WebploadError,
    )
}

/// Loads a WebP from memory.
pub fn webpload_buffer(buffer: &[u8]) -> Result<VipsImage> {
    webpload_buffer_with_opts(buffer, &WebploadBufferOptions::default())
}

/// Loads a WebP from memory with options.
pub fn webpload_buffer_with_opts(
    buffer: &[u8],
    webpload_buffer_options: &WebploadBufferOptions,
) -> Result<VipsImage> {
    let load = Load::from(&WebploadOptions::from(webpload_buffer_options));
    load_bytes(Format::Webp, buffer, &load, Error::WebploadBufferError)
}
