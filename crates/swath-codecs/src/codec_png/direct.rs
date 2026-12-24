//! The direct decoder: for the common PNG shape (not interlaced, grey or RGB with or without
//! alpha, 8 or 16 bits, no `tRNS`) the image data is inflated by [`crate::inflate`] straight
//! from the IDAT chunks into the output buffer, and each scanline is unfiltered as soon as the
//! decoder has moved 32 KiB past it (no later match can read it then), while it is still in
//! cache. Rows are moved down in place as they are finished (row `y` of the image starts
//! `y + 1` bytes before its filtered copy), so the one buffer of `height × (stride + 1)` bytes
//! becomes the image.
//!
//! Only a file that is valid in every respect the general decoder checks with all checks on
//! is decoded here: every chunk CRC from the first IDAT to IEND, the zlib header and
//! Adler-32, the exact data length, known filter types, no data after the stream. Anything
//! else returns `None` and the caller falls back to the general decoder, which then reports
//! exactly what it always has.
use core::ops::Range;

use png::{BitDepth, ColorType, Info};

use super::unfilter::unfilter;
use crate::inflate::{Inflater, Progress};

/// Matches reach at most this far back.
const WINDOW: usize = 32 * 1024;
/// Output decoded between rounds of unfiltering.
const STEP: usize = 32 * 1024;

/// Whether `info` describes a file this decoder handles; its bytes per pixel if so.
fn eligible(info: &Info<'_>) -> Option<usize> {
    let channels = match info.color_type {
        ColorType::Grayscale => 1,
        ColorType::GrayscaleAlpha => 2,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        ColorType::Indexed => return None,
    };
    let bytes = match info.bit_depth {
        BitDepth::Eight => 1,
        BitDepth::Sixteen => 2,
        _ => return None,
    };
    (!info.interlaced && info.trns.is_none()).then_some(channels * bytes)
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The payload ranges of the IDAT run, after checking the CRC of every chunk from the first
/// IDAT through IEND; `None` if anything is malformed or a critical chunk follows the data.
fn idat_ranges(data: &[u8]) -> Option<Vec<Range<usize>>> {
    let mut ranges = Vec::new();
    let mut at = 8;
    loop {
        let len = usize::try_from(be32(data, at)?).ok()?;
        let kind = data.get(at + 4..at + 8)?;
        let end = at.checked_add(8)?.checked_add(len)?;
        let is_idat = kind == b"IDAT";
        let seen = !ranges.is_empty();
        if seen || is_idat {
            let crc = be32(data, end)?;
            if crc32fast::hash(data.get(at + 4..end)?) != crc {
                return None;
            }
        }
        match (is_idat, seen) {
            (true, _)
                if seen
                    && ranges
                        .last()
                        .is_some_and(|r: &Range<usize>| r.end + 4 != at) =>
            {
                return None
            }
            (true, _) => ranges.push(at + 8..end),
            (false, true) if kind == b"IEND" => return Some(ranges),
            (false, true) if kind[0].is_ascii_uppercase() => return None,
            (false, _) => {}
        }
        at = end + 4;
    }
}

/// Decodes the image data of an eligible file into packed rows (big-endian samples), or
/// `None` when the general decoder must take over.
pub(super) fn decode(data: &[u8], info: &Info<'_>) -> Option<Vec<u8>> {
    let bpp = eligible(info)?;
    let (w, h) = (info.width as usize, info.height as usize);
    let stride = w.checked_mul(bpp)?;
    let total = h.checked_mul(stride + 1)?;
    let ranges = idat_ranges(data)?;
    let mut inflater = Inflater::new(data, &ranges).ok()?;
    let mut buf = vec![0u8; total];
    let zeros = vec![0u8; stride];
    let mut adler = simd_adler32::Adler32::new();
    let mut row = 0;
    loop {
        let stop = inflater.position().saturating_add(STEP);
        let progress = inflater.run(&mut buf, stop).ok()?;
        let done = matches!(progress, Progress::Done { .. });
        let safe = if done {
            total
        } else {
            inflater.position().saturating_sub(WINDOW)
        };
        while row < h && (row + 1) * (stride + 1) <= safe {
            let src = row * (stride + 1);
            adler.write(&buf[src..src + stride + 1]);
            let kind = buf[src];
            buf.copy_within(src + 1..src + 1 + stride, row * stride);
            let ok = if row == 0 {
                unfilter(kind, &zeros, &mut buf[..stride], bpp)
            } else {
                let (prev, cur) = buf[(row - 1) * stride..(row + 1) * stride].split_at_mut(stride);
                unfilter(kind, prev, cur, bpp)
            };
            if !ok {
                return None;
            }
            row += 1;
        }
        if let Progress::Done {
            adler: want,
            trailing,
        } = progress
        {
            let exact = inflater.position() == total && row == h && !trailing;
            if !exact || adler.finish() != want {
                return None;
            }
            buf.truncate(h * stride);
            return Some(buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{Keep, PngBitDepth, PngFilter, PngsaveOptions};
    use swath_core::{Image, Interpretation, Pixels, Sequential};

    fn file(img: &Image, filter: PngFilter) -> Vec<u8> {
        let keep = Keep {
            exif: false,
            xmp: false,
            icc: false,
        };
        // Explicit options for the test: level 6, no interlace, every other knob inert.
        let o = PngsaveOptions {
            compression: 6,
            interlace: false,
            filter,
            palette: false,
            q: 100,
            dither: 1.0,
            bitdepth: PngBitDepth::FromImage,
            effort: 7,
            keep,
            profile: None,
        };
        super::super::png_save(img, &o, &Sequential).unwrap()
    }

    fn general(file: &[u8]) -> Vec<u8> {
        let mut r = png::Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut buf).unwrap();
        buf
    }

    /// Seven noise rows repeated: the only matches are 7 rows (31.5 KB at this width) back,
    /// almost the whole window, while rows are finished behind the decoder.
    #[test]
    fn decodes_far_matches_itself() {
        let (w, h) = (1500usize, 120usize);
        let stride = w * 3;
        let mut x = 0x9E37_79B9u32;
        let mut px: Vec<u8> = (0..stride * 7)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        for y in 7..h {
            px.extend_from_within((y - 7) * stride..(y - 6) * stride);
        }
        let img = Image::new(w as u32, h as u32, 3, Interpretation::Srgb, Pixels::U8(px)).unwrap();
        for filter in [PngFilter::None, PngFilter::Up, PngFilter::All] {
            let f = file(&img, filter);
            let info = png::Decoder::new(std::io::Cursor::new(&f))
                .read_info()
                .unwrap()
                .info()
                .clone();
            assert_eq!(decode(&f, &info), Some(general(&f)), "{filter:?}");
        }
    }
}
