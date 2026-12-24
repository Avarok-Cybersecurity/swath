use super::*;
use core::f64::consts::PI;

/// T.81 A.3.3 by its definition, in `f64`.
fn reference(s: &[[i16; 8]; 8]) -> [[f64; 8]; 8] {
    let c = |k: usize| {
        if k == 0 {
            core::f64::consts::FRAC_1_SQRT_2
        } else {
            1.0
        }
    };
    core::array::from_fn(|v| {
        core::array::from_fn(|u| {
            let mut sum = 0.0;
            for (y, row) in s.iter().enumerate() {
                for (x, &p) in row.iter().enumerate() {
                    let cx = libm::cos((2 * x + 1) as f64 * u as f64 * PI / 16.0);
                    let cy = libm::cos((2 * y + 1) as f64 * v as f64 * PI / 16.0);
                    sum += f64::from(p) * cx * cy;
                }
            }
            0.25 * c(u) * c(v) * sum
        })
    })
}

/// The IJG 1-D pass on one line, in 32-bit arithmetic, before rounding (outputs × 2^13).
fn column(d: &[i32; 8]) -> [i32; 8] {
    let c = i32::from;
    let (t0, t7) = (d[0] + d[7], d[0] - d[7]);
    let (t1, t6) = (d[1] + d[6], d[1] - d[6]);
    let (t2, t5) = (d[2] + d[5], d[2] - d[5]);
    let (t3, t4) = (d[3] + d[4], d[3] - d[4]);
    let (t10, t13, t11, t12) = (t0 + t3, t0 - t3, t1 + t2, t1 - t2);
    let z1 = (t12 + t13) * c(C0_541);
    let z5 = (t4 + t5 + t6 + t7) * c(C1_175);
    let o1 = -(t4 + t7) * c(C0_899);
    let o2 = -(t5 + t6) * c(C2_562);
    let o3 = -(t4 + t6) * c(C1_961) + z5;
    let o4 = -(t5 + t7) * c(C0_390) + z5;
    [
        (t10 + t11) << 13,
        t7 * c(C1_501) + o1 + o4,
        z1 + t13 * c(C0_765),
        t6 * c(C3_072) + o2 + o3,
        (t10 - t11) << 13,
        t5 * c(C2_053) + o2 + o4,
        z1 - t12 * c(C1_847),
        t4 * c(C0_298) + o1 + o3,
    ]
}

/// The IJG method written out directly: the butterfly on every row, rounded, then on every
/// column, rounded.
fn direct(s: &[[i16; 8]; 8]) -> [[i32; 8]; 8] {
    let r1 = |x: i32| (x + (1 << 10)) >> 11;
    let r2 = |x: i32| (x + (1 << 14)) >> 15;
    let rows: [[i32; 8]; 8] = core::array::from_fn(|y| column(&s[y].map(i32::from)).map(r1));
    let mut out = [[0; 8]; 8];
    for u in 0..8 {
        let col = column(&core::array::from_fn(|y| rows[y][u])).map(r2);
        for v in 0..8 {
            out[v][u] = col[v];
        }
    }
    out
}

fn blocks() -> impl Iterator<Item = [[i16; 8]; 8]> {
    let mut seed = 0x1234_5678u32;
    let fixed = [
        [[127; 8]; 8],
        [[-128; 8]; 8],
        core::array::from_fn(|_| core::array::from_fn(|x| x as i16 * 36 - 128)),
        core::array::from_fn(|y| [y as i16 * 36 - 128; 8]),
        core::array::from_fn(|y| {
            core::array::from_fn(|x| if (x + y) % 2 == 0 { 127 } else { -128 })
        }),
    ];
    let random = (0..300).map(move |_| {
        core::array::from_fn(|_| {
            core::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as i16 - 128
            })
        })
    });
    // Only the extremes: the largest intermediates, where a 16-bit lane would overflow first.
    let extremes = (0..300).map(move |_| {
        core::array::from_fn(|_| {
            core::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if seed >> 31 == 0 {
                    -128
                } else {
                    127
                }
            })
        })
    });
    fixed.into_iter().chain(random).chain(extremes)
}

#[test]
fn matches_the_definition_scaled_by_8() {
    for b in blocks() {
        let expect = reference(&b);
        let mut got = [[0i16; 8]; 8];
        forward(b.each_ref(), &mut got);
        for v in 0..8 {
            for u in 0..8 {
                let e = 8.0 * expect[v][u];
                let g = f64::from(got[v][u]);
                assert!((g - e).abs() <= 3.0, "({u},{v}) got {g} expected {e}");
            }
        }
    }
}

#[test]
fn equals_the_ijg_method_written_out_directly() {
    for b in blocks() {
        let mut got = [[0i16; 8]; 8];
        forward(b.each_ref(), &mut got);
        assert_eq!(got.map(|r| r.map(i32::from)), direct(&b));
    }
}

#[test]
fn a_flat_block_has_only_a_dc_term() {
    let mut got = [[0i16; 8]; 8];
    forward([&[50; 8]; 8], &mut got);
    assert_eq!(got[0][0], 8 * 8 * 50);
    assert!(got.iter().flatten().skip(1).all(|&c| c == 0));
}
