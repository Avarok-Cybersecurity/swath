//! Samples to quantised coefficients: JFIF RGB→YCbCr, edge replication, chroma downsampling,
//! forward DCT and quantisation, all in integer arithmetic. MCU rows are independent, so they
//! run as parallel bands; each band reuses one [`Strip`] of scratch rows.
//!
//! Blocks of an MCU that lie wholly outside their component (the right or bottom luma blocks
//! of a 4:2:0 MCU on an odd number of blocks) are not transformed: their AC terms are zero
//! and their DC repeats the previous block's, which costs the fewest bits.
use alloc::vec;
use alloc::vec::Vec;

use swath_core::exec::for_each_band;
use swath_core::Executor;

use super::colour;
use super::fdct;
use super::feed::{Mcu, Source};
use super::frame::Frame;
use super::options::InputColour;
use super::quant::Quant;
use swath_core::strip::Rows;

/// One block of quantised coefficients in zig-zag order.
pub(crate) type Block = [i16; 64];

/// Computes every block of the frame, MCU by MCU (see [`Frame`]).
pub(crate) fn coefficients<E: Executor + ?Sized>(
    exec: &E,
    input: &Source<'_>,
    frame: &Frame,
    quant: &Quant,
) -> Vec<Block> {
    let row_len = frame.mcux * frame.per_mcu;
    let mut blocks = vec![[0i16; 64]; row_len * frame.mcuy];
    for_each_band(
        exec,
        &mut blocks,
        row_len,
        exec.workers(),
        &|first, rows| {
            let mut strip = Strip::new(frame);
            let mut reader = input.reader();
            for (r, row) in rows.chunks_mut(row_len).enumerate() {
                let mcu = first + r;
                strip.fill(reader.mcu_row(frame, mcu), input.colour, frame, mcu);
                strip.transform_row(frame, quant, mcu, row);
            }
        },
    );
    blocks
}

/// One component's level-shifted samples for one MCU row, at its own resolution.
pub(super) struct Plane {
    pub(super) stride: usize,
    pub(super) data: Vec<i16>,
    /// The component's size in blocks: blocks at or past these are outside it.
    blocks_x: usize,
    blocks_y: usize,
}

/// Scratch for one MCU row: a plane per component, plus full-resolution Cb and Cr rows
/// (two of each) when chroma is downsampled.
pub(crate) struct Strip {
    pub(super) planes: Vec<Plane>,
    pub(super) full: [Vec<i16>; 4],
}

impl Strip {
    pub(crate) fn new(frame: &Frame) -> Self {
        let wide = frame.mcux * 8 * frame.hmax;
        let planes = frame
            .comps
            .iter()
            .map(|c| {
                let stride = frame.mcux * 8 * c.h;
                let size = |n: usize, f: usize, max: usize| (n * f).div_ceil(max).div_ceil(8);
                Plane {
                    stride,
                    data: vec![0; stride * 8 * c.v],
                    blocks_x: size(frame.width, c.h, frame.hmax),
                    blocks_y: size(frame.height, c.v, frame.vmax),
                }
            })
            .collect();
        let sub = frame.hmax > 1;
        Self {
            planes,
            full: core::array::from_fn(|_| vec![0; if sub { wide } else { 0 }]),
        }
    }

    /// Fills the planes of MCU row `mcu_row` from its samples.
    #[inline(always)]
    pub(crate) fn fill(&mut self, m: Mcu<'_>, colour: InputColour, frame: &Frame, mcu_row: usize) {
        match m {
            Mcu::Rows(rows) => self.fill_rows(rows, colour, frame, mcu_row),
            Mcu::Planes(comps) => self.fill_planes(comps, frame, mcu_row),
        }
    }

    /// Converts the source rows of MCU row `mcu_row`, replicating the last column and row.
    #[inline(always)]
    fn fill_rows(&mut self, rows: Rows<'_>, colour: InputColour, frame: &Frame, mcu_row: usize) {
        let w = frame.width;
        let row_px = |y: usize| rows.row((mcu_row * 8 * frame.vmax + y).min(frame.height - 1));
        let rgb = colour == InputColour::Rgb;
        let [luma, rest @ ..] = &mut self.planes[..] else {
            return;
        };
        let ls = luma.stride;
        for (y, lrow) in luma.data.chunks_exact_mut(ls).enumerate() {
            let src = row_px(y);
            if !rgb {
                colour::grey_row(src, lrow);
                colour::pad(lrow, w);
                continue;
            }
            let [cb, cr] = rest else {
                return;
            };
            if frame.hmax == 1 {
                let at = y * cb.stride;
                let cbrow = &mut cb.data[at..at + ls];
                let crrow = &mut cr.data[at..at + ls];
                colour::rgb_row(src, &mut lrow[..w], cbrow, crrow);
                for row in [lrow, cbrow, crrow] {
                    colour::pad(row, w);
                }
                continue;
            }
            let [fcb, fcr] = &mut self.full[2 * (y % 2)..][..2] else {
                return;
            };
            colour::rgb_row(src, &mut lrow[..w], fcb, fcr);
            for row in [lrow, &mut fcb[..], &mut fcr[..]] {
                colour::pad(row, w);
            }
            if y % 2 == 0 {
                continue;
            }
            let at = (y / 2) * cb.stride;
            // Chroma rows below the image repeat its last chroma row (not the average of
            // repeated pixel rows), as the reference library pads the downsampled plane.
            if mcu_row * 8 + y / 2 >= frame.height.div_ceil(2) {
                for plane in [&mut *cb, &mut *cr] {
                    plane.data.copy_within(at - plane.stride..at, at);
                }
                continue;
            }
            let [cb0, cr0, cb1, cr1] = &self.full;
            colour::downsample_2x2(cb0, cb1, &mut cb.data[at..at + cb.stride]);
            colour::downsample_2x2(cr0, cr1, &mut cr.data[at..at + cr.stride]);
        }
    }

    /// Transforms and quantises every block of MCU row `mcu_row` into `out`.
    pub(crate) fn transform_row(
        &self,
        frame: &Frame,
        quant: &Quant,
        mcu_row: usize,
        out: &mut [Block],
    ) {
        let mut dct = [[0i16; 8]; 8];
        for (mx, mcu) in out.chunks_exact_mut(frame.per_mcu).enumerate() {
            let mut blocks = mcu.iter_mut();
            let mut prev_dc = 0;
            for (comp, plane) in frame.comps.iter().zip(&self.planes) {
                for by in 0..comp.v {
                    for bx in 0..comp.h {
                        let Some(block) = blocks.next() else {
                            return;
                        };
                        let (gx, gy) = (mx * comp.h + bx, mcu_row * comp.v + by);
                        if gx >= plane.blocks_x || gy >= plane.blocks_y {
                            *block = [0; 64];
                            block[0] = prev_dc;
                            continue;
                        }
                        let top = by * 8 * plane.stride + gx * 8;
                        let mut rows = [&[0i16; 8]; 8];
                        for (j, row) in rows.iter_mut().enumerate() {
                            let Some(r) = plane.data[top + j * plane.stride..].first_chunk() else {
                                return;
                            };
                            *row = r;
                        }
                        fdct::forward(rows, &mut dct);
                        quant.quantise(comp.table, &dct, block);
                        prev_dc = block[0];
                    }
                }
            }
        }
    }
}
