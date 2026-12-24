//! Demand-driven rows: a chain of uchar operations evaluated a band of rows at a time, so no
//! intermediate image of the chain exists in full (docs/design/08-pipeline.md).
//!
//! A [`RowSource`] is a lazily computed image. Each worker asks it for a [`Cursor`], and the
//! cursor hands out bands of rows in increasing order: a computing stage keeps the rows it has
//! made in a small [`Window`], pulls what it needs from its own source's cursor, and computes
//! only rows it does not hold yet. Every row is a pure function of the source, so a band's
//! bytes do not depend on how the rows were split between cursors or executors.
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Debug;

use crate::exec::for_each_band;
use crate::Executor;

mod sources;
mod window;

pub use crate::ops::filter::ConvRows;
pub use crate::resample::ReduceRows;
pub use sources::{CropRows, ImageRows};
pub use window::Window;

/// Rows computed per step when a whole image is evaluated.
pub const BAND_ROWS: usize = 16;

/// A band of rows: row `y` (counted in the image, from `first`) is the `len` samples at
/// `(y - first) * stride + offset` of `data`.
#[derive(Clone, Copy, Debug)]
pub struct Rows<'a> {
    data: &'a [u8],
    first: usize,
    stride: usize,
    offset: usize,
    len: usize,
}

impl<'a> Rows<'a> {
    /// Rows `first ..` of `len` samples, `stride` apart in `data`, from `offset` on.
    pub fn new(data: &'a [u8], first: usize, stride: usize, offset: usize, len: usize) -> Self {
        Self {
            data,
            first,
            stride,
            offset,
            len,
        }
    }

    /// Row `y` of the image (it must be in the band).
    #[inline]
    pub fn row(&self, y: usize) -> &'a [u8] {
        let at = (y - self.first) * self.stride + self.offset;
        &self.data[at..at + self.len]
    }

    /// The samples the band lies in.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// The image row the band starts at.
    pub fn first(&self) -> usize {
        self.first
    }

    /// Distance between the starts of two rows in [`Rows::data`].
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Where the first row starts in [`Rows::data`].
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Samples per row.
    pub fn len(&self) -> usize {
        self.len
    }

    /// True for rows of no samples.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The same rows seen from `dy` image rows down and `dx` samples right, `len` samples wide,
    /// as a band that starts at row `y0` of the shifted image (row `y0 + dy` here, which the
    /// band holds). Rows above `y0 + dy` may lie above the shifted image, so they are skipped.
    fn shifted(self, y0: usize, dy: usize, dx: usize, len: usize) -> Self {
        let skip = y0 + dy - self.first;
        Self {
            first: y0,
            offset: self.offset + skip * self.stride + dx,
            len,
            ..self
        }
    }
}

/// A uchar image whose rows are computed when asked for.
pub trait RowSource: Send + Sync + Debug {
    /// Width in pixels.
    fn width(&self) -> usize;
    /// Height in pixels.
    fn height(&self) -> usize;
    /// Samples per pixel.
    fn bands(&self) -> usize;
    /// A reader for one worker.
    fn cursor(&self) -> Box<dyn Cursor + '_>;
    /// The `w × h` window at (`left`, `top`) as a source of its own kind, when it has a
    /// cheaper form than a [`CropRows`] over it (a decoded JPEG converts only the window).
    fn crop(&self, _left: usize, _top: usize, _w: usize, _h: usize) -> Option<Arc<dyn RowSource>> {
        None
    }
}

/// The `w × h` window of `src` at (`left`, `top`), which lies inside it
/// ([`crate::ops::geometry::check_window`]).
pub fn crop(
    src: Arc<dyn RowSource>,
    (left, top, w, h): (usize, usize, usize, usize),
) -> Arc<dyn RowSource> {
    src.crop(left, top, w, h)
        .unwrap_or_else(|| Arc::new(CropRows::new(src, left, top, w, h)))
}

/// Reads one [`RowSource`] in increasing row order.
pub trait Cursor {
    /// Rows `y0 .. y1` (`y0 < y1 <=` height). `y0` never decreases from one call to the next.
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_>;

    /// The same rows written into `out` (whole rows). Computing stages override it to compute
    /// straight into `out`, without keeping the rows.
    fn rows_into(&mut self, y0: usize, y1: usize, out: &mut [u8]) {
        let rows = self.rows(y0, y1);
        for (y, dst) in (y0..y1).zip(out.chunks_exact_mut(rows.len())) {
            dst.copy_from_slice(rows.row(y));
        }
    }
}

/// Samples per row of `src`.
pub fn row_len(src: &dyn RowSource) -> usize {
    src.width() * src.bands()
}

/// Every row of `src`, in parallel bands of `exec`.
pub fn materialise<E: Executor + ?Sized>(src: &dyn RowSource, exec: &E) -> Vec<u8> {
    let row = row_len(src);
    let mut out = vec![0u8; row * src.height()];
    let parts = 2 * exec.workers().max(1);
    for_each_band(exec, &mut out, row, parts, &|first, band| {
        let mut cursor = src.cursor();
        for (i, dst) in band.chunks_mut(BAND_ROWS * row).enumerate() {
            let y0 = first + i * BAND_ROWS;
            cursor.rows_into(y0, y0 + dst.len() / row, dst);
        }
    });
    out
}

#[cfg(test)]
mod tests;
