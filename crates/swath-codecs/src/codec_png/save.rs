//! PNG save (docs/spec/05-codecs.md "PNG save").
//!
//! Chunk order is the reference library's: IHDR, iCCP, eXIf, pHYs, iTXt (XMP), IDAT in
//! 8192-byte chunks, IEND. `compression` is the zlib level, passed straight to the DEFLATE
//! encoder (0 = stored blocks, 1..=9 = zlib levels). Filtering and DEFLATE run in parallel
//! bands on the executor (see `scanlines.rs` and `deflate.rs`).
use png::chunk::ChunkType;
use png::{BitDepth, ColorType, Encoder, Info};
use swath_core::{BandFormat, Error, Executor, Image, Interpretation};

use super::deflate::zlib;
use super::scanlines::{filter_all, passes, Raster, Samples};
use crate::exif::strip_exif_prefix;
use crate::options::{PngBitDepth, PngsaveOptions};
use crate::samples::{to_u16, to_u8};

const IDAT_CHUNK: usize = 8192;

fn fail(message: impl Into<String>) -> Error {
    Error::new("pngsave", message)
}

fn check_options(o: &PngsaveOptions) -> Result<(), Error> {
    if o.compression > 9 {
        return Err(fail("compression must be in 0..=9"));
    }
    if o.q > 100 || !(0.0..=1.0).contains(&o.dither) || !(1..=10).contains(&o.effort) {
        return Err(fail(
            "q must be in 0..=100, dither in 0..=1 and effort in 1..=10",
        ));
    }
    if o.palette {
        return Err(fail("palette quantisation is not supported"));
    }
    Ok(())
}

/// The depth the file gets, by the rule in [`PngBitDepth`].
fn resolve_depth(image: &Image, choice: PngBitDepth) -> Result<u8, Error> {
    match choice {
        PngBitDepth::FromImage => {
            let sixteen = match image.interpretation {
                Interpretation::Rgb16 => true,
                Interpretation::Grey16 => image.bands() < 3 || image.format() != BandFormat::Ushort,
                _ => false,
            };
            Ok(if sixteen { 16 } else { 8 })
        }
        PngBitDepth::Bits(d @ (1 | 2 | 4 | 8 | 16)) => {
            if d < 8 && image.bands() != 1 {
                return Err(fail(format!(
                    "bitdepth {d} on a {}-band image needs palette quantisation, which is not supported",
                    image.bands()
                )));
            }
            Ok(d)
        }
        PngBitDepth::Bits(d) => Err(fail(format!("bitdepth must be 1, 2, 4, 8 or 16, not {d}"))),
    }
}

/// Measured low-depth packing of one grey band: 4 and 2 bits keep the low bits of the 8-bit
/// value, 1 bit writes 1 for any non-zero value.
fn reduce(v: u8, depth: u8) -> u8 {
    match depth {
        1 => u8::from(v != 0),
        2 => v & 3,
        4 => v & 15,
        _ => v,
    }
}

fn raster(image: &Image, depth: u8, exec: &dyn Executor) -> Raster {
    let samples = if depth == 16 {
        Samples::U16(to_u16(image, exec))
    } else {
        let mut s = to_u8(image, exec);
        if depth < 8 {
            s.iter_mut().for_each(|v| *v = reduce(*v, depth));
        }
        Samples::U8(s)
    };
    Raster {
        width: image.width() as usize,
        height: image.height() as usize,
        channels: image.bands() as usize,
        depth,
        samples,
    }
}

fn colour_type(bands: u32) -> Result<ColorType, Error> {
    match bands {
        1 => Ok(ColorType::Grayscale),
        2 => Ok(ColorType::GrayscaleAlpha),
        3 => Ok(ColorType::Rgb),
        4 => Ok(ColorType::Rgba),
        n => Err(fail(format!("{n}-band images cannot be saved as PNG"))),
    }
}

fn bit_depth(depth: u8) -> BitDepth {
    match depth {
        1 => BitDepth::One,
        2 => BitDepth::Two,
        4 => BitDepth::Four,
        16 => BitDepth::Sixteen,
        _ => BitDepth::Eight,
    }
}

/// Pixels per metre for `pHYs`, or `None` when the resolution is not a positive number.
fn per_metre(per_mm: f64) -> Option<u32> {
    let v = (per_mm * 1000.0).round();
    (v.is_finite() && v >= 1.0 && v <= f64::from(u32::MAX >> 1)).then_some(v as u32)
}

fn ancillary(
    image: &Image,
    o: &PngsaveOptions,
    level: u32,
    exec: &dyn Executor,
) -> Result<Vec<(ChunkType, Vec<u8>)>, Error> {
    let meta = &image.meta;
    let mut chunks = Vec::new();
    let icc = o
        .profile
        .as_ref()
        .or(meta.icc.as_ref().filter(|_| o.keep.icc));
    if let Some(icc) = icc {
        let mut data = b"icc\0\0".to_vec();
        data.extend(zlib(icc, level, exec)?);
        chunks.push((ChunkType(*b"iCCP"), data));
    }
    if let Some(exif) = meta.exif.as_ref().filter(|_| o.keep.exif) {
        chunks.push((ChunkType(*b"eXIf"), strip_exif_prefix(exif).to_vec()));
    }
    if let (Some(x), Some(y)) = (per_metre(meta.xres), per_metre(meta.yres)) {
        let mut data = x.to_be_bytes().to_vec();
        data.extend(y.to_be_bytes());
        data.push(1);
        chunks.push((ChunkType(*b"pHYs"), data));
    }
    if let Some(xmp) = meta.xmp.as_ref().filter(|_| o.keep.xmp) {
        let mut data = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
        data.extend_from_slice(xmp);
        chunks.push((ChunkType(*b"iTXt"), data));
    }
    Ok(chunks)
}

/// Encodes `image` (uchar, ushort, float or double; 1 to 4 bands) as a PNG file.
pub fn png_save(image: &Image, o: &PngsaveOptions, exec: &dyn Executor) -> Result<Vec<u8>, Error> {
    check_options(o)?;
    let colour = colour_type(image.bands())?;
    let depth = resolve_depth(image, o.bitdepth)?;
    let level = u32::from(o.compression);
    let bpp = (image.bands() as usize * usize::from(depth)).div_ceil(8);
    let raster = raster(image, depth, exec);
    let filtered = filter_all(&passes(raster, o.interlace), o.filter, bpp, exec);
    let stream = zlib(&filtered, level, exec)?;
    drop(filtered);

    let mut info = Info::with_size(image.width(), image.height());
    info.color_type = colour;
    info.bit_depth = bit_depth(depth);
    info.interlaced = o.interlace;
    let mut out = Vec::with_capacity(stream.len() + 4096);
    let encoder = Encoder::with_info(&mut out, info).map_err(|e| fail(e.to_string()))?;
    let mut writer = encoder.write_header().map_err(|e| fail(e.to_string()))?;
    for (kind, data) in ancillary(image, o, level, exec)? {
        writer
            .write_chunk(kind, &data)
            .map_err(|e| fail(e.to_string()))?;
    }
    for piece in stream.chunks(IDAT_CHUNK) {
        writer
            .write_chunk(ChunkType(*b"IDAT"), piece)
            .map_err(|e| fail(e.to_string()))?;
    }
    writer.finish().map_err(|e| fail(e.to_string()))?;
    Ok(out)
}
