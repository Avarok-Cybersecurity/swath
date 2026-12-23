//! `smartcrop`: cut a window of the requested size where the image is most interesting.
mod attention;
mod entropy;

use alloc::vec::Vec;

use crate::ops::geometry::window;
use crate::ops::pixel::default_max_alpha;
use crate::ops::sample::{dims, Sample};
use crate::ops::Interesting;
use crate::{Error, Image, Pixels};

/// The result of [`smartcrop`].
#[derive(Clone, Debug, PartialEq)]
pub struct Smartcrop {
    /// The window.
    pub image: Image,
    /// Its left edge in the source.
    pub left: u32,
    /// Its top edge in the source.
    pub top: u32,
    /// Centre of attention found (`Attention` only; 0 otherwise).
    pub attention_x: i32,
    /// Centre of attention found (`Attention` only; 0 otherwise).
    pub attention_y: i32,
}

/// Cuts a `width × height` window chosen by `interesting`.
///
/// `None` and `Low` keep the top-left window, `High` the bottom-right, `Centre` the window at
/// `floor((W − w) / 2)`; `All` returns the whole image uncropped (all measured on the
/// reference). `Entropy` repeatedly drops the edge strip of lower Shannon entropy;
/// `Attention` maximises a saliency sum (edges, saturation, skin tones). Those two are swath's
/// own heuristics: the reference's exact choice is not specified (COMPAT).
///
/// Errors: `smartcrop: parameter width not set` (or `height`) below 1,
/// `smartcrop: bad extract area` when the window is larger than the image.
pub fn smartcrop(
    img: &Image,
    width: i32,
    height: i32,
    interesting: Interesting,
) -> Result<Smartcrop, Error> {
    let whole = |image: Image| Smartcrop {
        image,
        left: 0,
        top: 0,
        attention_x: 0,
        attention_y: 0,
    };
    if width < 1
        || height < 1
        || width as i64 > img.width() as i64
        || height as i64 > img.height() as i64
    {
        return window(img, 0, 0, width, height, "smartcrop").map(whole);
    }
    let (w, h) = (width as usize, height as usize);
    let (iw, ih, _) = dims(img);
    let (left, top, ax, ay) = match interesting {
        Interesting::All => return Ok(whole(img.clone())),
        Interesting::None | Interesting::Low => (0, 0, 0, 0),
        Interesting::Centre => ((iw - w) / 2, (ih - h) / 2, 0, 0),
        Interesting::High => (iw - w, ih - h, 0, 0),
        Interesting::Entropy => {
            let (l, t) = entropy::search(&luma(img), iw, ih, w, h);
            (l, t, 0, 0)
        }
        Interesting::Attention => attention::search(img, &luma(img), w, h),
    };
    let image = window(img, left as i32, top as i32, width, height, "smartcrop")?;
    Ok(Smartcrop {
        image,
        left: left as u32,
        top: top as u32,
        attention_x: ax as i32,
        attention_y: ay as i32,
    })
}

/// Luminance-like grey in 0..=255 per pixel: Rec. 709 weights on the code values of the first
/// three bands (or band 0 below three), scaled by the interpretation's range.
pub(crate) fn luma(img: &Image) -> Vec<u8> {
    fn go<T: Sample>(v: &[T], b: usize, scale: f64) -> Vec<u8> {
        v.chunks_exact(b)
            .map(|p| {
                let y = if b >= 3 {
                    0.2126 * p[0].to_f64() + 0.7152 * p[1].to_f64() + 0.0722 * p[2].to_f64()
                } else {
                    p[0].to_f64()
                };
                u8::round(y * scale)
            })
            .collect()
    }
    let b = img.bands() as usize;
    let scale = 255.0 / default_max_alpha(img.interpretation);
    match img.pixels() {
        Pixels::U8(v) => go(v, b, scale),
        Pixels::U16(v) => go(v, b, scale),
        Pixels::F32(v) => go(v, b, scale),
        Pixels::F64(v) => go(v, b, scale),
    }
}
