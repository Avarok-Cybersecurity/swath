//! The block kernel against the per-row passes it replaces: same bytes for every tap count
//! (exact and bounded instances), band count, row length (whole and partial 16-sample runs),
//! block height and input offset, including windows that clamp.
use alloc::vec;
use alloc::vec::Vec;

use super::strip::reduce_strip;
use crate::resample::axis::reduce_axis;
use crate::resample::kernel::Kernel;
use crate::resample::sample::{Sample, StripIn};
use crate::resample::table::{Precision, Table};

fn image(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..n)
        .map(|i| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            // Runs of black and white make the negative lobes clamp at both ends.
            if (i / 5) % 3 == 0 {
                if s & 1 == 0 {
                    0
                } else {
                    255
                }
            } else {
                s as u8
            }
        })
        .collect()
}

fn table(n: usize, s: f64, k: Kernel) -> Option<Table> {
    reduce_axis(n, s, k, 0.0, Precision::Uchar).unwrap().table
}

/// Vertical then horizontal, one output row at a time.
fn per_row(
    src: &[u8],
    (w, h, bands): (usize, usize, usize),
    vt: Option<&Table>,
    ht: &Table,
) -> Vec<u8> {
    let row = w * bands;
    let out_h = vt.map_or(h, |t| t.out_len);
    let mut out = vec![0; ht.out_len * bands * out_h];
    let mut tmp = vec![0u8; row];
    for (r, dst) in out.chunks_exact_mut(ht.out_len * bands).enumerate() {
        match vt {
            Some(t) => u8::vpass(&src[t.start[r] * row..], row, t, r, &mut tmp),
            None => tmp.copy_from_slice(&src[r * row..(r + 1) * row]),
        }
        u8::hpass(&tmp, bands, ht, dst);
    }
    out
}

/// The block kernel over output rows `[r0, r1)` in calls of `step` rows.
fn by_strips(
    src: &[u8],
    (w, bands): (usize, usize),
    vt: Option<&Table>,
    ht: &Table,
    out_h: usize,
    step: usize,
) -> Vec<u8> {
    let (row, out_row) = (w * bands, ht.out_len * bands);
    let mut out = vec![0; out_row * out_h];
    let (mut tb, mut cols) = (Vec::new(), Vec::new());
    for (i, block) in out.chunks_mut(step * out_row).enumerate() {
        let (r0, r1) = (i * step, i * step + block.len() / out_row);
        let (first, last) = vt.map_or((r0, r1), |t| (t.start[r0], t.start[r1 - 1] + t.taps));
        let job = StripIn {
            rows: &src[first * row..last * row],
            first,
            row,
            stride: row,
            offset: 0,
            bands,
            v: vt,
            h: Some(ht),
            r0,
        };
        assert!(reduce_strip(&job, block, &mut tb, &mut cols));
    }
    out
}

#[test]
fn blocks_match_the_per_row_passes() {
    let kernels = [
        Kernel::Nearest,
        Kernel::Linear,
        Kernel::Mitchell,
        Kernel::Lanczos3,
    ];
    let mut cases = 0;
    for (w, h) in [(1, 1), (5, 3), (17, 20), (40, 37), (70, 33)] {
        for bands in 1..=5 {
            let src = image(w * h * bands, (w * 31 + h * 7 + bands) as u32);
            for k in kernels {
                for (sh, sv) in [(1.11, 1.11), (1.7, 2.6), (1.0, 1.3), (3.9, 1.0), (4.9, 4.9)] {
                    let (Some(ht), vt) = (table(w, sh, k), table(h, sv, k)) else {
                        continue;
                    };
                    let out_h = vt.as_ref().map_or(h, |t| t.out_len);
                    let want = per_row(&src, (w, h, bands), vt.as_ref(), &ht);
                    for step in [16, 7, 40] {
                        let got = by_strips(&src, (w, bands), vt.as_ref(), &ht, out_h, step);
                        assert_eq!(got, want, "{w}x{h}x{bands} {k:?} {sh}/{sv} step {step}");
                    }
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 300, "{cases}");
}

#[test]
fn windows_wider_than_the_bound_are_declined() {
    let ht = table(400, 6.0, Kernel::Lanczos3).unwrap();
    assert!(ht.taps > 32);
    let src = image(400 * 3, 9);
    let job = StripIn {
        rows: &src,
        first: 0,
        row: 400 * 3,
        stride: 400 * 3,
        offset: 0,
        bands: 3,
        v: None,
        h: Some(&ht),
        r0: 0,
    };
    let mut out = vec![7u8; ht.out_len * 3];
    assert!(!reduce_strip(
        &job,
        &mut out,
        &mut Vec::new(),
        &mut Vec::new()
    ));
    assert!(out.iter().all(|&v| v == 7));
}
