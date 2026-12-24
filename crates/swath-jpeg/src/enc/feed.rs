//! Where the encoder's samples come from: a slice of the whole image ([`EncodeInput`]), a
//! [`RowSource`] read one MCU row at a time ([`EncodeRows`]), so a fused pipeline never holds
//! the image it encodes (docs/design/08-pipeline.md), or the Y/Cb/Cr planes of a decoded JPEG
//! (`encode_planar`), which skip colour conversion both ways. The first two give each MCU row
//! the same rows.
use alloc::boxed::Box;

use swath_core::image::Metadata;
use swath_core::strip::{Cursor, RowSource, Rows};

use crate::dec::CompView;

use super::frame::Frame;
use super::options::{EncodeInput, EncodeRows, InputColour};

/// The samples behind a [`Source`].
#[derive(Clone, Copy)]
enum Feed<'a> {
    Slice(&'a [u8]),
    Rows(&'a dyn RowSource),
    Planes(&'a [CompView<'a>]),
}

/// A checked encoder input.
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) colour: InputColour,
    pub(crate) meta: &'a Metadata,
    feed: Feed<'a>,
}

impl<'a> Source<'a> {
    pub(crate) fn slice(i: &EncodeInput<'a>) -> Self {
        Self {
            width: i.width,
            height: i.height,
            colour: i.colour,
            meta: i.meta,
            feed: Feed::Slice(i.pixels),
        }
    }

    pub(crate) fn rows(i: &EncodeRows<'a>) -> Self {
        Self {
            width: i.source.width() as u32,
            height: i.source.height() as u32,
            colour: i.colour,
            meta: i.meta,
            feed: Feed::Rows(i.source),
        }
    }

    /// The planes of a decoded image of `width × height`, 1 (grey) or 3 (Y, Cb, Cr), whose
    /// sampling the frame takes (see `planes::fits`).
    pub(crate) fn planes(
        width: u32,
        height: u32,
        comps: &'a [CompView<'a>],
        meta: &'a Metadata,
    ) -> Self {
        let colour = if comps.len() == 1 {
            InputColour::Grey
        } else {
            InputColour::Rgb
        };
        Self {
            width,
            height,
            colour,
            meta,
            feed: Feed::Planes(comps),
        }
    }

    /// A reader for one job, which reads MCU rows in increasing order.
    pub(crate) fn reader(&self) -> Reader<'a> {
        match self.feed {
            Feed::Slice(px) => Reader::Slice(px, self.width as usize * self.colour.bands()),
            Feed::Rows(src) => Reader::Rows(src.cursor()),
            Feed::Planes(comps) => Reader::Planes(comps),
        }
    }
}

/// Reads the rows of MCU rows.
pub(crate) enum Reader<'a> {
    Slice(&'a [u8], usize),
    Rows(Box<dyn Cursor + 'a>),
    Planes(&'a [CompView<'a>]),
}

/// What one MCU row is made from.
pub(crate) enum Mcu<'a> {
    /// Pixel rows (the rows below the image are not there: the caller repeats the last).
    Rows(Rows<'a>),
    /// The component planes, read where the MCU row needs them.
    Planes(&'a [CompView<'a>]),
}

impl Reader<'_> {
    /// The samples of MCU row `r`.
    pub(crate) fn mcu_row(&mut self, frame: &Frame, r: usize) -> Mcu<'_> {
        match self {
            Reader::Slice(px, row) => Mcu::Rows(Rows::new(px, 0, *row, 0, *row)),
            Reader::Rows(c) => {
                let y0 = r * 8 * frame.vmax;
                Mcu::Rows(c.rows(y0, (y0 + 8 * frame.vmax).min(frame.height)))
            }
            Reader::Planes(comps) => Mcu::Planes(comps),
        }
    }
}
