//! Format detection by content (magic numbers), as the reference library's loaders do.
use swath_core::Error;

/// An image format recognised by its leading bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// JPEG (`FF D8 FF`), decoded by `swath-jpeg`.
    Jpeg,
    /// PNG (8-byte signature).
    Png,
    /// WebP (`RIFF` .... `WEBP`).
    Webp,
    /// GIF (`GIF87a` / `GIF89a`). Recognised, not supported.
    Gif,
    /// TIFF or BigTIFF, either byte order. Recognised, not supported.
    Tiff,
    /// HEIF / HEIC (ISO-BMFF `ftyp` with a HEIF brand). Recognised, not supported.
    Heif,
    /// AVIF (ISO-BMFF `ftyp` with an AVIF brand). Recognised, not supported.
    Avif,
    /// JPEG XL, bare codestream or container. Recognised, not supported.
    Jxl,
    /// Windows bitmap (`BM`). Recognised, not supported.
    Bmp,
}

impl Format {
    /// Lower-case name, as used in error messages.
    pub fn name(self) -> &'static str {
        match self {
            Format::Jpeg => "jpeg",
            Format::Png => "png",
            Format::Webp => "webp",
            Format::Gif => "gif",
            Format::Tiff => "tiff",
            Format::Heif => "heif",
            Format::Avif => "avif",
            Format::Jxl => "jxl",
            Format::Bmp => "bmp",
        }
    }

    /// True for the formats swath decodes: JPEG, PNG and WebP.
    pub fn is_supported(self) -> bool {
        matches!(self, Format::Jpeg | Format::Png | Format::Webp)
    }
}

const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JXL_BOX: [u8; 12] = [
    0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];
const HEIF_BRANDS: [&[u8; 4]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
];
const AVIF_BRANDS: [&[u8; 4]; 2] = [b"avif", b"avis"];

/// Recognises the format of `data` from its first bytes, or `None`.
pub fn sniff(data: &[u8]) -> Option<Format> {
    let starts = |p: &[u8]| data.starts_with(p);
    if starts(&[0xFF, 0xD8, 0xFF]) {
        return Some(Format::Jpeg);
    }
    if starts(&PNG_SIG) {
        return Some(Format::Png);
    }
    if starts(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        return Some(Format::Webp);
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some(Format::Gif);
    }
    if starts(b"II*\0") || starts(b"MM\0*") || starts(b"II+\0") || starts(b"MM\0+") {
        return Some(Format::Tiff);
    }
    if starts(&JXL_BOX) || starts(&[0xFF, 0x0A]) {
        return Some(Format::Jxl);
    }
    if let Some(format) = sniff_bmff(data) {
        return Some(format);
    }
    if starts(b"BM") && data.len() >= 14 {
        return Some(Format::Bmp);
    }
    None
}

/// ISO-BMFF: `ftyp` box first; the major brand, then the compatible brands, decide.
fn sniff_bmff(data: &[u8]) -> Option<Format> {
    if data.get(4..8) != Some(b"ftyp") {
        return None;
    }
    let size = u32::from_be_bytes(data.get(0..4)?.try_into().ok()?) as usize;
    let end = size.clamp(8, data.len());
    let compatible = data.get(16..end).unwrap_or(&[]).chunks_exact(4);
    let mut found = None;
    for brand in data.get(8..12).into_iter().chain(compatible) {
        if AVIF_BRANDS.iter().any(|b| b.as_slice() == brand) {
            return Some(Format::Avif);
        }
        if found.is_none() && HEIF_BRANDS.iter().any(|b| b.as_slice() == brand) {
            found = Some(Format::Heif);
        }
    }
    found
}

/// Like [`sniff`], but an unknown or unsupported format is an error with a clear message.
pub fn sniff_supported(data: &[u8]) -> Result<Format, Error> {
    match sniff(data) {
        Some(format) if format.is_supported() => Ok(format),
        Some(format) => Err(Error::new(
            "VipsForeignLoad",
            format!(
                "{} images are recognised but not supported by swath",
                format.name()
            ),
        )),
        None => Err(Error::new(
            "VipsForeignLoad",
            "buffer is not in a known format",
        )),
    }
}
