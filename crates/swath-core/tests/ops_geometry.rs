//! Unit tests of the geometry operations (expected values from docs/spec/04-behaviour-ops.md
//! and black-box runs of the reference, `vips <op> …`, recorded per test).
use swath_core::ops::*;
use swath_core::{Image, Interpretation, Pixels};

mod geometry_common;
use geometry_common::{grey, px, small};

#[test]
fn extract_area_cuts_and_checks() {
    let img = grey(6, 5, (0..30).collect());
    assert_eq!(
        px(&extract_area(&img, 1, 2, 3, 2).unwrap()),
        [13, 14, 15, 19, 20, 21]
    );
    for (l, t, w, h) in [(4, 0, 3, 2), (0, 0, 6, 6), (-1, 0, 2, 2)] {
        assert_eq!(
            extract_area(&img, l, t, w, h).unwrap_err().to_string(),
            "extract_area: bad extract area"
        );
    }
    assert_eq!(
        extract_area(&img, 0, 0, 0, 2).unwrap_err().to_string(),
        "extract_area: parameter width not set"
    );
}

/// Mode, background, then output rows 0, 1 and 3 of a 3×2 image embedded at (2, 1) in 8×5.
type Row = (Extend, &'static [f64], [u8; 8], [u8; 8], [u8; 8]);

#[test]
fn embed_modes_match_the_spec_table() {
    let cases: [Row; 6] = [
        (Extend::Black, &[], [0; 8], [0, 0, 1, 2, 3, 0, 0, 0], [0; 8]),
        (
            Extend::White,
            &[],
            [255; 8],
            [255, 255, 1, 2, 3, 255, 255, 255],
            [255; 8],
        ),
        (
            Extend::Background,
            &[9.0],
            [9; 8],
            [9, 9, 1, 2, 3, 9, 9, 9],
            [9; 8],
        ),
        (
            Extend::Copy,
            &[],
            [1, 1, 1, 2, 3, 3, 3, 3],
            [1, 1, 1, 2, 3, 3, 3, 3],
            [4, 4, 4, 5, 6, 6, 6, 6],
        ),
        (
            Extend::Repeat,
            &[],
            [5, 6, 4, 5, 6, 4, 5, 6],
            [2, 3, 1, 2, 3, 1, 2, 3],
            [2, 3, 1, 2, 3, 1, 2, 3],
        ),
        (
            Extend::Mirror,
            &[],
            [2, 1, 1, 2, 3, 3, 2, 1],
            [2, 1, 1, 2, 3, 3, 2, 1],
            [5, 4, 4, 5, 6, 6, 5, 4],
        ),
    ];
    for (ext, bg, r0, r1, r3) in cases {
        let out = px(&embed(&small(), 2, 1, 8, 5, ext, bg).unwrap());
        assert_eq!(
            (&out[0..8], &out[8..16], &out[24..32]),
            (&r0[..], &r1[..], &r3[..]),
            "{ext:?}"
        );
    }
}

#[test]
fn embed_far_placements_and_errors() {
    // vips embed in.v out.v 7 0 14 2 --extend mirror|repeat (measured)
    assert_eq!(
        &px(&embed(&small(), 7, 0, 14, 2, Extend::Mirror, &[]).unwrap())[..14],
        [1, 1, 2, 3, 3, 2, 1, 1, 2, 3, 3, 2, 1, 1]
    );
    assert_eq!(
        &px(&embed(&small(), 7, 0, 14, 2, Extend::Repeat, &[]).unwrap())[..14],
        [3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1]
    );
    assert_eq!(
        px(&embed(&small(), -1, -1, 2, 2, Extend::Black, &[]).unwrap()),
        [5, 6, 0, 0]
    );
    for ext in [Extend::Black, Extend::Copy, Extend::White] {
        assert_eq!(
            embed(&small(), 4, 0, 4, 2, ext, &[])
                .unwrap_err()
                .to_string(),
            "embed: bad dimensions"
        );
    }
    assert!(embed(&small(), 4, 0, 4, 2, Extend::Mirror, &[]).is_ok());
    assert_eq!(
        embed(&small(), 0, 0, 0, 2, Extend::Black, &[])
            .unwrap_err()
            .to_string(),
        "embed: parameter width not set"
    );
    let rgb = Image::new(1, 1, 3, Interpretation::Srgb, Pixels::U8(vec![1, 2, 3])).unwrap();
    assert_eq!(
        embed(&rgb, 1, 0, 2, 1, Extend::Background, &[7.0, 8.0])
            .unwrap_err()
            .to_string(),
        "linear: vector must have 1 or 3 elements"
    );
    assert_eq!(
        px(&embed(&rgb, 1, 0, 2, 1, Extend::Background, &[300.7, 2.7, -1.0]).unwrap()),
        [255, 2, 0, 1, 2, 3]
    );
}

#[test]
fn white_depends_on_format_and_scrgb() {
    let f = |it, p| {
        embed(
            &Image::new(1, 1, 1, it, p).unwrap(),
            1,
            0,
            2,
            1,
            Extend::White,
            &[],
        )
        .unwrap()
    };
    assert_eq!(
        f(Interpretation::Grey16, Pixels::U16(vec![1])).pixels(),
        &Pixels::U16(vec![65535, 1])
    );
    assert_eq!(
        f(Interpretation::BW, Pixels::F32(vec![1.0])).pixels(),
        &Pixels::F32(vec![255.0, 1.0])
    );
    assert_eq!(
        f(Interpretation::Scrgb, Pixels::F32(vec![0.5])).pixels(),
        &Pixels::F32(vec![1.0, 0.5])
    );
}

#[test]
fn gravity_places_and_crops() {
    use CompassDirection as C;
    let img = grey(5, 3, (0..15).collect());
    // vips gravity in.v out.v <dir> 2 1 (measured): smaller canvases crop.
    let want = [
        (C::Centre, [6, 7]),
        (C::North, [1, 2]),
        (C::East, [8, 9]),
        (C::South, [11, 12]),
        (C::West, [5, 6]),
        (C::NorthEast, [3, 4]),
        (C::SouthEast, [13, 14]),
        (C::SouthWest, [10, 11]),
        (C::NorthWest, [0, 1]),
    ];
    for (d, v) in want {
        assert_eq!(
            px(&gravity(&img, d, 2, 1, Extend::Black, &[]).unwrap()),
            v,
            "{d:?}"
        );
    }
    let s = small();
    assert_eq!(
        px(&gravity(&s, C::Centre, 6, 5, Extend::Black, &[]).unwrap())[6..12],
        [0, 1, 2, 3, 0, 0]
    );
    assert_eq!(
        px(&gravity(&s, C::SouthEast, 6, 5, Extend::Black, &[]).unwrap())[18..],
        [0, 0, 0, 1, 2, 3, 0, 0, 0, 4, 5, 6]
    );
}
