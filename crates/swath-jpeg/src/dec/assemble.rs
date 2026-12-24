//! Upsampling and colour conversion of the output rows from the sample planes, in band-parallel
//! jobs that own disjoint rows, so the executor cannot change the result.
use alloc::vec;
use alloc::vec::Vec;

use super::colour::{convert, ColourModel};
use super::render::{CompPlan, Planes};
use super::upsample::{row, Plane};
use swath_core::exec::for_each_band;
use swath_core::Executor;

/// What [`assemble`] produces.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub(crate) model: ColourModel,
    pub(crate) invert: bool,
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
    /// `full_w`: the scaled width rounded up, the samples each upsampled row has.
    pub(crate) fn new(full_w: usize, planes: &'a Planes, l: &Layout) -> Self {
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
            full_w,
            max_w: planes.valid.iter().map(|v| v.0).max().unwrap_or(1),
            row_len: l.out_w * l.model.bands(),
        }
    }

    /// Scratch rows for [`Assembler::rows`].
    pub(crate) fn scratch(&self) -> Scratch {
        Scratch {
            bufs: vec![vec![0u8; self.full_w]; self.views.len()],
            tmp: vec![0u16; self.max_w],
        }
    }

    /// Output rows `first..` into `out`, whole rows of `w` pixels from column `x0` on.
    pub(crate) fn rows(
        &self,
        first: usize,
        (x0, w): (usize, usize),
        out: &mut [u8],
        s: &mut Scratch,
    ) {
        let n = self.views.len();
        let bands = self.model.bands();
        for (i, orow) in out.chunks_mut(w * bands).enumerate() {
            for (c, (v, p)) in self.views.iter().zip(self.plans).enumerate() {
                row(
                    v,
                    p.rx,
                    p.ry,
                    p.fancy,
                    first + i,
                    &mut s.bufs[c],
                    &mut s.tmp,
                );
            }
            let mut refs: [&[u8]; 4] = [&[]; 4];
            for (r, b) in refs.iter_mut().zip(&s.bufs) {
                *r = &b[x0..x0 + w];
            }
            convert(self.model, &refs[..n], orow, self.invert);
        }
    }
}

/// Upsampled component rows, reused from one output row to the next.
pub(crate) struct Scratch {
    bufs: Vec<Vec<u8>>,
    tmp: Vec<u16>,
}

/// Upsamples and converts every output row.
pub(crate) fn assemble<E: Executor + ?Sized>(
    exec: &E,
    full_w: usize,
    planes: &Planes,
    l: &Layout,
) -> Vec<u8> {
    let a = Assembler::new(full_w, planes, l);
    let mut out = vec![0u8; a.row_len * l.out_h];
    for_each_band(
        exec,
        &mut out,
        a.row_len,
        2 * exec.workers().max(1),
        &|first, rows| a.rows(first, (0, l.out_w), rows, &mut a.scratch()),
    );
    out
}
