//! Unit tests of flip, rot, rot45 and autorot (expected values from docs/spec/04-behaviour-ops.md
//! and black-box runs of the reference, `vips <op> …`, recorded per test).
use swath_core::ops::*;

mod geometry_common;
use geometry_common::{grey, px, small};

#[test]
fn flip_and_rot() {
    assert_eq!(
        px(&flip(&small(), Direction::Horizontal).unwrap()),
        [3, 2, 1, 6, 5, 4]
    );
    assert_eq!(
        px(&flip(&small(), Direction::Vertical).unwrap()),
        [4, 5, 6, 1, 2, 3]
    );
    let r90 = rot(&small(), Angle::D90).unwrap();
    assert_eq!(
        (r90.width(), r90.height(), px(&r90)),
        (2, 3, vec![4, 1, 5, 2, 6, 3])
    );
    assert_eq!(px(&rot(&small(), Angle::D180).unwrap()), [6, 5, 4, 3, 2, 1]);
    assert_eq!(px(&rot(&small(), Angle::D270).unwrap()), [3, 6, 2, 5, 1, 4]);
}

#[test]
fn rot45_turns_rings() {
    // vips rot45 in.v out.v (measured)
    assert_eq!(
        px(&rot45(&grey(3, 3, (1..10).collect())).unwrap()),
        [4, 1, 2, 7, 5, 3, 8, 9, 6]
    );
    let five = px(&rot45(&grey(5, 5, (1..26).collect())).unwrap());
    assert_eq!(
        five,
        [
            11, 6, 1, 2, 3, 16, 12, 7, 8, 4, 21, 17, 13, 9, 5, 22, 18, 19, 14, 10, 23, 24, 25, 20,
            15
        ]
    );
    assert_eq!(px(&rot45(&grey(1, 1, vec![9])).unwrap()), [9]);
    for img in [small(), grey(2, 2, vec![0; 4])] {
        assert_eq!(
            rot45(&img).unwrap_err().to_string(),
            "rot45: images must be odd and square"
        );
    }
}

#[test]
fn autorot_follows_exif() {
    // 2×2 card: TL yellow(1) TR green(2) BL red(3) BR black(4); corners after autorot from
    // docs/spec/oracle/codecs.json `autorot_corners` (TL TR / BL BR).
    let want = [
        (1, [1, 2, 3, 4]),
        (2, [2, 1, 4, 3]),
        (3, [4, 3, 2, 1]),
        (4, [3, 4, 1, 2]),
        (5, [1, 3, 2, 4]),
        (6, [3, 1, 4, 2]),
        (7, [4, 2, 3, 1]),
        (8, [2, 4, 1, 3]),
    ];
    for (o, corners) in want {
        let mut img = grey(2, 2, vec![1, 2, 3, 4]);
        img.meta.orientation = Some(o);
        let r = autorot(&img).unwrap();
        assert_eq!(px(&r.image), corners, "orientation {o}");
        assert_eq!(r.image.meta.orientation, Some(1));
        assert_eq!(r.flip, matches!(o, 2 | 4 | 5 | 7));
    }
    let wide = grey(3, 2, vec![0; 6]);
    let mut six = wide.clone();
    six.meta.orientation = Some(6);
    let r = autorot(&six).unwrap();
    assert_eq!(
        (r.image.width(), r.image.height(), r.angle),
        (2, 3, Angle::D90)
    );
    assert_eq!(autorot(&wide).unwrap().image, wide);
}
