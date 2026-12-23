//! From samples to filtered scanlines: Adam7 pass extraction (PNG specification, clause 8.2),
//! bit packing (clause 7.2) and row filtering in parallel bands.
use super::deflate::BLOCK;
use super::filter::filter_row;
use crate::options::PngFilter;
use swath_core::{Executor, Job};

/// Samples already in the target depth's range.
pub(crate) enum Samples {
    /// Depths 1, 2, 4 and 8.
    U8(Vec<u8>),
    /// Depth 16.
    U16(Vec<u16>),
}

/// An image ready to be packed.
pub(crate) struct Raster {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) channels: usize,
    pub(crate) depth: u8,
    pub(crate) samples: Samples,
}

/// One pass (the whole image when not interlaced) as packed scanlines without filter bytes.
pub(crate) struct Pass {
    pub(crate) height: usize,
    pub(crate) stride: usize,
    pub(crate) data: Vec<u8>,
}

/// (x0, y0, dx, dy) of the seven Adam7 passes.
const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

fn span(size: usize, start: usize, step: usize) -> usize {
    if size > start {
        (size - start).div_ceil(step)
    } else {
        0
    }
}

fn stride(width: usize, channels: usize, depth: u8) -> usize {
    (width * channels * usize::from(depth)).div_ceil(8)
}

fn pack_row(r: &Raster, y: usize, xs: impl Iterator<Item = usize>, out: &mut Vec<u8>) {
    let c = r.channels;
    let base = y * r.width * c;
    match &r.samples {
        Samples::U16(s) => {
            for x in xs {
                for v in &s[base + x * c..base + x * c + c] {
                    out.extend_from_slice(&v.to_be_bytes());
                }
            }
        }
        Samples::U8(s) if r.depth == 8 => {
            for x in xs {
                out.extend_from_slice(&s[base + x * c..base + x * c + c]);
            }
        }
        Samples::U8(s) => {
            let depth = u32::from(r.depth);
            let (mut acc, mut bits) = (0u16, 0u32);
            for x in xs {
                for &v in &s[base + x * c..base + x * c + c] {
                    acc = acc << depth | u16::from(v);
                    bits += depth;
                    if bits == 8 {
                        out.push(acc as u8);
                        (acc, bits) = (0, 0);
                    }
                }
            }
            if bits > 0 {
                out.push((acc << (8 - bits)) as u8);
            }
        }
    }
}

/// Splits the raster into its passes, packing each scanline.
pub(crate) fn passes(r: Raster, interlace: bool) -> Vec<Pass> {
    let whole = stride(r.width, r.channels, r.depth);
    if !interlace {
        let Raster {
            width,
            height,
            channels,
            depth,
            samples,
        } = r;
        let data = match samples {
            Samples::U8(data) if depth == 8 => data,
            samples => {
                let r = Raster {
                    width,
                    height,
                    channels,
                    depth,
                    samples,
                };
                let mut data = Vec::with_capacity(whole * height);
                for y in 0..height {
                    pack_row(&r, y, 0..width, &mut data);
                }
                data
            }
        };
        return vec![Pass {
            height,
            stride: whole,
            data,
        }];
    }
    let mut out = Vec::with_capacity(7);
    for (x0, y0, dx, dy) in ADAM7 {
        let (w, h) = (span(r.width, x0, dx), span(r.height, y0, dy));
        if w == 0 || h == 0 {
            continue;
        }
        let pass_stride = stride(w, r.channels, r.depth);
        let mut data = Vec::with_capacity(pass_stride * h);
        for py in 0..h {
            pack_row(&r, y0 + py * dy, (0..w).map(|i| x0 + i * dx), &mut data);
        }
        out.push(Pass {
            height: h,
            stride: pass_stride,
            data,
        });
    }
    out
}

/// Filters every scanline of every pass (each preceded by its filter-type byte), in bands of
/// rows run on the executor. Each row depends only on unfiltered rows, so bands are independent.
pub(crate) fn filter_all(
    passes: &[Pass],
    filter: PngFilter,
    bpp: usize,
    exec: &dyn Executor,
) -> Vec<u8> {
    let total: usize = passes.iter().map(|p| p.height * (p.stride + 1)).sum();
    let mut out = vec![0u8; total];
    let mut rest: &mut [u8] = &mut out;
    let mut jobs: Vec<Job<'_>> = Vec::new();
    for pass in passes {
        let rows_per_job = (BLOCK / (pass.stride + 1)).max(1);
        let mut first = 0;
        while first < pass.height {
            let rows = rows_per_job.min(pass.height - first);
            let (mine, tail) = rest.split_at_mut(rows * (pass.stride + 1));
            rest = tail;
            jobs.push(Box::new(move || {
                filter_band(pass, first, mine, filter, bpp)
            }));
            first += rows;
        }
    }
    exec.run(jobs);
    out
}

fn filter_band(pass: &Pass, first: usize, out: &mut [u8], filter: PngFilter, bpp: usize) {
    let s = pass.stride;
    let zeros = vec![0u8; s];
    let mut scratch = vec![0u8; s];
    for (i, dst) in out.chunks_exact_mut(s + 1).enumerate() {
        let y = first + i;
        let cur = &pass.data[y * s..(y + 1) * s];
        let prev = if y == 0 {
            &zeros[..]
        } else {
            &pass.data[(y - 1) * s..y * s]
        };
        filter_row(filter, cur, prev, bpp, dst, &mut scratch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adam7_passes_cover_every_pixel_once() {
        let (w, h) = (11, 9);
        let samples: Vec<u8> = (0..w * h).map(|i| i as u8).collect();
        let r = Raster {
            width: w,
            height: h,
            channels: 1,
            depth: 8,
            samples: Samples::U8(samples),
        };
        let mut seen: Vec<u8> = passes(r, true).into_iter().flat_map(|p| p.data).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..(w * h) as u8).collect::<Vec<_>>());
    }

    #[test]
    fn packs_low_depths_msb_first_with_padding() {
        let r = Raster {
            width: 5,
            height: 1,
            channels: 1,
            depth: 2,
            samples: Samples::U8(vec![3, 0, 1, 2, 3]),
        };
        let p = passes(r, false);
        assert_eq!(p[0].data, [0b1100_0110, 0b1100_0000]);
        let r = Raster {
            width: 1,
            height: 1,
            channels: 2,
            depth: 16,
            samples: Samples::U16(vec![258, 65535]),
        };
        assert_eq!(passes(r, false)[0].data, [1, 2, 255, 255]);
    }
}
