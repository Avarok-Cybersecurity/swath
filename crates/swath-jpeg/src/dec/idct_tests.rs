//! The transforms against the T.81 A.3.3 definition evaluated directly in f64.
use super::*;
use core::f64::consts::PI;
use proptest::prelude::*;

/// A.3.3 evaluated directly (unrounded, without the level shift), 8×8.
fn definition(blk: &[i16; 64], q: &[f32; 64]) -> [[f64; 8]; 8] {
    let c = |u: usize| {
        if u == 0 {
            core::f64::consts::FRAC_1_SQRT_2
        } else {
            1.0
        }
    };
    let mut out = [[0.0; 8]; 8];
    for (y, row) in out.iter_mut().enumerate() {
        for (x, px) in row.iter_mut().enumerate() {
            for v in 0..8 {
                for u in 0..8 {
                    let f = blk[v * 8 + u] as f64 * q[v * 8 + u] as f64;
                    let cu = libm_cos((2 * x + 1) as f64 * u as f64 * PI / 16.0);
                    let cv = libm_cos((2 * y + 1) as f64 * v as f64 * PI / 16.0);
                    *px += c(u) * c(v) * f * cu * cv / 4.0;
                }
            }
        }
    }
    out
}

/// The definition at the reduced grid: each of the n×n outputs is the mean of the (8/n)²
/// full-size samples it covers, level-shifted and rounded.
fn reference(nx: usize, ny: usize, blk: &[i16; 64], q: &[f32; 64]) -> alloc::vec::Vec<u8> {
    let full = definition(blk, q);
    let (kx, ky) = (8 / nx, 8 / ny);
    let mut out = alloc::vec::Vec::new();
    for y in 0..ny {
        for x in 0..nx {
            let mut s = 0.0;
            for row in &full[y * ky..y * ky + ky] {
                s += row[x * kx..x * kx + kx].iter().sum::<f64>();
            }
            out.push((s / (kx * ky) as f64 + 128.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// Cosine without std: Taylor series after range reduction (ample for a test reference).
fn libm_cos(x: f64) -> f64 {
    let mut x = x % (2.0 * PI);
    if x > PI {
        x -= 2.0 * PI;
    }
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..30 {
        term *= -x * x / ((2 * k - 1) * (2 * k)) as f64;
        sum += term;
    }
    sum
}

/// Runs the transform on a natural-order block (converted to the storage order).
fn run(nx: usize, ny: usize, blk: &[i16; 64], q: &[f32; 64]) -> alloc::vec::Vec<u8> {
    let mut out = alloc::vec![0u8; nx * ny];
    let (b, qs) = (
        super::super::geom::to_store(blk),
        super::super::geom::to_store(q),
    );
    idct(nx, ny, &b, &qs, &mut out, nx);
    out
}

fn block_strategy() -> impl Strategy<Value = ([i16; 64], [f32; 64])> {
    (
        proptest::collection::vec(-64i16..64, 64),
        proptest::collection::vec(1u16..40, 64),
        0usize..64,
    )
        .prop_map(|(c, q, keep)| {
            let mut blk = [0i16; 64];
            let mut qt = [0f32; 64];
            for i in 0..64 {
                // Zero the tail of the zig-zag order so that sparse blocks are common.
                let zz = crate::tables::ZIGZAG
                    .iter()
                    .position(|&z| z as usize == i)
                    .unwrap_or(0);
                blk[i] = if zz <= keep { c[i] } else { 0 };
                qt[i] = q[i] as f32;
            }
            (blk, qt)
        })
}

proptest! {
    #[test]
    fn full_and_reduced_transforms_match_the_definition((blk, q) in block_strategy()) {
        for nx in [8usize, 4, 2, 1] {
            for ny in [8usize, 4, 2, 1] {
                let got = run(nx, ny, &blk, &q);
                let want = reference(nx, ny, &blk, &q);
                for (g, w) in got.iter().zip(&want) {
                    prop_assert!((*g as i32 - *w as i32).abs() <= 1, "{}x{} got {} want {}", nx, ny, g, w);
                }
            }
        }
    }
}

#[test]
fn dc_only_blocks_are_flat_and_exact() {
    let mut blk = [0i16; 64];
    blk[0] = -40;
    let q = [4.0f32; 64];
    for n in [8usize, 4, 2, 1] {
        assert!(run(n, n, &blk, &q).iter().all(|&p| p == 108), "n={n}");
        assert!(run(n, 8 / n, &blk, &q).iter().all(|&p| p == 108), "n={n}");
    }
}

#[test]
fn a_single_horizontal_frequency_varies_only_across() {
    let mut blk = [0i16; 64];
    blk[1] = 50;
    let out = run(8, 8, &blk, &[1.0; 64]);
    assert!(out[0] > out[7]);
    assert!(out.chunks(8).all(|row| row == &out[..8]));
    assert_eq!(out, reference(8, 8, &blk, &[1.0; 64]));
}
