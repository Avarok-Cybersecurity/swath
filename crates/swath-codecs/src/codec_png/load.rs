//! PNG load (docs/spec/05-codecs.md "PNG load"). Decoding is sequential: a PNG is one zlib
//! stream and each row's unfiltering needs the row above. A fully valid file of the common
//! shape goes through `direct.rs`; everything else, and every damaged file, through the `png`
//! crate.
//!
//! Damage is graded by the reference library's measured `fail_on` rules:
//! - header damage (no signature, bad IHDR, data ending before the image data) always fails;
//! - a chunk CRC mismatch alone fails only from `FailOn::Error` up;
//! - truncated or undecodable image data (including a bad Adler-32) fails from
//!   `FailOn::Truncated` up; with `FailOn::None` the rows decoded so far are kept, the rest are
//!   zero, and [`PngLoaded::warning`] says why. (The reference library sometimes zeroes more:
//!   it discards whole strips.)
//! - a missing IEND is not an error (the decoder is given one).
use std::io::Cursor;

use png::{BitDepth, ColorType, DecodeOptions, Decoder, Limits, Transformations};
use swath_core::{Error, Image, Interpretation, Pixels};

use super::direct;
use super::meta::metadata;
use crate::options::{FailOn, PngloadOptions};

/// A decoded PNG and what the reference library reports about it.
#[derive(Clone, Debug, PartialEq)]
pub struct PngLoaded {
    /// The pixels and metadata.
    pub image: Image,
    /// The file was palette-based (`palette: 1`).
    pub palette: bool,
    /// Bits per sample in the file (`bits-per-sample`: 1, 2, 4, 8 or 16).
    pub bits_per_sample: u8,
    /// The file was Adam7-interlaced.
    pub interlaced: bool,
    /// Why some of the image could not be decoded, when `FailOn::None` let it load anyway.
    pub warning: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Checks {
    All,
    NoCrc,
    None,
}

enum Failure {
    Header(Error),
    Data(Error, Box<PngLoaded>),
}

fn fail(message: impl Into<String>) -> Error {
    Error::new("pngload", message)
}

fn build(buf: Vec<u8>, w: u32, h: u32, ct: ColorType, bd: BitDepth) -> Result<Image, Error> {
    let bands = ct.samples() as u32;
    let (interp, pixels) = match bd {
        BitDepth::Sixteen => {
            let v = buf
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            (
                if bands < 3 {
                    Interpretation::Grey16
                } else {
                    Interpretation::Rgb16
                },
                Pixels::U16(v),
            )
        }
        _ => (
            if bands < 3 {
                Interpretation::BW
            } else {
                Interpretation::Srgb
            },
            Pixels::U8(buf),
        ),
    };
    Image::new(w, h, bands, interp, pixels)
}

fn attempt(data: &[u8], o: &PngloadOptions, checks: Checks) -> Result<PngLoaded, Failure> {
    let mut opts = DecodeOptions::default();
    opts.set_ignore_crc(checks != Checks::All);
    opts.set_ignore_adler32(checks == Checks::None);
    opts.set_skip_ancillary_crc_failures(false);
    let header = |e: png::DecodingError| Failure::Header(fail(e.to_string()));
    let mut dec = Decoder::new_with_options(Cursor::new(data), opts);
    dec.set_limits(Limits {
        bytes: o.max_metadata_bytes,
    });
    let (w, h) = dec
        .read_header_info()
        .map(|i| (i.width, i.height))
        .map_err(header)?;
    let pixels = u64::from(w) * u64::from(h);
    if pixels > o.max_pixels {
        return Err(Failure::Header(fail(format!(
            "image is {w}x{h}, more than {} pixels",
            o.max_pixels
        ))));
    }
    // An upper bound of the decoded size (4 samples of 2 bytes) plus the metadata allowance.
    let image_bytes = usize::try_from(pixels.saturating_mul(8)).unwrap_or(usize::MAX);
    dec.set_limits(Limits {
        bytes: image_bytes.saturating_add(o.max_metadata_bytes),
    });
    dec.set_transformations(Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(header)?;
    let (ct, bd) = reader.output_color_type();
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| Failure::Header(fail("image too large")))?;
    let info = reader.info();
    let (palette, bits_per_sample, interlaced) = (
        info.color_type == ColorType::Indexed,
        info.bit_depth as u8,
        info.interlaced,
    );
    let meta = metadata(info, o.max_metadata_bytes);
    let direct = (checks == Checks::All)
        .then(|| direct::decode(data, info))
        .flatten();
    let (buf, outcome) = match direct {
        Some(buf) => (buf, Ok(())),
        None => {
            let mut buf = vec![0u8; size];
            let outcome = reader.next_frame(&mut buf).map(|_| ());
            (buf, outcome)
        }
    };
    let mut image = build(buf, w, h, ct, bd).map_err(Failure::Header)?;
    image.meta = meta;
    let decoded = PngLoaded {
        image,
        palette,
        bits_per_sample,
        interlaced,
        warning: None,
    };
    match outcome {
        Ok(_) => Ok(decoded),
        Err(e) => Err(Failure::Data(fail(e.to_string()), Box::new(decoded))),
    }
}

fn with_warning(mut d: PngLoaded, e: &Error) -> PngLoaded {
    d.warning = Some(e.message.clone());
    d
}

const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

/// Decodes a PNG file held in memory.
pub fn png_load(data: &[u8], o: &PngloadOptions) -> Result<PngLoaded, Error> {
    let strict = match attempt(data, o, Checks::All) {
        Ok(d) => return Ok(d),
        Err(Failure::Header(e) | Failure::Data(e, _)) => e,
    };
    if !data.ends_with(&IEND) {
        // The decoder needs the chunk after the image data; a file that merely lacks IEND loads.
        let patched = [data, &IEND].concat();
        return grade(&patched, o, attempt(&patched, o, Checks::All));
    }
    grade(data, o, Err(Failure::Header(strict)))
}

/// Retries a failed strict decode with fewer checks and decides by `fail_on`.
fn grade(
    data: &[u8],
    o: &PngloadOptions,
    strict: Result<PngLoaded, Failure>,
) -> Result<PngLoaded, Error> {
    let strict = match strict {
        Ok(d) => return Ok(d),
        Err(Failure::Header(e) | Failure::Data(e, _)) => e,
    };
    match attempt(data, o, Checks::NoCrc) {
        Ok(d) if o.fail_on < FailOn::Error => Ok(with_warning(d, &strict)),
        Ok(_) => Err(strict),
        Err(Failure::Header(e)) => Err(e),
        Err(Failure::Data(e, _)) if o.fail_on >= FailOn::Truncated => Err(e),
        Err(Failure::Data(e, partial)) => match attempt(data, o, Checks::None) {
            Ok(d) => Ok(with_warning(d, &e)),
            Err(Failure::Data(_, d)) => Ok(with_warning(*d, &e)),
            Err(Failure::Header(_)) => Ok(with_warning(*partial, &e)),
        },
    }
}
