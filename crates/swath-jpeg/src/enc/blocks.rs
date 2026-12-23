//! Samples to quantised coefficients: JFIF RGB→YCbCr, edge replication to whole MCUs,
//! chroma downsampling by box averaging, forward DCT and quantisation. MCU rows are
//! independent, so they run as parallel bands.
use alloc::vec;
use alloc::vec::Vec;

use swath_core::exec::for_each_band;
use swath_core::Executor;

use super::fdct;
use super::frame::Frame;
use super::options::{EncodeInput, InputColour};
use super::quant::Quant;

/// One block of quantised coefficients in zig-zag order.
pub(crate) type Block = [i16; 64];

/// Computes every block of the frame, MCU by MCU (see [`Frame`]).
pub(crate) fn coefficients<E: Executor + ?Sized>(
    exec: &E,
    input: &EncodeInput<'_>,
    frame: &Frame,
    quant: &Quant,
) -> Vec<Block> {
    let row_len = frame.mcux * frame.per_mcu;
    let mut blocks = vec![[0i16; 64]; row_len * frame.mcuy];
    let comps = frame.block_comps();
    for_each_band(
        exec,
        &mut blocks,
        row_len,
        exec.workers(),
        &|first, rows| {
            let mut planes = Planes::new(frame);
            for (r, row) in rows.chunks_mut(row_len).enumerate() {
                planes.fill(input, frame, first + r);
                planes.transform_row(frame, quant, &comps, row);
            }
        },
    );
    blocks
}

/// Level-shifted samples of one MCU row, full resolution, one plane per component.
struct Planes {
    stride: usize,
    rows: usize,
    data: Vec<Vec<f32>>,
}

impl Planes {
    fn new(frame: &Frame) -> Self {
        let stride = frame.mcux * 8 * frame.hmax;
        let rows = 8 * frame.vmax;
        Self {
            stride,
            rows,
            data: vec![vec![0.0; stride * rows]; frame.comps.len()],
        }
    }

    /// Converts the source rows of MCU row `mcu_row`, replicating the last column and row.
    fn fill(&mut self, input: &EncodeInput<'_>, frame: &Frame, mcu_row: usize) {
        let bands = input.colour.bands();
        let w = frame.width;
        for py in 0..self.rows {
            let y = (mcu_row * self.rows + py).min(frame.height - 1);
            let src = &input.pixels[y * w * bands..(y + 1) * w * bands];
            let at = py * self.stride;
            match input.colour {
                InputColour::Rgb => {
                    let [yp, cb, cr] = &mut self.data[..] else {
                        return;
                    };
                    let (yp, cb, cr) = (
                        &mut yp[at..at + w],
                        &mut cb[at..at + w],
                        &mut cr[at..at + w],
                    );
                    for (i, px) in src.chunks_exact(3).enumerate() {
                        let (r, g, b) = (f32::from(px[0]), f32::from(px[1]), f32::from(px[2]));
                        yp[i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                        cb[i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                        cr[i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
                    }
                }
                InputColour::Grey | InputColour::Cmyk => {
                    for (d, &s) in self.data[0][at..at + w].iter_mut().zip(src) {
                        *d = f32::from(s) - 128.0;
                    }
                }
            }
            for plane in &mut self.data {
                let last = plane[at + w - 1];
                plane[at + w..at + self.stride].fill(last);
            }
        }
    }

    /// Transforms and quantises every block of the MCU row into `out`.
    fn transform_row(&self, frame: &Frame, quant: &Quant, comps: &[usize], out: &mut [Block]) {
        let mut buf = [0.0f32; 64];
        for (mx, mcu) in out.chunks_mut(frame.per_mcu).enumerate() {
            let mut local = 0;
            for (b, block) in mcu.iter_mut().enumerate() {
                let c = comps[b];
                if b > 0 && comps[b - 1] != c {
                    local = 0;
                }
                let comp = frame.comps[c];
                let (bx, by) = (local % comp.h, local / comp.h);
                local += 1;
                let fx = frame.hmax / comp.h;
                let fy = frame.vmax / comp.v;
                let x0 = (mx * comp.h + bx) * 8;
                self.gather(c, x0, by * 8, fx, fy, &mut buf);
                fdct::forward(&mut buf);
                quant.quantise(comp.table, &buf, block);
            }
        }
    }

    /// Reads the 8×8 block at component coordinates (`x0`, `y0`), averaging `fx × fy` samples.
    #[inline(always)]
    fn gather(&self, c: usize, x0: usize, y0: usize, fx: usize, fy: usize, buf: &mut [f32; 64]) {
        let plane = &self.data[c];
        if fx == 1 && fy == 1 {
            for j in 0..8 {
                let at = (y0 + j) * self.stride + x0;
                buf[j * 8..j * 8 + 8].copy_from_slice(&plane[at..at + 8]);
            }
            return;
        }
        let norm = 1.0 / (fx * fy) as f32;
        for j in 0..8 {
            for i in 0..8 {
                let mut sum = 0.0;
                for dy in 0..fy {
                    let at = ((y0 + j) * fy + dy) * self.stride + (x0 + i) * fx;
                    sum += plane[at..at + fx].iter().sum::<f32>();
                }
                buf[j * 8 + i] = sum * norm;
            }
        }
    }
}
