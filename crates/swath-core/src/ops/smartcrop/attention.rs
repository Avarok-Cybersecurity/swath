//! Attention search: a saliency map (edge strength, saturation, skin tones) summed over every
//! candidate window with a summed-area table; the window with the largest sum wins (the first
//! in scan order on ties), and the centre of attention is the saliency-weighted centroid
//! inside it.
use alloc::vec;
use alloc::vec::Vec;

use crate::ops::pixel::default_max_alpha;
use crate::ops::sample::{dims, Sample};
use crate::{Image, Pixels};

/// (left, top, attention_x, attention_y) of the chosen `w × h` window.
pub(super) fn search(img: &Image, y: &[u8], w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (iw, ih, _) = dims(img);
    let s = saliency(img, y);
    let mut sat = vec![0f64; (iw + 1) * (ih + 1)];
    for r in 0..ih {
        let mut run = 0.0;
        for c in 0..iw {
            run += s[r * iw + c];
            sat[(r + 1) * (iw + 1) + c + 1] = sat[r * (iw + 1) + c + 1] + run;
        }
    }
    let sum = |x: usize, y: usize| {
        let at = |r: usize, c: usize| sat[r * (iw + 1) + c];
        at(y + h, x + w) - at(y, x + w) - at(y + h, x) + at(y, x)
    };
    let (mut best, mut bl, mut bt) = (f64::NEG_INFINITY, 0, 0);
    for t in 0..=ih - h {
        for l in 0..=iw - w {
            let v = sum(l, t);
            if v > best {
                (best, bl, bt) = (v, l, t);
            }
        }
    }
    let (mut mx, mut my, mut m) = (0.0, 0.0, 0.0);
    for r in bt..bt + h {
        for c in bl..bl + w {
            let v = s[r * iw + c];
            (mx, my, m) = (mx + v * c as f64, my + v * r as f64, m + v);
        }
    }
    let centre = |acc: f64, lo: usize, len: usize| {
        if m > 0.0 {
            libm::round(acc / m) as usize
        } else {
            lo + len / 2
        }
    };
    (bl, bt, centre(mx, bl, w), centre(my, bt, h))
}

/// Per-pixel saliency: |Laplacian| of the grey `y`, plus half the colour saturation, plus 128
/// on skin-like colours (Kovac et al. 2003 RGB rule).
fn saliency(img: &Image, y: &[u8]) -> Vec<f64> {
    let (iw, ih, b) = dims(img);
    let at = |x: usize, r: usize| y[r * iw + x] as f64;
    let mut s: Vec<f64> = (0..iw * ih)
        .map(|i| {
            let (x, r) = (i % iw, i / iw);
            let n = [
                (x.saturating_sub(1), r),
                ((x + 1).min(iw - 1), r),
                (x, r.saturating_sub(1)),
                (x, (r + 1).min(ih - 1)),
            ];
            (4.0 * at(x, r) - n.iter().map(|&(a, c)| at(a, c)).sum::<f64>()).abs()
        })
        .collect();
    if b >= 3 {
        let scale = 255.0 / default_max_alpha(img.interpretation);
        let mut add = |rgb: [f64; 3], v: &mut f64| {
            let [r, g, bl] = rgb.map(|c| c * scale);
            let (max, min) = (r.max(g).max(bl), r.min(g).min(bl));
            let skin = r > 95.0
                && g > 40.0
                && bl > 20.0
                && max - min > 15.0
                && (r - g).abs() > 15.0
                && r > g
                && r > bl;
            *v += 0.5 * (max - min) + if skin { 128.0 } else { 0.0 };
        };
        fn walk<T: Sample>(
            v: &[T],
            b: usize,
            s: &mut [f64],
            f: &mut impl FnMut([f64; 3], &mut f64),
        ) {
            for (p, o) in v.chunks_exact(b).zip(s.iter_mut()) {
                f([p[0].to_f64(), p[1].to_f64(), p[2].to_f64()], o);
            }
        }
        match img.pixels() {
            Pixels::U8(v) => walk(v, b, &mut s, &mut add),
            Pixels::U16(v) => walk(v, b, &mut s, &mut add),
            Pixels::F32(v) => walk(v, b, &mut s, &mut add),
            Pixels::F64(v) => walk(v, b, &mut s, &mut add),
        }
    }
    s
}
