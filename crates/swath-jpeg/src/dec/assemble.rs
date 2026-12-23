//! Upsampling and colour conversion of the output rows from the sample planes, in band-parallel
//! jobs that own disjoint rows, so the executor cannot change the result.
use alloc::vec;
use alloc::vec::Vec;

use super::colour::{convert, ColourModel};
use super::frame::Frame;
use super::render::{CompPlan, Planes};
use super::upsample::{row, Plane};
use swath_core::exec::for_each_band;
use swath_core::Executor;

/// What [`assemble`] produces.
pub(crate) struct Layout {
    pub(crate) model: ColourModel,
    pub(crate) invert: bool,
    pub(crate) denom: u32,
    pub(crate) out_w: usize,
    pub(crate) out_h: usize,
}

/// Computes output rows from the sample planes.
pub(crate) struct Assembler<'a> {
    views: Vec<Plane<'a>>,
    plans: &'a [CompPlan],
    model: ColourModel,
    invert: bool,
    full_w: usize,
    max_w: usize,
    /// Output bytes per row.
    pub(crate) row_len: usize,
}

impl<'a> Assembler<'a> {
    pub(crate) fn new(frame: &Frame, planes: &'a Planes, l: &Layout) -> Self {
        let views = (0..planes.data.len())
            .map(|c| Plane {
                data: &planes.data[c],
                stride: planes.stride[c],
                w: planes.valid[c].0,
                h: planes.valid[c].1,
            })
            .collect();
        Self {
            views,
            plans: &planes.plans,
            model: l.model,
            invert: l.invert,
            full_w: (frame.width as usize).div_ceil(l.denom as usize),
            max_w: planes.valid.iter().map(|v| v.0).max().unwrap_or(1),
            row_len: l.out_w * l.model.bands(),
        }
    }

    /// Output rows `first..` into `out` (whole rows).
    pub(crate) fn rows(&self, first: usize, out: &mut [u8]) {
        let n = self.views.len();
        let mut bufs = vec![vec![0u8; self.full_w]; n];
        let mut tmp = vec![0u16; self.max_w];
        for (i, orow) in out.chunks_mut(self.row_len).enumerate() {
            for (c, (v, p)) in self.views.iter().zip(self.plans).enumerate() {
                row(v, p.rx, p.ry, p.fancy, first + i, &mut bufs[c], &mut tmp);
            }
            let mut refs: [&[u8]; 4] = [&[]; 4];
            for (r, b) in refs.iter_mut().zip(&bufs) {
                *r = b;
            }
            convert(self.model, &refs[..n], orow, self.invert);
        }
    }
}

/// Upsamples and converts every output row.
pub(crate) fn assemble<E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    planes: &Planes,
    l: &Layout,
) -> Vec<u8> {
    let a = Assembler::new(frame, planes, l);
    let mut out = vec![0u8; a.row_len * l.out_h];
    for_each_band(
        exec,
        &mut out,
        a.row_len,
        2 * exec.workers().max(1),
        &|first, rows| a.rows(first, rows),
    );
    out
}
