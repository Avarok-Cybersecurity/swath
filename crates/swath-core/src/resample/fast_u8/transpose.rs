//! A 16 × 16 byte transpose built from interleaves, which LLVM lowers to vector zips (NEON
//! `zip1`/`zip2`, the unpack instructions on x86, shuffles on simd128).
use core::array::from_fn;

/// Sixteen bytes: one vector register.
pub(super) type Lanes = [u8; 16];

/// Bytes `0..8` of `a` and `b`, interleaved.
#[inline(always)]
fn zip_lo(a: &Lanes, b: &Lanes) -> Lanes {
    from_fn(|i| if i % 2 == 0 { a[i / 2] } else { b[i / 2] })
}

/// Bytes `8..16` of `a` and `b`, interleaved.
#[inline(always)]
fn zip_hi(a: &Lanes, b: &Lanes) -> Lanes {
    from_fn(|i| {
        if i % 2 == 0 {
            a[8 + i / 2]
        } else {
            b[8 + i / 2]
        }
    })
}

/// Rows become columns: `out[c][r] == m[r][c]`. Four rounds of pairing row `i` with row
/// `i + 8` rotate each index's bits by one; after four the row and column bits have swapped.
#[inline(always)]
pub(super) fn transpose(mut m: [Lanes; 16]) -> [Lanes; 16] {
    for _ in 0..4 {
        let mut next = [[0u8; 16]; 16];
        for i in 0..8 {
            next[2 * i] = zip_lo(&m[i], &m[i + 8]);
            next[2 * i + 1] = zip_hi(&m[i], &m[i + 8]);
        }
        m = next;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_rows_and_columns() {
        let m: [Lanes; 16] = from_fn(|r| from_fn(|c| (r * 16 + c) as u8));
        let t = transpose(m);
        for (r, row) in m.iter().enumerate() {
            for (c, &v) in row.iter().enumerate() {
                assert_eq!(t[c][r], v, "row {r} column {c}");
            }
        }
    }
}
