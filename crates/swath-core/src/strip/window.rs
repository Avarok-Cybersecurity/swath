//! The rows a computing stage keeps between two requests of its cursor.
use alloc::vec::Vec;

use super::Rows;

/// The rows a computing stage has made: `lo .. hi`, contiguous.
#[derive(Debug)]
pub struct Window {
    buf: Vec<u8>,
    lo: usize,
    hi: usize,
    row: usize,
}

impl Window {
    /// An empty window of rows of `row` samples.
    pub fn new(row: usize) -> Self {
        Self {
            buf: Vec::new(),
            lo: 0,
            hi: 0,
            row,
        }
    }

    /// Rows `y0 .. y1`: those already held are kept, `fill(first, out)` computes the others
    /// (whole rows from `first` on into `out`). Rows before `y0` are dropped.
    pub fn get(&mut self, y0: usize, y1: usize, fill: impl FnOnce(usize, &mut [u8])) -> Rows<'_> {
        let row = self.row;
        if y0 < self.lo || y0 >= self.hi {
            self.lo = y0;
            self.hi = y0;
        }
        let keep = (self.hi - y0) * row;
        let skip = (y0 - self.lo) * row;
        self.buf.copy_within(skip..skip + keep, 0);
        self.lo = y0;
        if y1 > self.hi {
            self.buf.resize((y1 - y0) * row, 0);
            fill(self.hi, &mut self.buf[keep..(y1 - y0) * row]);
            self.hi = y1;
        }
        Rows::new(&self.buf, self.lo, row, 0, row)
    }
}
