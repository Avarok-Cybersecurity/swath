//! MCU rows straight from a decoded JPEG's planes (`encode_planar`): Y, Cb and Cr are already
//! the encoder's components, so only the level shift, edge replication and, when the source
//! chroma is finer than the frame's, averaging down to 4:2:0 remain. The averaging is the RGB
//! path's: 2×2 boxes with the bias 1, 2 alternating, and for one axis pairs with the bias 0, 1
//! alternating (the IJG library's 2:1 rule).
use crate::dec::CompView;

use super::blocks::Strip;
use super::colour;
use super::frame::Frame;

/// Whether the frame of a `w × h` image (4:2:0 chroma when `chroma_420`) takes `comps` as its
/// components: Y at full resolution, chroma the same as the frame's or finer by 2 on either
/// axis or both, every plane the size its sampling gives.
pub(crate) fn fits(comps: &[CompView<'_>], w: usize, h: usize, chroma_420: bool) -> bool {
    let sized = |c: &CompView<'_>| (c.w, c.h) == (w.div_ceil(c.rx), h.div_ceil(c.ry));
    let full = |c: &CompView<'_>| (c.rx, c.ry) == (1, 1);
    match comps {
        [y] => full(y) && sized(y),
        [y, cb, cr] => {
            let r = (cb.rx, cb.ry);
            let takes = match chroma_420 {
                true => matches!(r, (1, 1) | (1, 2) | (2, 1) | (2, 2)),
                false => r == (1, 1),
            };
            full(y) && (cr.rx, cr.ry) == r && takes && comps.iter().all(sized)
        }
        _ => false,
    }
}

/// Level-shifts `n` samples of row `y` of `c` (the last row below the plane) into `out` and
/// replicates the last over the rest of `out`.
fn shift_row(c: &CompView<'_>, y: usize, n: usize, out: &mut [i16]) {
    let at = y.min(c.h - 1) * c.stride;
    colour::grey_row(&c.data[at..at + n], &mut out[..n]);
    colour::pad(out, n);
}

/// `(a + b + bias) >> 1` of the pairs `pair(x)`, the bias 0 then 1 alternately.
fn halve(out: &mut [i16], pair: impl Fn(usize) -> (i16, i16)) {
    for (x, o) in out.iter_mut().enumerate() {
        let (a, b) = pair(x);
        *o = (a + b + (x & 1) as i16) >> 1;
    }
}

impl Strip {
    /// Fills the planes of MCU row `m` from `comps` (which [`fits`] the frame).
    pub(super) fn fill_planes(&mut self, comps: &[CompView<'_>], frame: &Frame, m: usize) {
        let (w, h) = (frame.width, frame.height);
        let Strip { planes, full } = self;
        let [luma, chroma @ ..] = &mut planes[..] else {
            return;
        };
        for (j, row) in luma.data.chunks_exact_mut(luma.stride).enumerate() {
            shift_row(&comps[0], m * 8 * frame.vmax + j, w, row);
        }
        let (cw, ch) = (w.div_ceil(frame.hmax), h.div_ceil(frame.vmax));
        for (plane, (c, pair)) in chroma
            .iter_mut()
            .zip(comps[1..].iter().zip(full.chunks_mut(2)))
        {
            let [a, b] = pair else {
                return;
            };
            let stride = plane.stride;
            for (j, row) in plane.data.chunks_exact_mut(stride).enumerate() {
                let cy = m * 8 + j;
                if cy >= ch {
                    // Below the image: repeat the last chroma row, as the RGB path does.
                    continue;
                }
                match (frame.hmax, c.rx, c.ry) {
                    (1, ..) | (_, 2, 2) => shift_row(c, cy, cw, row),
                    (_, 1, 1) => {
                        shift_row(c, 2 * cy, w, a);
                        shift_row(c, 2 * cy + 1, w, b);
                        colour::downsample_2x2(a, b, row);
                    }
                    (_, 2, 1) => {
                        shift_row(c, 2 * cy, cw, a);
                        shift_row(c, 2 * cy + 1, cw, b);
                        halve(row, |x| (a[x], b[x]));
                    }
                    _ => {
                        shift_row(c, cy, w, a);
                        halve(row, |x| (a[2 * x], a[2 * x + 1]));
                    }
                }
            }
            let last = ch.saturating_sub(m * 8).min(8);
            if (1..8).contains(&last) {
                let src = (last - 1) * stride;
                for j in last..8 {
                    plane.data.copy_within(src..src + stride, j * stride);
                }
            }
        }
    }
}
