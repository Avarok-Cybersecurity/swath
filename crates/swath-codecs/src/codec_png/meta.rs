//! PNG ancillary chunks → image metadata. Only chunks before the first IDAT count: the
//! reference library ignores eXIf and iTXt that follow the image data (measured).
use png::{Info, Unit};
use swath_core::image::Metadata;

use crate::exif;

/// Resolution of a PNG without `pHYs`: 2834 px/m, i.e. 2.834 px/mm (measured).
const NO_PHYS_PER_MM: f64 = 2.834;
const XMP_KEYWORD: &str = "XML:com.adobe.xmp";
const EXIF_PROFILE_KEYWORD: &str = "Raw profile type exif";

/// Decodes the ImageMagick "raw profile" text layout: a blank line, the profile name, the
/// decimal length, then the bytes as hex digits with arbitrary whitespace.
fn raw_profile(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.split_whitespace();
    let _name = parts.next()?;
    let len: usize = parts.next()?.parse().ok()?;
    let mut out = Vec::with_capacity(len.min(text.len() / 2));
    let mut digits = parts.flat_map(str::chars);
    while out.len() < len {
        let hi = digits.next()?.to_digit(16)?;
        let lo = digits.next()?.to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

fn text_exif(info: &Info<'_>, limit: usize) -> Option<Vec<u8>> {
    for chunk in &info.compressed_latin1_text {
        if chunk.keyword == EXIF_PROFILE_KEYWORD {
            let mut chunk = chunk.clone();
            chunk.decompress_text_with_limit(limit).ok()?;
            return raw_profile(&chunk.get_text().ok()?);
        }
    }
    info.uncompressed_latin1_text
        .iter()
        .find(|c| c.keyword == EXIF_PROFILE_KEYWORD)
        .and_then(|c| raw_profile(&c.text))
}

fn xmp(info: &Info<'_>, limit: usize) -> Option<Vec<u8>> {
    let chunk = info.utf8_text.iter().find(|c| c.keyword == XMP_KEYWORD)?;
    let mut chunk = chunk.clone();
    chunk.decompress_text_with_limit(limit).ok()?;
    Some(chunk.get_text().ok()?.into_bytes())
}

/// Builds the metadata of a decoded PNG. `limit` bounds the decompression of text chunks.
pub(crate) fn metadata(info: &Info<'_>, limit: usize) -> Metadata {
    let (mut xres, mut yres) = match info.pixel_dims {
        Some(d) if d.unit == Unit::Meter => {
            (f64::from(d.xppu) / 1000.0, f64::from(d.yppu) / 1000.0)
        }
        Some(d) => (f64::from(d.xppu), f64::from(d.yppu)),
        None => (NO_PHYS_PER_MM, NO_PHYS_PER_MM),
    };
    let exif_block = info
        .exif_metadata
        .as_ref()
        .map(|e| exif::strip_exif_prefix(e).to_vec())
        .or_else(|| text_exif(info, limit).map(|e| exif::strip_exif_prefix(&e).to_vec()));
    let fields = exif_block.as_deref().map(exif::parse);
    if let Some((x, y)) = fields.and_then(|f| f.resolution) {
        (xres, yres) = (x, y);
    }
    Metadata {
        orientation: fields.and_then(|f| f.orientation),
        icc: info.icc_profile.as_ref().map(|p| p.to_vec()),
        exif: exif_block,
        xmp: xmp(info, limit),
        xres,
        yres,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_profile_hex() {
        assert_eq!(
            raw_profile("\nexif\n       3\n0aff\n10\n"),
            Some(vec![0x0a, 0xff, 0x10])
        );
        assert_eq!(raw_profile("\nexif\n 3\n0a"), None);
        assert_eq!(raw_profile("\nexif\n x\n0a"), None);
        assert_eq!(raw_profile("\nexif\n 1\nzz"), None);
    }
}
