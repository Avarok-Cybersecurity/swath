//! A decoded JPEG before upsampling and colour conversion, and its rows on demand: a fused
//! pipeline reads the output rows a band at a time instead of the whole image
//! (docs/design/08-pipeline.md). The rows are those [`super::decode`] returns.
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use swath_core::image::{Interpretation, Metadata};
use swath_core::strip::{Cursor, RowSource, Rows, Window};
use swath_core::Executor;

use super::assemble::{assemble, Assembler, Layout, Scratch};
use super::colour::ColourModel;
use super::render::Planes;
use super::types::Decoded;

/// The sample planes of a decoded image, and what [`Decoded`] says about it.
pub struct Planar {
    /// Width in pixels (after scaling).
    pub width: u32,
    /// Height in pixels (after scaling).
    pub height: u32,
    /// 1 (grey), 3 (RGB) or 4 (CMYK).
    pub bands: u32,
    /// `BW`, `Srgb` or `Cmyk`.
    pub interpretation: Interpretation,
    /// Metadata from the application segments.
    pub meta: Metadata,
    /// As [`Decoded::truncated`].
    pub truncated: bool,
    /// As [`Decoded::progressive`].
    pub progressive: bool,
    /// As [`Decoded::parallel_scans`].
    pub parallel_scans: u32,
    pub(crate) planes: Planes,
    pub(crate) layout: Layout,
    pub(crate) full_w: usize,
}

impl fmt::Debug for Planar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Planar")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bands", &self.bands)
            .finish_non_exhaustive()
    }
}

impl Planar {
    /// Every output row at once, in parallel bands of `exec`.
    pub fn assemble<E: Executor + ?Sized>(self, exec: &E) -> Decoded {
        let pixels = assemble(exec, self.full_w, &self.planes, &self.layout);
        Decoded {
            width: self.width,
            height: self.height,
            bands: self.bands,
            interpretation: self.interpretation,
            pixels,
            meta: self.meta,
            truncated: self.truncated,
            progressive: self.progressive,
            parallel_scans: self.parallel_scans,
        }
    }
}

/// One component's stored samples (not level-shifted) and its subsampling: `rx × ry` output
/// pixels per sample.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompView<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) stride: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) rx: usize,
    pub(crate) ry: usize,
}

impl Planar {
    /// The Y plane of a grey image, or the Y, Cb, Cr planes of a JFIF YCbCr one, as stored;
    /// `None` for the other colour models, whose stored samples are not those planes.
    pub(crate) fn ycc(&self) -> Option<Vec<CompView<'_>>> {
        let wanted = match self.layout.model {
            ColourModel::Grey => 1,
            ColourModel::YCbCr => 3,
            _ => return None,
        };
        let p = &self.planes;
        (p.data.len() == wanted).then(|| {
            (0..wanted)
                .map(|c| CompView {
                    data: &p.data[c],
                    stride: p.stride[c],
                    w: p.valid[c].0,
                    h: p.valid[c].1,
                    rx: p.plans[c].rx,
                    ry: p.plans[c].ry,
                })
                .collect()
        })
    }
}

/// A `width × height` window of a [`Planar`] image at (`left`, `top`), as rows on demand.
#[derive(Debug)]
pub struct PlanarRows {
    planar: Arc<Planar>,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl PlanarRows {
    /// The whole image.
    pub fn new(planar: Arc<Planar>) -> Self {
        let (width, height) = (planar.width as usize, planar.height as usize);
        Self {
            planar,
            left: 0,
            top: 0,
            width,
            height,
        }
    }

    /// The `w × h` window at (`left`, `top`) of this one; the caller has checked that it lies
    /// inside (`swath_core::ops::geometry::check_window`).
    pub fn crop(&self, left: usize, top: usize, w: usize, h: usize) -> Self {
        Self {
            planar: Arc::clone(&self.planar),
            left: self.left + left,
            top: self.top + top,
            width: w,
            height: h,
        }
    }
}

struct PlanarCursor<'a> {
    asm: Assembler<'a>,
    scratch: Scratch,
    win: Window,
    window: (usize, usize, usize),
}

impl Cursor for PlanarCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        let Self {
            asm,
            scratch,
            win,
            window: (left, top, width),
        } = self;
        win.get(y0, y1, |r0, out| {
            asm.rows(r0 + *top, (*left, *width), out, scratch)
        })
    }

    fn rows_into(&mut self, y0: usize, _y1: usize, out: &mut [u8]) {
        let (left, top, width) = self.window;
        self.asm
            .rows(y0 + top, (left, width), out, &mut self.scratch);
    }
}

impl RowSource for PlanarRows {
    fn width(&self) -> usize {
        self.width
    }
    fn height(&self) -> usize {
        self.height
    }
    fn bands(&self) -> usize {
        self.planar.bands as usize
    }
    fn crop(&self, left: usize, top: usize, w: usize, h: usize) -> Option<Arc<dyn RowSource>> {
        Some(Arc::new(PlanarRows::crop(self, left, top, w, h)))
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let p = &*self.planar;
        let asm = Assembler::new(p.full_w, &p.planes, &p.layout);
        let scratch = asm.scratch();
        Box::new(PlanarCursor {
            asm,
            scratch,
            win: Window::new(self.width * p.bands as usize),
            window: (self.left, self.top, self.width),
        })
    }
}
