//! Shared helpers of the row-interface tests: options, executors, JPEGs, a strict source.
#![allow(dead_code)]

use std::sync::Arc;

use crate::enc_support::{options, photo, Reversed, Threads};
use swath_core::image::Metadata;
use swath_core::strip::{Cursor, RowSource, Rows};
use swath_core::{Executor, Image, Interpretation, Pixels, Sequential};
use swath_jpeg::enc::{encode, EncodeInput, InputColour, Subsample};
use swath_jpeg::{DecodeOptions, FailOn};

/// Lenient full decode; the limit is far above the test images (rationale: not under test).
pub fn dopts(scale_denom: u8) -> DecodeOptions {
    DecodeOptions {
        scale_denom,
        pixel_limit: 1 << 32,
        fail_on: FailOn::None,
    }
}

pub const EXECS: [&dyn Executor; 4] = [&Sequential, &Threads(3), &Reversed(5), &Threads(8)];

/// Reads every row of `src` in bands of `sizes` (cycled), each request reaching `back` rows
/// above the band, as a consumer with a halo does.
pub fn read_in_bands(src: &dyn RowSource, sizes: &[usize], back: usize) -> Vec<u8> {
    let (h, row) = (src.height(), src.width() * src.bands());
    let mut c = src.cursor();
    let (mut out, mut y, mut i, mut lo) = (Vec::new(), 0, 0, 0);
    while y < h {
        let y1 = (y + sizes[i % sizes.len()]).min(h);
        lo = y.saturating_sub(back).max(lo);
        let rows = c.rows(lo, y1);
        (y..y1).for_each(|r| out.extend_from_slice(&rows.row(r)[..row]));
        (y, i) = (y1, i + 1);
    }
    out
}

pub fn crop(
    px: &[u8],
    w: usize,
    bands: usize,
    (l, t, cw, ch): (usize, usize, usize, usize),
) -> Vec<u8> {
    let row = w * bands;
    (t..t + ch)
        .flat_map(|y| px[y * row + l * bands..y * row + (l + cw) * bands].to_vec())
        .collect()
}

pub fn jpegs() -> Vec<(String, Vec<u8>)> {
    let meta = Metadata::default();
    let mut out = Vec::new();
    for (w, h, colour, sub) in [
        (77, 45, InputColour::Rgb, Subsample::On),
        (64, 48, InputColour::Rgb, Subsample::Off),
        (9, 130, InputColour::Rgb, Subsample::On),
        (131, 37, InputColour::Grey, Subsample::Auto),
        (1, 1, InputColour::Rgb, Subsample::On),
    ] {
        let px = photo(w, h, colour.bands(), (w * h) as u32);
        let i = EncodeInput {
            width: w as u32,
            height: h as u32,
            colour,
            pixels: &px,
            meta: &meta,
        };
        let jpeg = encode(&i, &options(75, sub), &Sequential).expect("encode");
        out.push((format!("{w}x{h} {colour:?} {sub:?}"), jpeg));
    }
    // The bench photographs when fetched (bench/fetch-fixtures.mjs): 4:2:2 and 4:2:0.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/fixtures");
    for n in ["car-5472", "phone-4032"] {
        if let Ok(jpeg) = std::fs::read(dir.join(format!("{n}.jpg"))) {
            out.push((n.to_string(), jpeg));
        }
    }
    out
}

/// Hands out exactly the rows asked for, from its own buffer: a consumer that reads outside
/// its request finds nothing there (unlike an image read in place).
#[derive(Debug)]
pub struct Strict(pub Arc<dyn RowSource>);

pub struct StrictCursor<'a>(Box<dyn Cursor + 'a>, Vec<u8>, usize);

impl RowSource for Strict {
    fn width(&self) -> usize {
        self.0.width()
    }
    fn height(&self) -> usize {
        self.0.height()
    }
    fn bands(&self) -> usize {
        self.0.bands()
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let row = self.0.width() * self.0.bands();
        Box::new(StrictCursor(self.0.cursor(), Vec::new(), row))
    }
}

impl Cursor for StrictCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        self.1.resize((y1 - y0) * self.2, 0);
        self.0.rows_into(y0, y1, &mut self.1);
        Rows::new(&self.1, y0, self.2, 0, self.2)
    }
}

pub fn image(px: Vec<u8>, w: usize, h: usize, bands: usize) -> Arc<Image> {
    let img = Image::new(
        w as u32,
        h as u32,
        bands as u32,
        Interpretation::Multiband,
        Pixels::U8(px),
    );
    Arc::new(img.expect("image"))
}
