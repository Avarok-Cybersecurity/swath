//! Single-pass decoding of a sequential, single-scan image: each block goes through the inverse
//! DCT as soon as it is decoded, while it is still in cache, and no coefficient planes are
//! allocated. The samples are those of the two-pass path: the same transform of the same
//! coefficients, a block cut short by damaged data included, and zero coefficients for the
//! blocks never reached.
//!
//! (Measured and rejected: converting each finished row of MCUs to RGB straight away, which
//! slows the entropy decoder more than it saves; and keeping the transform out of line.)
use super::idct::idct;
use super::render::Planes;
use super::sink::Sink;

/// Transforms each decoded block into its place in `planes`.
pub(crate) struct PixelSink<'a> {
    planes: &'a mut Planes,
    quant: &'a [[i32; 64]],
    blk: [i16; 64],
}

impl<'a> PixelSink<'a> {
    pub(crate) fn new(planes: &'a mut Planes, quant: &'a [[i32; 64]]) -> Self {
        Self {
            planes,
            quant,
            blk: [0; 64],
        }
    }

    fn in_plane(&self, comp: usize, at: usize) -> bool {
        let p = &self.planes;
        p.data.get(comp).is_some_and(|d| {
            let n = p.plans[comp].n;
            at < d.len() / (n * n)
        })
    }
}

/// The inverse DCT of `blk` into the place of block `at` of component `comp`.
#[inline(always)]
fn write(p: &mut Planes, quant: &[[i32; 64]], comp: usize, at: usize, blk: &[i16; 64]) {
    let (Some(data), Some(q)) = (p.data.get_mut(comp), quant.get(comp)) else {
        return;
    };
    let (bw, stride, n) = (p.bw[comp], p.stride[comp], p.plans[comp].n);
    let (bx, by) = (at % bw, at / bw);
    if let Some(out) = data.get_mut(by * n * stride + bx * n..) {
        idct(n, blk, q, out, stride);
    }
}

impl Sink for PixelSink<'_> {
    #[inline(always)]
    fn block(&mut self, comp: usize, at: usize) -> Option<&mut [i16; 64]> {
        if !self.in_plane(comp, at) {
            return None;
        }
        self.blk = [0; 64];
        Some(&mut self.blk)
    }

    #[inline(always)]
    fn done(&mut self, comp: usize, at: usize) {
        write(self.planes, self.quant, comp, at, &self.blk);
    }

    fn missing(&mut self, comp: usize, at: usize) {
        write(self.planes, self.quant, comp, at, &[0; 64]);
    }
}
