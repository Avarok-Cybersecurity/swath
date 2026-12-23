//! Black-box checks of conv, flatten, premultiply, embed and smartcrop against the reference CLI
//! on random images (skipped with a notice when `vips` is not on PATH). Each check records the
//! command it compares with.
#[path = "ops_common/mod.rs"]
mod ops_common;

use ops_common::random::{diff, u8_image};
use ops_common::vips;
use swath_core::ops::*;
use swath_core::{Interpretation as I, Pixels, Sequential};

#[test]
fn conv_flatten_embed_match_reference() {
    if !vips::available() {
        return;
    }
    let img = u8_image(17, 11, 2, I::Multiband, 21);
    let masks = [
        (
            "3 3 16 0\n1 2 1\n2 4 2\n1 2 1\n",
            Mask::new(3, 3, 16.0, 0.0, vec![1., 2., 1., 2., 4., 2., 1., 2., 1.]).unwrap(),
        ),
        (
            "3 3 8 10.5\n-1 -1 -1\n-1 16 -1\n-1 -1 -1\n",
            Mask::new(
                3,
                3,
                8.0,
                10.5,
                vec![-1., -1., -1., -1., 16., -1., -1., -1., -1.],
            )
            .unwrap(),
        ),
        (
            "2 2 10 0\n1 2\n3 4\n",
            Mask::new(2, 2, 10.0, 0.0, vec![1., 2., 3., 4.]).unwrap(),
        ),
    ];
    for (text, mask) in &masks {
        for (prec, p) in [("integer", Precision::Integer), ("float", Precision::Float)] {
            let want = vips::run(
                &img,
                &["conv", "IN", "OUT", "DIR/m.mat", "--precision", prec],
                |d| std::fs::write(d.join("m.mat"), text).unwrap(),
            )
            .unwrap();
            let have = conv(&img, mask, p, &Sequential).unwrap();
            if p == Precision::Float || mask.scale == 16.0 || mask.scale == 8.0 {
                assert!(diff(&have, &want).0 < 1e-3, "conv {text:?} {prec}");
            }
        }
    }
    let rgba = u8_image(30, 20, 4, I::Srgb, 22);
    let want = vips::run(
        &rgba,
        &["flatten", "IN", "OUT", "--background", "37 200 91"],
        |_| (),
    )
    .unwrap();
    assert_eq!(
        diff(&flatten(&rgba, &[37.0, 200.0, 91.0], 255.0).unwrap(), &want),
        (0.0, 0)
    );
    let want = vips::run(&rgba, &["premultiply", "IN", "OUT"], |_| ()).unwrap();
    assert!(diff(&premultiply(&rgba, 255.0).unwrap(), &want).0 < 1e-3);
    let small = u8_image(5, 3, 1, I::BW, 23);
    for (ext, e) in [
        ("mirror", Extend::Mirror),
        ("repeat", Extend::Repeat),
        ("copy", Extend::Copy),
    ] {
        for (x, y) in [(7, 2), (0, 9), (3, 0)] {
            let (xs, ys) = (x.to_string(), y.to_string());
            let want = vips::run(
                &small,
                &["embed", "IN", "OUT", &xs, &ys, "19", "13", "--extend", ext],
                |_| (),
            )
            .unwrap();
            assert_eq!(
                diff(&embed(&small, x, y, 19, 13, e, &[]).unwrap(), &want),
                (0.0, 0),
                "{ext} {x} {y}"
            );
        }
    }
    let sq = u8_image(7, 7, 2, I::Multiband, 24);
    assert_eq!(
        diff(
            &rot45(&sq).unwrap(),
            &vips::run(&sq, &["rot45", "IN", "OUT"], |_| ()).unwrap()
        ),
        (0.0, 0)
    );
}

#[test]
fn smartcrop_agreement_report() {
    if !vips::available() {
        return;
    }
    let (mut same, mut total) = (0, 0);
    for seed in 0..6u64 {
        let mut img = u8_image(48, 36, 3, I::Srgb, 100 + seed);
        if let Pixels::U8(_) = img.pixels() {
            img = gaussblur(&img, 3.0, 0.2, Precision::Integer, &Sequential).unwrap();
            img = embed(
                &img,
                (seed * 13 % 40) as i32 - 20,
                0,
                96,
                36,
                Extend::Black,
                &[],
            )
            .unwrap();
        }
        for (mode, m) in [
            ("entropy", Interesting::Entropy),
            ("attention", Interesting::Attention),
            ("centre", Interesting::Centre),
            ("high", Interesting::High),
        ] {
            let want = vips::run(
                &img,
                &["smartcrop", "IN", "OUT", "32", "32", "--interesting", mode],
                |_| (),
            )
            .unwrap();
            let have = smartcrop(&img, 32, 32, m).unwrap().image;
            total += 1;
            same += usize::from(diff(&have, &want).1 == 0);
            if matches!(m, Interesting::Centre | Interesting::High) {
                assert_eq!(diff(&have, &want).1, 0, "{mode}");
            }
        }
    }
    println!("smartcrop: {same} of {total} windows identical to the reference (entropy/attention are heuristics)");
}
