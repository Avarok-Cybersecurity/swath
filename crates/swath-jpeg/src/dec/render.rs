//! Coefficients to pixels, in two band-parallel passes: inverse DCT of every component into a
//! sample plane (at the reduced size when scaling), then upsampling and colour conversion of
//! each output row. Jobs own disjoint output rows, so the executor cannot change the result.
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::frame::Frame;
use super::geom::{CoefPlane, Coefs};
use super::idct::{dc_sample, idct};
use swath_core::{Executor, Job};

/// How one component is reconstructed: inverse DCT to `n`×`n` samples per block, then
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
    pub(crate) n: usize,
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
            n: size * k,
            rx: rx / k,
            ry: ry / k,
            fancy: size > 1,
        }
    }

    /// Whether the component is reconstructed from its DC coefficients alone (1×1 samples).
    pub(crate) fn dc_only(&self) -> bool {
        self.n == 1
    }

    /// Valid samples of the component's plane for an image of `w`×`h` at full size.
    fn valid(&self, frame: &Frame, c: usize) -> (usize, usize) {
        let comp = frame.comps[c];
        let w = (frame.width as usize * comp.h as usize * self.n).div_ceil(frame.hmax as usize * 8);
        let h =
            (frame.height as usize * comp.v as usize * self.n).div_ceil(frame.vmax as usize * 8);
        (w, h)
    }
}

/// Decoded component planes: whole blocks of `plans[c].n`² samples, `bw[c]` blocks per row.
pub(crate) struct Planes {
    pub(crate) data: Vec<Vec<u8>>,
    pub(crate) stride: Vec<usize>,
    pub(crate) bw: Vec<usize>,
    pub(crate) valid: Vec<(usize, usize)>,
    pub(crate) plans: Vec<CompPlan>,
}

impl Planes {
    /// Zeroed planes for every component of `frame` at scale `1/denom`.
    pub(crate) fn new(frame: &Frame, denom: u32) -> Self {
        let n = frame.comps.len();
        let plans: Vec<CompPlan> = (0..n).map(|c| CompPlan::new(frame, c, denom)).collect();
        let bw: Vec<usize> = (0..n).map(|c| frame.plane_bw(c)).collect();
        let stride: Vec<usize> = (0..n).map(|c| bw[c] * plans[c].n).collect();
        let data = (0..n)
            .map(|c| vec![0u8; stride[c] * frame.plane_bh(c) * plans[c].n])
            .collect();
        let valid = (0..n).map(|c| plans[c].valid(frame, c)).collect();
        Self {
            data,
            stride,
            bw,
            valid,
            plans,
        }
    }
}

/// Runs the inverse DCT of every block of every component into `planes`, in bands of block
/// rows.
pub(crate) fn idct_planes<E: Executor + ?Sized>(
    exec: &E,
    coefs: &Coefs,
    quant: &[[i32; 64]],
    planes: &mut Planes,
) {
    let parts = 2 * exec.workers().max(1);
    let mut jobs: Vec<Job<'_>> = Vec::new();
    for (c, plane) in planes.data.iter_mut().enumerate() {
        let (bw, bh, stride, size) = (
            coefs.bw[c],
            coefs.bh[c],
            planes.stride[c],
            planes.plans[c].n,
        );
        let strip = stride * size;
        let per = bh.div_ceil(parts).max(1);
        let (blocks, q) = (&coefs.planes[c], &quant[c]);
        for (j, chunk) in plane.chunks_mut(strip * per).enumerate() {
            jobs.push(Box::new(move || {
                for (r, s) in chunk.chunks_mut(strip).enumerate() {
                    let at = (j * per + r) * bw;
                    match blocks {
                        CoefPlane::Full(b) => {
                            for (bx, blk) in b[at..at + bw].iter().enumerate() {
                                idct(size, blk, q, &mut s[bx * size..], stride);
                            }
                        }
                        // Only for 1×1 samples (`CompPlan::dc_only`): one sample per block.
                        CoefPlane::Dc(d) => {
                            for (o, &dc) in s.iter_mut().zip(&d[at..at + bw]) {
                                *o = dc_sample(dc, q[0]);
                            }
                        }
                    }
                }
            }));
        }
    }
    exec.run(jobs);
}
