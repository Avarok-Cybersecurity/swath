//! The sizing rules of `thumbnail` (02 §1–§3), as pure functions.
use super::super::axis::round_half_up;
use crate::Error;

/// Which way the box may be filled (reference enum `Size`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Shrink or enlarge.
    Both,
    /// Only enlarge (never shrink).
    Up,
    /// Only shrink (never enlarge).
    Down,
    /// Exactly the box, aspect ignored.
    Force,
}

/// Crop mode (reference enum `Interesting`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crop {
    /// Fit inside the box, no crop.
    None,
    /// Fill the box, keep the middle.
    Centre,
    /// Fill the box, keep the window of highest entropy (unsupported: the spec gives no rule).
    Entropy,
    /// Fill the box, keep the most salient window (unsupported: the spec gives no rule).
    Attention,
    /// Fill the box, keep the left / top.
    Low,
    /// Fill the box, keep the right / bottom.
    High,
    /// Combination mode (unsupported: untested in the spec).
    All,
}

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub left: u32,
    /// Top edge.
    pub top: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// What to make. Every field is explicit (no defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbnailRequest<'a> {
    /// Stored source width (before orientation).
    pub width: u32,
    /// Stored source height.
    pub height: u32,
    /// EXIF orientation 1..=8 (`None` = 1).
    pub orientation: Option<u8>,
    /// Ignore the orientation.
    pub no_rotate: bool,
    /// Box width, >= 1.
    pub box_width: u32,
    /// Box height; `None` makes the box `box_width × box_width` (02 §1).
    pub box_height: Option<u32>,
    /// Size mode.
    pub size: Size,
    /// Crop mode.
    pub crop: Crop,
    /// Shrink factors the loader can apply while decoding (JPEG: `[1, 2, 4, 8]`; none: `[]`).
    pub load_shrinks: &'a [u32],
    /// Reduce in linear light; disables shrink-on-load (02 §3).
    pub linear: bool,
}

/// The decisions. Sizes before `rotate` are in stored orientation, after it in display one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbnailPlan {
    /// Factor the loader should decode at (1 = full size).
    pub load_shrink: u32,
    /// Size the loader delivers: `floor(W / s) × floor(H / s)`.
    pub loaded: (u32, u32),
    /// Horizontal `resize` scale applied to the loaded image (stored orientation).
    pub hscale: f64,
    /// Vertical `resize` scale.
    pub vscale: f64,
    /// Size after `resize`, stored orientation.
    pub resized: (u32, u32),
    /// Orientation to apply after resizing (1 = none).
    pub rotate: u8,
    /// Window to keep after rotating, display orientation; `None` keeps everything.
    pub crop: Option<Rect>,
    /// Final display size.
    pub output: (u32, u32),
}

/// The size `resize` gives an axis of `n` samples at `scale` (03 §1).
fn resized_len(n: u32, scale: f64) -> u32 {
    (round_half_up(f64::from(n) * scale) as u32).max(1)
}

/// `scale`, moved by the fewest ulps needed for `resize` to give exactly `target` samples
/// ("per-axis scales are chosen so that the final size is exactly step 4's size", 02 §3).
/// `1 / f` in double can land just below a tie: 10x5 into 99 has `5 · 9.9 = 49.4999…`, where
/// the output height, `5 / f`, is exactly 49.5 → 50.
fn reaching(n: u32, scale: f64, target: u32) -> Result<f64, Error> {
    const MAX_ULPS: usize = 64;
    // Neighbouring doubles by bit pattern (`f64::next_up` needs Rust 1.86; MSRV is 1.85).
    // Valid for the positive finite scales a plan has.
    let mut s = scale;
    for _ in 0..MAX_ULPS {
        if !(s.is_finite() && s > 0.0) {
            break;
        }
        match resized_len(n, s).cmp(&target) {
            core::cmp::Ordering::Equal => return Ok(s),
            core::cmp::Ordering::Less => s = f64::from_bits(s.to_bits() + 1),
            core::cmp::Ordering::Greater => s = f64::from_bits(s.to_bits() - 1),
        }
    }
    Err(Error::new(
        "thumbnail",
        "no resize scale reaches the planned size",
    ))
}

fn swaps(orientation: u8) -> bool {
    (5..=8).contains(&orientation)
}

/// Plans a thumbnail (02 §1–§3). Errors for zero sizes, an orientation outside 1..=8 and the
/// crop modes the spec leaves undefined (`Entropy`, `Attention`, `All`).
pub fn plan(req: &ThumbnailRequest<'_>) -> Result<ThumbnailPlan, Error> {
    let box_h = req.box_height.unwrap_or(req.box_width);
    if req.width == 0 || req.height == 0 || req.box_width == 0 || box_h == 0 {
        return Err(Error::new("thumbnail", "parameter width not set"));
    }
    if matches!(req.crop, Crop::Entropy | Crop::Attention | Crop::All) {
        return Err(Error::new("thumbnail", "crop mode unsupported"));
    }
    let orientation = if req.no_rotate {
        1
    } else {
        req.orientation.unwrap_or(1)
    };
    if !(1..=8).contains(&orientation) {
        return Err(Error::new("thumbnail", "bad orientation"));
    }
    let swap = swaps(orientation);
    let (dw, dh) = if swap {
        (req.height, req.width)
    } else {
        (req.width, req.height)
    };
    let (w, h) = (dw as f64, dh as f64);
    let (hs, vs) = (w / req.box_width as f64, h / box_h as f64);
    // Display-orientation shrink factors per axis and the output before cropping.
    let (fx, fy, f_load) = if req.size == Size::Force {
        (hs, vs, hs.min(vs))
    } else {
        let mut f = if req.crop == Crop::None {
            hs.max(vs)
        } else {
            hs.min(vs)
        };
        match req.size {
            Size::Down => f = f.max(1.0),
            Size::Up => f = f.min(1.0),
            _ => {}
        }
        (f, f, f)
    };
    let out_w = (round_half_up(w / fx) as u32).max(1);
    let out_h = (round_half_up(h / fy) as u32).max(1);
    let (out_w, out_h) = if req.size == Size::Force {
        (req.box_width, box_h)
    } else {
        (out_w, out_h)
    };
    let s = if req.linear {
        1
    } else {
        load_shrink(req.load_shrinks, f_load)
    };
    let loaded = (req.width / s, req.height / s);
    if loaded.0 == 0 || loaded.1 == 0 {
        return Err(Error::new("thumbnail", "shrink-on-load leaves nothing"));
    }
    let (rw, rh) = if swap { (out_h, out_w) } else { (out_w, out_h) };
    // The residual scales are 1 / f on the loaded grid, so the vertical scale of a fitted
    // thumbnail equals the horizontal one (not out_h / H).
    let (sx, sy) = if swap { (fy, fx) } else { (fx, fy) };
    let hscale = reaching(loaded.0, req.width as f64 / (sx * loaded.0 as f64), rw)?;
    let vscale = reaching(loaded.1, req.height as f64 / (sy * loaded.1 as f64), rh)?;
    let crop = crop_window(req.crop, (out_w, out_h), (req.box_width, box_h));
    let output = crop.map_or((out_w, out_h), |r| (r.width, r.height));
    Ok(ThumbnailPlan {
        load_shrink: s,
        loaded,
        hscale,
        vscale,
        resized: (rw, rh),
        rotate: orientation,
        crop,
        output,
    })
}

/// Largest available factor `s` with `s <= f / 2`, so that at least a 2× residual reduce is
/// left (02 §3); 1 when none qualifies.
pub(crate) fn load_shrink(available: &[u32], f: f64) -> u32 {
    available
        .iter()
        .copied()
        .filter(|&s| s >= 1 && s as f64 <= f / 2.0)
        .max()
        .unwrap_or(1)
}

fn crop_window(mode: Crop, (w, h): (u32, u32), (bw, bh): (u32, u32)) -> Option<Rect> {
    let (cw, ch) = (w.min(bw), h.min(bh));
    let place = |len: u32, keep: u32| match mode {
        Crop::Low => 0,
        Crop::High => len - keep,
        _ => (len - keep) / 2,
    };
    match mode {
        Crop::None => None,
        _ => Some(Rect {
            left: place(w, cw),
            top: place(h, ch),
            width: cw,
            height: ch,
        }),
    }
}
