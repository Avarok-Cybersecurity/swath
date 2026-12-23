//! Coefficients to pixels, in two band-parallel passes: inverse DCT of every component into a
//! sample plane (at the reduced size when scaling), then upsampling and colour conversion of
//! each output row. Jobs own disjoint output rows, so the executor cannot change the result.
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::colour::{convert, ColourModel};
use super::frame::Frame;
use super::geom::Coefs;
use super::idct::idct;
use super::upsample::{row, Plane};
use swath_core::exec::for_each_band;
use swath_core::{Executor, Job};

/// How one component is reconstructed: inverse DCT to `sx`×`sy` samples per block, then
/// upsampling by (`rx`, `ry`).
///
/// When scaling, a subsampled component is transformed at a larger (square) size instead of
/// being upsampled, as far as the scale and both sampling ratios allow: a 4:2:0 image at 1/2
/// gets 8×8 chroma and 4×4 luma and needs no upsampling, a 4:2:2 one keeps 4×4 chroma and a
/// horizontal 2:1 upsampling. At 1/8 the remaining upsampling replicates. All three choices were
/// measured against libvips' shrink-on-load output (black box, tests/vips_diff.rs: the
/// alternatives scored 44–52 dB, these 64–67 dB). At full size nothing changes: 8×8 blocks and
/// the triangle filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompPlan {
    pub(crate) sx: usize,
    pub(crate) sy: usize,
    pub(crate) rx: usize,
    pub(crate) ry: usize,
    /// Triangle filter for 2:1 ratios; replication when false (DC-only, 1/8 scale).
    pub(crate) fancy: bool,
}

impl CompPlan {
    pub(crate) fn new(frame: &Frame, c: usize, denom: u32) -> Self {
        let size = 8 / denom as usize;
        let comp = frame.comps[c];
        let (rx, ry) = (
            (frame.hmax / comp.h) as usize,
            (frame.vmax / comp.v) as usize,
        );
        let grow = |r: usize| {
            let mut k = 1;
            while size * k * 2 <= 8 && r % (k * 2) == 0 {
                k *= 2;
            }
            k
        };
        let k = grow(rx).min(grow(ry));
        Self {
            sx: size * k,
            sy: size * k,
            rx: rx / k,
            ry: ry / k,
            fancy: size > 1,
        }
    }

    /// Valid samples of the component's plane for an image of `w`×`h` at full size.
    fn valid(&self, frame: &Frame, c: usize) -> (usize, usize) {
        let comp = frame.comps[c];
        let w =
            (frame.width as usize * comp.h as usize * self.sx).div_ceil(frame.hmax as usize * 8);
        let h =
            (frame.height as usize * comp.v as usize * self.sy).div_ceil(frame.vmax as usize * 8);
        (w, h)
    }
}

/// Decoded component planes.
pub(crate) struct Planes {
    data: Vec<Vec<u8>>,
    stride: Vec<usize>,
    valid: Vec<(usize, usize)>,
    plans: Vec<CompPlan>,
}

/// Runs the inverse DCT of every block of every component, in bands of block rows.
pub(crate) fn idct_planes<E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    coefs: &Coefs,
    quant: &[[f32; 64]],
    denom: u32,
) -> Planes {
    let n = frame.comps.len();
    let plans: Vec<CompPlan> = (0..n).map(|c| CompPlan::new(frame, c, denom)).collect();
    let stride: Vec<usize> = (0..n).map(|c| coefs.bw[c] * plans[c].sx).collect();
    let mut data: Vec<Vec<u8>> = (0..n)
        .map(|c| vec![0u8; stride[c] * coefs.bh[c] * plans[c].sy])
        .collect();
    let parts = 2 * exec.workers().max(1);
    let mut jobs: Vec<Job<'_>> = Vec::new();
    for (c, plane) in data.iter_mut().enumerate() {
        let (bw, bh, stride, CompPlan { sx, sy, .. }) =
            (coefs.bw[c], coefs.bh[c], stride[c], plans[c]);
        let strip = stride * sy;
        let per = bh.div_ceil(parts).max(1);
        let (blocks, q) = (&coefs.planes[c], &quant[c]);
        for (j, chunk) in plane.chunks_mut(strip * per).enumerate() {
            jobs.push(Box::new(move || {
                for (r, s) in chunk.chunks_mut(strip).enumerate() {
                    let by = j * per + r;
                    for bx in 0..bw {
                        idct(sx, sy, &blocks[by * bw + bx], q, &mut s[bx * sx..], stride);
                    }
                }
            }));
        }
    }
    exec.run(jobs);
    let valid = (0..n).map(|c| plans[c].valid(frame, c)).collect();
    Planes {
        data,
        stride,
        valid,
        plans,
    }
}

/// What [`assemble`] produces.
pub(crate) struct Layout {
    pub(crate) model: ColourModel,
    pub(crate) invert: bool,
    pub(crate) denom: u32,
    pub(crate) out_w: usize,
    pub(crate) out_h: usize,
}

/// Upsamples and converts every output row.
pub(crate) fn assemble<E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    planes: &Planes,
    l: &Layout,
) -> Vec<u8> {
    let bands = l.model.bands();
    let full_w = (frame.width as usize).div_ceil(l.denom as usize);
    let n = frame.comps.len();
    let plans = &planes.plans;
    let views: Vec<Plane<'_>> = (0..n)
        .map(|c| Plane {
            data: &planes.data[c],
            stride: planes.stride[c],
            w: planes.valid[c].0,
            h: planes.valid[c].1,
        })
        .collect();
    let max_w = planes.valid.iter().map(|v| v.0).max().unwrap_or(1);
    let row_len = l.out_w * bands;
    let mut out = vec![0u8; row_len * l.out_h];
    for_each_band(
        exec,
        &mut out,
        row_len,
        2 * exec.workers().max(1),
        &|first, rows| {
            let mut bufs = vec![vec![0u8; full_w]; n];
            let mut tmp = vec![0u16; max_w];
            for (i, orow) in rows.chunks_mut(row_len).enumerate() {
                for c in 0..n {
                    row(
                        &views[c],
                        plans[c].rx,
                        plans[c].ry,
                        plans[c].fancy,
                        first + i,
                        &mut bufs[c],
                        &mut tmp,
                    );
                }
                let mut refs: [&[u8]; 4] = [&[]; 4];
                for (r, b) in refs.iter_mut().zip(&bufs) {
                    *r = b;
                }
                convert(l.model, &refs[..n], orow, l.invert);
            }
        },
    );
    out
}
