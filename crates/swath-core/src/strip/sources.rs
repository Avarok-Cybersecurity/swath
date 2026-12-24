//! Sources that compute nothing: an image in memory, and a window of another source.
use alloc::boxed::Box;
use alloc::sync::Arc;

use super::{Cursor, RowSource, Rows};
use crate::{Error, Image, Pixels};

/// A uchar image already in memory: its rows are read in place.
#[derive(Debug)]
pub struct ImageRows {
    image: Arc<Image>,
}

impl ImageRows {
    /// Rows of `image`, which must hold uchar samples.
    pub fn new(image: Arc<Image>) -> Result<Self, Error> {
        match image.pixels() {
            Pixels::U8(_) => Ok(Self { image }),
            _ => Err(Error::new("strip", "only uchar images are read as rows")),
        }
    }
}

struct InPlace<'a>(&'a [u8], usize);

impl Cursor for InPlace<'_> {
    fn rows(&mut self, _y0: usize, _y1: usize) -> Rows<'_> {
        Rows::new(self.0, 0, self.1, 0, self.1)
    }
}

impl RowSource for ImageRows {
    fn width(&self) -> usize {
        self.image.width() as usize
    }
    fn height(&self) -> usize {
        self.image.height() as usize
    }
    fn bands(&self) -> usize {
        self.image.bands() as usize
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let data = match self.image.pixels() {
            Pixels::U8(v) => &v[..],
            _ => &[],
        };
        Box::new(InPlace(data, self.image.row_len()))
    }
}

/// A `width × height` window of another source at (`left`, `top`), read without a copy.
#[derive(Debug)]
pub struct CropRows {
    src: Arc<dyn RowSource>,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl CropRows {
    /// The window; the caller has checked that it lies inside `src`
    /// ([`crate::ops::geometry::check_window`]).
    pub fn new(src: Arc<dyn RowSource>, left: usize, top: usize, w: usize, h: usize) -> Self {
        Self {
            src,
            left,
            top,
            width: w,
            height: h,
        }
    }
}

struct CropCursor<'a> {
    up: Box<dyn Cursor + 'a>,
    top: usize,
    dx: usize,
    len: usize,
}

impl Cursor for CropCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        let (top, dx, len) = (self.top, self.dx, self.len);
        self.up.rows(y0 + top, y1 + top).shifted(y0, top, dx, len)
    }
}

impl RowSource for CropRows {
    fn width(&self) -> usize {
        self.width
    }
    fn height(&self) -> usize {
        self.height
    }
    fn bands(&self) -> usize {
        self.src.bands()
    }
    fn crop(&self, left: usize, top: usize, w: usize, h: usize) -> Option<Arc<dyn RowSource>> {
        let (l, t) = (self.left + left, self.top + top);
        Some(Arc::new(CropRows::new(Arc::clone(&self.src), l, t, w, h)))
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let b = self.src.bands();
        Box::new(CropCursor {
            up: self.src.cursor(),
            top: self.top,
            dx: self.left * b,
            len: self.width * b,
        })
    }
}
