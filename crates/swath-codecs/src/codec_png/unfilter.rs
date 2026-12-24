//! Undoing PNG scanline filters (PNG specification, clause 9) in place, one row at a time,
//! with the previous row already reconstructed. Sub, Average and Paeth depend on the byte one
//! pixel to the left, so they run a pixel at a time over `bpp`-byte lanes (fixed-size for the
//! common 3- and 4-byte pixels, so the lanes are registers); Up is a plain vector add.
use super::filter::paeth;

/// Reconstructs a row filtered with Sub (`K` = 1), Average (3) or Paeth (4), a pixel of `N`
/// bytes at a time.
fn lanes<const N: usize, const K: u8>(prev: &[u8], cur: &mut [u8]) {
    let (mut a, mut c) = ([0u8; N], [0u8; N]);
    for (x, b) in cur.chunks_exact_mut(N).zip(prev.chunks_exact(N)) {
        for i in 0..N {
            let pred = match K {
                1 => a[i],
                3 => ((u16::from(a[i]) + u16::from(b[i])) >> 1) as u8,
                _ => paeth(a[i], b[i], c[i]),
            };
            x[i] = x[i].wrapping_add(pred);
        }
        a.copy_from_slice(x);
        c.copy_from_slice(b);
    }
}

fn by_kind<const N: usize>(kind: u8, prev: &[u8], cur: &mut [u8]) {
    match kind {
        1 => lanes::<N, 1>(prev, cur),
        3 => lanes::<N, 3>(prev, cur),
        _ => lanes::<N, 4>(prev, cur),
    }
}

/// Reconstructs a row filtered with Sub, Average or Paeth for any pixel size.
fn bytes(kind: u8, prev: &[u8], cur: &mut [u8], bpp: usize) {
    for i in 0..cur.len() {
        let (a, c) = match i.checked_sub(bpp) {
            Some(j) => (cur[j], prev[j]),
            None => (0, 0),
        };
        let b = prev[i];
        let pred = match kind {
            1 => a,
            3 => ((u16::from(a) + u16::from(b)) >> 1) as u8,
            _ => paeth(a, b, c),
        };
        cur[i] = cur[i].wrapping_add(pred);
    }
}

/// Undoes filter `kind` on `cur` given the reconstructed previous row `prev` (all zeros for
/// the first row; same length as `cur`, a whole number of `bpp`-byte pixels). Returns false
/// for an unknown filter type.
pub(super) fn unfilter(kind: u8, prev: &[u8], cur: &mut [u8], bpp: usize) -> bool {
    match kind {
        0 => {}
        2 => cur
            .iter_mut()
            .zip(prev)
            .for_each(|(x, &b)| *x = x.wrapping_add(b)),
        1 | 3 | 4 => match bpp {
            3 => by_kind::<3>(kind, prev, cur),
            4 => by_kind::<4>(kind, prev, cur),
            6 => by_kind::<6>(kind, prev, cur),
            8 => by_kind::<8>(kind, prev, cur),
            _ => bytes(kind, prev, cur, bpp),
        },
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::filter::unfilter_row;
    use super::*;

    #[test]
    fn matches_the_reference_reconstruction_for_every_filter_and_pixel_size() {
        for bpp in 1..=8 {
            let n = bpp * 13;
            let prev: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            let res: Vec<u8> = (0..n).map(|i| (i * 91 + bpp * 5) as u8).collect();
            for kind in 0..=4 {
                let mut cur = res.clone();
                assert!(unfilter(kind, &prev, &mut cur, bpp));
                assert_eq!(cur, unfilter_row(kind, &res, &prev, bpp), "{kind} {bpp}");
            }
        }
        assert!(!unfilter(5, &[0; 3], &mut [0; 3], 3));
    }
}
