//! Sample rows to level-shifted component rows, in 16.16 fixed point: JFIF RGB→YCbCr
//! (JFIF 1.02 §7, the coefficients rounded to 5 places and scaled by 2^16 as in the IJG
//! library), and 2×2 chroma downsampling by box averaging with the alternating rounding bias
//! (1, 2, 1, 2, …) of that library. Every output is the component value minus 128.

/// `round(c · 2^16)` of the conversion coefficients.
const Y_R: i32 = 19595;
const Y_G: i32 = 38470;
const Y_B: i32 = 7471;
const CB_R: i32 = -11059;
const CB_G: i32 = -21709;
const CR_G: i32 = -27439;
const CR_B: i32 = -5329;
/// 0.5 · 2^16, the Cb weight of B and the Cr weight of R.
const HALF: i32 = 32768;

/// Converts the RGB pixels of `src` (3 samples each) into `y`, `cb`, `cr`, as many as
/// `y` is long. Y rounds half up; Cb and Cr round with a bias one less (`2^15 − 1`), so that
/// 255.5 cannot round up out of range.
#[inline(always)]
pub(crate) fn rgb_row(src: &[u8], y: &mut [i16], cb: &mut [i16], cr: &mut [i16]) {
    let n = y.len();
    let (src, cb, cr) = (&src[..3 * n], &mut cb[..n], &mut cr[..n]);
    // Indexed, not chunked: the compiler then loads 16 pixels at a time deinterleaved.
    for i in 0..n {
        let (r, g, b) = (src[3 * i], src[3 * i + 1], src[3 * i + 2]);
        let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
        y[i] = ((Y_R * r + Y_G * g + Y_B * b + HALF - (128 << 16)) >> 16) as i16;
        cb[i] = ((CB_R * r + CB_G * g + HALF * b + HALF - 1) >> 16) as i16;
        cr[i] = ((HALF * r + CR_G * g + CR_B * b + HALF - 1) >> 16) as i16;
    }
}

/// Level-shifts grey samples.
#[inline(always)]
pub(crate) fn grey_row(src: &[u8], y: &mut [i16]) {
    for (d, &s) in y.iter_mut().zip(src) {
        *d = i16::from(s) - 128;
    }
}

/// Replicates the sample at `width − 1` over the rest of `row`.
#[inline(always)]
pub(crate) fn pad(row: &mut [i16], width: usize) {
    let last = row[width - 1];
    row[width..].fill(last);
}

/// Averages each 2×2 group of rows `a`, `b` (centred) into `out`, bias 1 then 2 alternately:
/// `(Σ + bias) >> 2`. The centring commutes with it, since 4 · 128 is a multiple of 4.
#[inline(always)]
pub(crate) fn downsample_2x2(a: &[i16], b: &[i16], out: &mut [i16]) {
    let quads = a.chunks_exact(4).zip(b.chunks_exact(4));
    for (o, (a, b)) in out.chunks_exact_mut(2).zip(quads) {
        o[0] = (a[0] + a[1] + b[0] + b[1] + 1) >> 2;
        o[1] = (a[2] + a[3] + b[2] + b[3] + 2) >> 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(r: u8, g: u8, b: u8) -> (i16, i16, i16) {
        let (mut y, mut cb, mut cr) = ([0i16], [0i16], [0i16]);
        rgb_row(&[r, g, b], &mut y, &mut cb, &mut cr);
        (y[0] + 128, cb[0] + 128, cr[0] + 128)
    }

    #[test]
    fn primaries_and_extremes_match_jfif() {
        assert_eq!(one(0, 0, 0), (0, 128, 128));
        assert_eq!(one(255, 255, 255), (255, 128, 128));
        // Red: 76.2, 85.0, 255.5; blue: 29.1, 255.5, 107.3 by the JFIF formulas.
        assert_eq!(one(255, 0, 0), (76, 85, 255));
        assert_eq!(one(0, 0, 255), (29, 255, 107));
    }

    #[test]
    fn downsampling_alternates_the_rounding_bias() {
        let mut out = [0i16; 4];
        downsample_2x2(
            &[0, 1, 0, 1, 1, 1, 0, 0],
            &[0, 0, 0, 0, 0, 0, 0, 1],
            &mut out,
        );
        assert_eq!(out, [0, 0, 0, 0]);
        downsample_2x2(
            &[1, 1, 1, 1, 1, 1, 1, 1],
            &[0, 0, 0, 0, -1, 0, 0, 0],
            &mut out,
        );
        assert_eq!(out, [0, 1, 0, 1]);
        downsample_2x2(&[-128; 8], &[-128; 8], &mut out);
        assert_eq!(out, [-128; 4]);
    }

    #[test]
    fn pads_by_replicating_the_last_sample() {
        let mut row = [1, 2, 3, 0, 0];
        pad(&mut row, 3);
        assert_eq!(row, [1, 2, 3, 3, 3]);
    }
}
