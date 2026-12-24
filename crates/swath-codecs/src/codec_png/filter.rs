//! PNG scanline filters (PNG specification, clause 9) and the adaptive choice heuristic of
//! clause 12.8: per row, the filter whose residuals, read as signed bytes, have the smallest sum
//! of absolute values. Ties go to the lower filter type.
use crate::options::PngFilter;

const TYPES: [u8; 5] = [0, 1, 2, 3, 4];

/// The Paeth predictor (clause 9.4): of a (left), b (up), c (up-left), the one closest to
/// `a + b - c`, ties going to a, then b.
pub(super) fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn predict(kind: u8, a: u8, b: u8, c: u8) -> u8 {
    match kind {
        0 => 0,
        1 => a,
        2 => b,
        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
        _ => paeth(a, b, c),
    }
}

/// Writes the residuals of `cur` under filter `kind` into `out` (same length as `cur`).
/// `prev` is the previous scanline of the same pass, or all zeros for its first.
fn apply(kind: u8, cur: &[u8], prev: &[u8], bpp: usize, out: &mut [u8]) {
    let n = cur.len().min(prev.len()).min(out.len());
    let (cur, prev, out) = (&cur[..n], &prev[..n], &mut out[..n]);
    let head = bpp.min(n);
    match kind {
        0 => out.copy_from_slice(cur),
        2 => {
            for ((o, &x), &b) in out.iter_mut().zip(cur).zip(prev) {
                *o = x.wrapping_sub(b);
            }
        }
        1 => {
            out[..head].copy_from_slice(&cur[..head]);
            for ((o, &x), &a) in out[head..].iter_mut().zip(&cur[head..]).zip(cur) {
                *o = x.wrapping_sub(a);
            }
        }
        _ => {
            for i in 0..head {
                out[i] = cur[i].wrapping_sub(predict(kind, 0, prev[i], 0));
            }
            for i in head..n {
                out[i] = cur[i].wrapping_sub(predict(kind, cur[i - bpp], prev[i], prev[i - bpp]));
            }
        }
    }
}

fn cost(residuals: &[u8]) -> u64 {
    residuals
        .iter()
        .map(|&r| u64::from((r as i8).unsigned_abs()))
        .sum()
}

/// Filters one scanline into `out` (`1 + cur.len()` bytes: the filter type, then residuals).
/// `scratch` must be `cur.len()` long; it is used by [`PngFilter::All`].
pub(crate) fn filter_row(
    choice: PngFilter,
    cur: &[u8],
    prev: &[u8],
    bpp: usize,
    out: &mut [u8],
    scratch: &mut [u8],
) {
    let (kind_out, residuals) = out.split_at_mut(1);
    let fixed = match choice {
        PngFilter::None => Some(0),
        PngFilter::Sub => Some(1),
        PngFilter::Up => Some(2),
        PngFilter::Avg => Some(3),
        PngFilter::Paeth => Some(4),
        PngFilter::All => None,
    };
    if let Some(kind) = fixed {
        kind_out[0] = kind;
        apply(kind, cur, prev, bpp, residuals);
        return;
    }
    let mut best = (u64::MAX, 0u8);
    for kind in TYPES {
        apply(kind, cur, prev, bpp, scratch);
        let c = cost(scratch);
        if c < best.0 {
            best = (c, kind);
            residuals.copy_from_slice(scratch);
        }
    }
    kind_out[0] = best.1;
}

/// Undoes a filter; used by tests to check the residuals.
#[cfg(test)]
pub(crate) fn unfilter_row(kind: u8, residuals: &[u8], prev: &[u8], bpp: usize) -> Vec<u8> {
    let mut cur = vec![0u8; residuals.len()];
    for i in 0..residuals.len() {
        let a = if i >= bpp { cur[i - bpp] } else { 0 };
        let c = if i >= bpp { prev[i - bpp] } else { 0 };
        cur[i] = residuals[i].wrapping_add(predict(kind, a, prev[i], c));
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filter_inverts() {
        let prev: Vec<u8> = (0..30u8).map(|i| i.wrapping_mul(37)).collect();
        let cur: Vec<u8> = (0..30u8)
            .map(|i| i.wrapping_mul(91).wrapping_add(5))
            .collect();
        for (choice, bpp) in [
            (PngFilter::None, 3),
            (PngFilter::Sub, 3),
            (PngFilter::Up, 1),
            (PngFilter::Avg, 6),
            (PngFilter::Paeth, 4),
            (PngFilter::All, 2),
        ] {
            let mut out = vec![0u8; 31];
            let mut scratch = vec![0u8; 30];
            filter_row(choice, &cur, &prev, bpp, &mut out, &mut scratch);
            assert_eq!(
                unfilter_row(out[0], &out[1..], &prev, bpp),
                cur,
                "{choice:?}"
            );
        }
    }

    #[test]
    fn paeth_ties_go_to_a_then_b() {
        // (a, b, c) -> predictor: nearest to a + b - c, ties to a, then b.
        for (a, b, c, want) in [
            (0, 9, 3, 9),
            (10, 10, 3, 10),
            (5, 15, 10, 10),
            (200, 100, 150, 150),
        ] {
            assert_eq!(paeth(a, b, c), want, "{a} {b} {c}");
        }
    }

    #[test]
    fn adaptive_picks_up_for_repeated_rows() {
        let row: Vec<u8> = (0..64u8).map(|i| i.wrapping_mul(113)).collect();
        let mut out = vec![0u8; 65];
        let mut scratch = vec![0u8; 64];
        filter_row(PngFilter::All, &row, &row, 3, &mut out, &mut scratch);
        assert_eq!(out[0], 2);
        assert!(out[1..].iter().all(|&r| r == 0));
    }
}
