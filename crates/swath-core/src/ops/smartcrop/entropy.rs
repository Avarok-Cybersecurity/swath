//! Entropy search: shrink the window by dropping, at each step, the edge strip with the lower
//! Shannon entropy of its grey histogram (horizontally first, then vertically).

/// Top-left corner of the `w × h` window kept from the `iw × ih` grey image `y`.
pub(super) fn search(y: &[u8], iw: usize, ih: usize, w: usize, h: usize) -> (usize, usize) {
    let (mut l, mut cw) = (0, iw);
    while cw > w {
        let s = (cw - w).min((cw / 16).max(1));
        let left = entropy(y, iw, l, l + s, 0, ih);
        let right = entropy(y, iw, l + cw - s, l + cw, 0, ih);
        if left < right {
            l += s;
        }
        cw -= s;
    }
    let (mut t, mut ch) = (0, ih);
    while ch > h {
        let s = (ch - h).min((ch / 16).max(1));
        let top = entropy(y, iw, l, l + w, t, t + s);
        let bottom = entropy(y, iw, l, l + w, t + ch - s, t + ch);
        if top < bottom {
            t += s;
        }
        ch -= s;
    }
    (l, t)
}

/// Shannon entropy (bits) of the grey values in columns `x0..x1`, rows `y0..y1`.
fn entropy(y: &[u8], iw: usize, x0: usize, x1: usize, y0: usize, y1: usize) -> f64 {
    let mut hist = [0u32; 256];
    for row in y.chunks_exact(iw).skip(y0).take(y1 - y0) {
        for &v in &row[x0..x1] {
            hist[v as usize] += 1;
        }
    }
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    hist.iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / n;
            -p * libm::log2(p)
        })
        .sum()
}
