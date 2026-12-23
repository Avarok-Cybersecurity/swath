//! `embed` and `gravity`: place the image in a larger (or smaller) canvas.
use alloc::vec::Vec;

use crate::ops::sample::{dims, expand_vector, rebuild, Sample};
use crate::ops::{CompassDirection, Extend};
use crate::{Error, Image, Interpretation, Pixels};

/// Places `img` with its top-left corner at (`x`, `y`) of a `width × height` canvas, filling the
/// rest as `extend` says. `background` (length 1 or bands) is used only by
/// [`Extend::Background`]; integer formats truncate and clamp it.
///
/// Errors: `embed: parameter width not set` (or `height`) for sizes below 1;
/// `embed: bad dimensions` when black, white, background or copy extension would leave the
/// image wholly outside the canvas; `linear: vector must have 1 or N elements` for a background
/// of the wrong length.
pub fn embed(
    img: &Image,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    extend: Extend,
    background: &[f64],
) -> Result<Image, Error> {
    place(img, x, y, width, height, extend, background, "embed")
}

/// Places `img` in a `width × height` canvas at `direction`. Offsets are `(width − W) / 2`
/// truncated toward zero on a centred axis, 0 at the low edge and `width − W` at the high edge,
/// so a smaller canvas crops.
pub fn gravity(
    img: &Image,
    direction: CompassDirection,
    width: i32,
    height: i32,
    extend: Extend,
    background: &[f64],
) -> Result<Image, Error> {
    use CompassDirection as C;
    let (dw, dh) = (
        width as i64 - img.width() as i64,
        height as i64 - img.height() as i64,
    );
    let (fx, fy) = match direction {
        C::Centre => (1, 1),
        C::North => (1, 0),
        C::East => (2, 1),
        C::South => (1, 2),
        C::West => (0, 1),
        C::NorthEast => (2, 0),
        C::SouthEast => (2, 2),
        C::SouthWest => (0, 2),
        C::NorthWest => (0, 0),
    };
    let at = |d: i64, f: i64| (d * f / 2) as i32; // f = 1: Rust division truncates toward zero
    place(
        img,
        at(dw, fx),
        at(dh, fy),
        width,
        height,
        extend,
        background,
        "gravity",
    )
}

#[allow(clippy::too_many_arguments)]
fn place(
    img: &Image,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    extend: Extend,
    background: &[f64],
    domain: &'static str,
) -> Result<Image, Error> {
    if width < 1 {
        return Err(Error::new(domain, "parameter width not set"));
    }
    if height < 1 {
        return Err(Error::new(domain, "parameter height not set"));
    }
    let (w, h, b) = dims(img);
    let needs_overlap = !matches!(extend, Extend::Mirror | Extend::Repeat);
    let overlaps = (x as i64) < width as i64
        && (y as i64) < height as i64
        && x as i64 + w as i64 > 0
        && y as i64 + h as i64 > 0;
    if needs_overlap && !overlaps {
        return Err(Error::new("embed", "bad dimensions"));
    }
    let fill = fill_values(img, extend, background)?;
    let cols = index_map(x, width as usize, w, extend);
    let rows = index_map(y, height as usize, h, extend);
    let plan = Plan {
        cols: &cols,
        rows: &rows,
        w,
        b,
        fill: &fill,
    };
    let pixels = match img.pixels() {
        Pixels::U8(v) => Pixels::U8(plan.run(v)),
        Pixels::U16(v) => Pixels::U16(plan.run(v)),
        Pixels::F32(v) => Pixels::F32(plan.run(v)),
        Pixels::F64(v) => Pixels::F64(plan.run(v)),
    };
    rebuild(
        img,
        width as usize,
        height as usize,
        b,
        img.interpretation,
        pixels,
    )
}

/// The constant used outside the image, per band (empty for copy/repeat/mirror).
fn fill_values(img: &Image, extend: Extend, background: &[f64]) -> Result<Vec<f64>, Error> {
    let b = img.bands() as usize;
    let white = match img.pixels() {
        Pixels::U8(_) => 255.0,
        Pixels::U16(_) => 65535.0,
        _ if img.interpretation == Interpretation::Scrgb => 1.0,
        _ => 255.0,
    };
    Ok(match extend {
        Extend::Black => alloc::vec![0.0; b],
        Extend::White => alloc::vec![white; b],
        Extend::Background => expand_vector(background, b)?,
        Extend::Copy | Extend::Repeat | Extend::Mirror => Vec::new(),
    })
}

/// For each output coordinate, the source coordinate, or `None` for the fill value.
fn index_map(offset: i32, out_len: usize, n: usize, extend: Extend) -> Vec<Option<usize>> {
    let n_i = n as i64;
    (0..out_len as i64)
        .map(|o| {
            let rel = o - offset as i64;
            match extend {
                Extend::Copy => Some(rel.clamp(0, n_i - 1) as usize),
                Extend::Repeat => Some(rel.rem_euclid(n_i) as usize),
                Extend::Mirror => {
                    let m = rel.rem_euclid(2 * n_i);
                    Some(if m < n_i { m } else { 2 * n_i - 1 - m } as usize)
                }
                _ => (0..n_i).contains(&rel).then_some(rel as usize),
            }
        })
        .collect()
}

struct Plan<'a> {
    cols: &'a [Option<usize>],
    rows: &'a [Option<usize>],
    w: usize,
    b: usize,
    fill: &'a [f64],
}

impl Plan<'_> {
    fn run<T: Sample>(&self, src: &[T]) -> Vec<T> {
        let fill: Vec<T> = self.fill.iter().map(|&v| T::cast(v)).collect();
        let mut out = Vec::with_capacity(self.cols.len() * self.rows.len() * self.b);
        for row in self.rows {
            for col in self.cols {
                match (row, col) {
                    (Some(r), Some(c)) => {
                        let at = (r * self.w + c) * self.b;
                        out.extend_from_slice(&src[at..at + self.b]);
                    }
                    _ => out.extend_from_slice(&fill),
                }
            }
        }
        out
    }
}
