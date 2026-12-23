//! HSV as the reference stores it: three uchar bands, hue scaled to 0..255 (measured).

/// sRGB codes (0..=255) → (H, S, V), each truncated: H = hue° · 255 / 360,
/// S = (max − min) / max · 255, V = max.
pub fn rgb_to_hsv(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let s = if max > 0.0 { d / max * 255.0 } else { 0.0 };
    let mut h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d)
    } else if max == g {
        60.0 * ((b - r) / d) + 120.0
    } else {
        60.0 * ((r - g) / d) + 240.0
    };
    if h < 0.0 {
        h += 360.0;
    }
    [h * 255.0 / 360.0, s, max]
}

/// (H, S, V) as stored → sRGB codes, by the standard hexcone sectors.
pub fn hsv_to_rgb(hsv: [f64; 3]) -> [f64; 3] {
    let (h, s, v) = (hsv[0] * 360.0 / 255.0 / 60.0, hsv[1] / 255.0, hsv[2]);
    let sector = libm::floor(h);
    let fr = h - sector;
    let (p, q, t) = (
        v * (1.0 - s),
        v * (1.0 - s * fr),
        v * (1.0 - s * (1.0 - fr)),
    );
    match (sector as i64).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}
