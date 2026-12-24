//! Where a sequential scan's decoded blocks go: the coefficient planes ([`CoefSink`]), or
//! straight through the inverse DCT into the sample planes ([`super::stream::PixelSink`]).
use super::geom::{CoefPlane, Coefs};

/// Receives the blocks of a sequential scan, in scan order.
pub(crate) trait Sink {
    /// The zeroed block to decode block `at` of component `comp` into, or `None` to skip it.
    fn block(&mut self, comp: usize, at: usize) -> Option<&mut [i16; 64]>;
    /// The block the last [`Sink::block`] gave is decoded (partly, when the data broke off in it).
    fn done(&mut self, comp: usize, at: usize);
    /// Block `at` of `comp` was never reached: the scan ended early. Its coefficients are zero.
    fn missing(&mut self, comp: usize, at: usize);
}

/// Stores blocks into coefficient planes; a DC-only plane keeps the DC coefficient alone.
pub(crate) struct CoefSink<'a> {
    coefs: &'a mut Coefs,
    /// Where blocks of DC-only planes are decoded; their AC coefficients are dropped there.
    scratch: [i16; 64],
}

impl<'a> CoefSink<'a> {
    pub(crate) fn new(coefs: &'a mut Coefs) -> Self {
        Self {
            coefs,
            scratch: [0; 64],
        }
    }
}

impl Sink for CoefSink<'_> {
    #[inline(always)]
    fn block(&mut self, comp: usize, at: usize) -> Option<&mut [i16; 64]> {
        match self.coefs.planes.get_mut(comp)? {
            CoefPlane::Full(p) => p.get_mut(at),
            CoefPlane::Dc(p) => (at < p.len()).then_some(&mut self.scratch),
        }
    }

    #[inline(always)]
    fn done(&mut self, comp: usize, at: usize) {
        if let Some(CoefPlane::Dc(p)) = self.coefs.planes.get_mut(comp) {
            if let Some(d) = p.get_mut(at) {
                *d = self.scratch[0];
            }
        }
    }

    fn missing(&mut self, _comp: usize, _at: usize) {}
}
