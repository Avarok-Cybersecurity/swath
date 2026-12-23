//! The `u8` box averages (`shrink`): integer sums in L1-sized strips, rounded as the reference's
//! vector path rounds them.
use crate::resample::sample::block_px;

/// Samples per box-average strip: the accumulator stays in L1.
pub(super) const STRIP: usize = 1024;

/// Box average of `n` samples summing to `sum`, as the reference vector path rounds it:
/// `(sum + n/2) >> log2 n` for powers of two, `(sum + n/2 - 1) / n` otherwise (measured on
/// every sum for n = 2..12 against `vips shrinkh`; see tests/resample_vips.rs).
#[inline]
pub(crate) fn box_round(sum: u32, n: u32) -> u8 {
    if n.is_power_of_two() {
        ((sum + n / 2) >> n.trailing_zeros()) as u8
    } else {
        ((sum + n / 2 - 1) / n) as u8
    }
}

/// Applies [`box_round`] to sums of `n` samples with the rule chosen once, outside the loop.
#[inline]
pub(super) fn round_all<T: Copy + Into<u32>>(sums: &[T], n: u32, out: &mut [u8]) {
    if n.is_power_of_two() {
        let (half, shift) = (n / 2, n.trailing_zeros());
        for (o, &s) in out.iter_mut().zip(sums) {
            *o = ((s.into() + half) >> shift) as u8;
        }
    } else {
        let bias = n / 2 - 1;
        for (o, &s) in out.iter_mut().zip(sums) {
            *o = ((s.into() + bias) / n) as u8;
        }
    }
}

pub(super) fn hbox_n<const B: usize>(src: &[u8], k: usize, out: &mut [u8]) {
    let width = src.len() / B;
    let full = (width / k).min(out.len() / B);
    let mut sums = [0u32; STRIP];
    let per = STRIP / B;
    for b0 in (0..full).step_by(per) {
        let n = (full - b0).min(per);
        let sums = &mut sums[..n * B];
        for (s, blk) in sums
            .chunks_exact_mut(B)
            .zip(src[b0 * k * B..(b0 + n) * k * B].chunks_exact(k * B))
        {
            let mut acc = [0u32; B];
            for p in blk.chunks_exact(B) {
                for b in 0..B {
                    acc[b] += p[b] as u32;
                }
            }
            s.copy_from_slice(&acc);
        }
        round_all(sums, k as u32, &mut out[b0 * B..(b0 + n) * B]);
    }
    for (bk, px) in out.chunks_exact_mut(B).enumerate().skip(full) {
        for (b, o) in px.iter_mut().enumerate() {
            let sum = (0..k)
                .map(|i| src[block_px(bk, k, i, width) * B + b] as u32)
                .sum();
            *o = box_round(sum, k as u32);
        }
    }
}

pub(super) fn hbox_any(src: &[u8], k: usize, bands: usize, out: &mut [u8]) {
    let width = src.len() / bands;
    for (bk, px) in out.chunks_exact_mut(bands).enumerate() {
        for (b, o) in px.iter_mut().enumerate() {
            let sum = (0..k)
                .map(|i| src[block_px(bk, k, i, width) * bands + b] as u32)
                .sum();
            *o = box_round(sum, k as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::box_round;

    #[test]
    fn box_rounding_follows_the_measured_rule() {
        assert_eq!(box_round(1, 2), 1); // 0.5 rounds up for powers of two
        assert_eq!(box_round(2, 3), 0); // 0.67 rounds down for n = 3
        assert_eq!(box_round(4, 5), 1);
        assert_eq!(box_round(3, 5), 0);
        assert_eq!(box_round(3, 6), 0);
        assert_eq!(box_round(4, 6), 1);
        assert_eq!(box_round(255 * 7, 7), 255);
    }
}
