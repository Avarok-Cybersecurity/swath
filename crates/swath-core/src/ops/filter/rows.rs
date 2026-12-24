//! `conv` as a [`RowSource`]: the uchar whole-number kernel of `conv_u8`, fed a band of source
//! rows (the output band plus the mask's halo) at a time (docs/design/08-pipeline.md).
use alloc::boxed::Box;
use alloc::sync::Arc;
use core::fmt;

use super::conv::narrow;
use super::conv_u8::{kernel, Ring, RowKernel};
use super::engine::{src_row, Geom};
use super::mask::Mask;
use crate::ops::Precision;
use crate::strip::{Cursor, RowSource, Rows, Window};
use crate::Error;

/// A convolved uchar source, computed a band at a time.
pub struct ConvRows {
    src: Arc<dyn RowSource>,
    kernel: Box<dyn RowKernel>,
    g: Geom,
    mh: usize,
}

impl fmt::Debug for ConvRows {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConvRows")
            .field("src", &self.src)
            .field("mask_height", &self.mh)
            .finish()
    }
}

impl ConvRows {
    /// [`conv`](crate::ops::conv) of `src`: its errors, at once. `Ok(None)` unless the
    /// operation takes the exact uchar kernel (integer precision, a whole-number mask whose
    /// sums fit, at most 64 taps); the caller then runs the whole-image operation.
    pub fn new(
        src: Arc<dyn RowSource>,
        mask: &Mask,
        precision: Precision,
    ) -> Result<Option<Self>, Error> {
        if precision == Precision::Approximate {
            return Err(Error::new(
                "conv",
                "approximate precision is not implemented",
            ));
        }
        let g = Geom {
            w: src.width(),
            h: src.height(),
            b: src.bands(),
        };
        let found = (precision == Precision::Integer)
            .then(|| narrow(mask))
            .flatten()
            .and_then(|(coeffs, arith)| kernel(g, mask.width(), &coeffs, arith));
        Ok(found.map(|kernel| Self {
            src,
            kernel,
            g,
            mh: mask.coeffs().len() / mask.width(),
        }))
    }
}

/// What a conv cursor computes with.
struct Strips<'a> {
    up: Box<dyn Cursor + 'a>,
    conv: &'a ConvRows,
    ring: Ring,
}

impl Strips<'_> {
    /// Output rows `r0 ..` into `out` (whole rows), from the source rows their taps reach.
    fn compute(&mut self, r0: usize, out: &mut [u8]) {
        let (g, mh) = (self.conv.g, self.conv.mh);
        let last = r0 + out.len() / (g.w * g.b) - 1;
        let lo = src_row(r0, 0, mh / 2, g.h);
        let hi = src_row(last, mh - 1, mh / 2, g.h) + 1;
        let rows = self.up.rows(lo, hi);
        let ring = &mut self.ring;
        self.conv.kernel.rows(ring, r0, &|sy| rows.row(sy), out);
    }
}

struct ConvCursor<'a> {
    k: Strips<'a>,
    win: Window,
}

impl Cursor for ConvCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        let k = &mut self.k;
        self.win.get(y0, y1, |r0, out| k.compute(r0, out))
    }

    fn rows_into(&mut self, y0: usize, _y1: usize, out: &mut [u8]) {
        self.k.compute(y0, out);
    }
}

impl RowSource for ConvRows {
    fn width(&self) -> usize {
        self.g.w
    }
    fn height(&self) -> usize {
        self.g.h
    }
    fn bands(&self) -> usize {
        self.g.b
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        Box::new(ConvCursor {
            k: Strips {
                up: self.src.cursor(),
                conv: self,
                ring: self.kernel.ring(),
            },
            win: Window::new(self.g.w * self.g.b),
        })
    }
}
