//! Differential test against the installed `vips` CLI, used as a black-box oracle (clean room:
//! only its outputs are read). Skips with a notice when `vips` is not on PATH. Commands run:
//! `vips black`-free inputs are written by swath as PNG, then e.g.
//! `vips thumbnail in.png out.v 37` and `vips resize in.png out.png 0.3` are compared with swath.
use std::path::Path;
use std::process::Command;

use libvips::ops::{self, BandFormat};
use libvips::VipsImage;
use swath as libvips;

mod support;

fn vips(args: &[&str]) -> Option<()> {
    match Command::new("vips").args(args).output() {
        Ok(o) if o.status.success() => Some(()),
        Ok(o) => panic!(
            "vips {args:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(_) => None,
    }
}

fn input(dir: &Path) -> (String, VipsImage) {
    let (w, h) = (97, 61);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend([
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                ((x ^ y) * 9 % 256) as u8,
            ]);
        }
    }
    let img = VipsImage::new_from_memory(&px, w, h, 3, BandFormat::Uchar).unwrap();
    let path = dir.join("in.png").to_string_lossy().into_owned();
    img.image_write_to_file(&path).unwrap();
    (path, img)
}

fn max_diff(a: &VipsImage, b: &VipsImage) -> u8 {
    assert_eq!(
        (a.get_width(), a.get_height(), a.get_bands()),
        (b.get_width(), b.get_height(), b.get_bands())
    );
    a.image_write_to_memory()
        .iter()
        .zip(b.image_write_to_memory())
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap()
}

#[test]
fn swath_matches_the_vips_cli() {
    let dir = support::scratch("differential");
    let (src, img) = input(&dir);
    let out = |n: &str| dir.join(n).to_string_lossy().into_owned();
    if vips(&["--version"]).is_none() {
        println!("NOTICE: `vips` is not on PATH; differential test skipped");
        return;
    }
    let cases: Vec<(Vec<String>, VipsImage, u8)> = vec![
        (
            vec!["thumbnail".into(), src.clone(), out("t.png"), "37".into()],
            ops::thumbnail(&src, 37).unwrap(),
            1,
        ),
        (
            vec!["resize".into(), src.clone(), out("r.png"), "0.3".into()],
            ops::resize(&img, 0.3).unwrap(),
            1,
        ),
        (
            vec![
                "flip".into(),
                src.clone(),
                out("f.png"),
                "horizontal".into(),
            ],
            ops::flip(&img, ops::Direction::Horizontal).unwrap(),
            0,
        ),
        (
            vec!["rot".into(), src.clone(), out("o.png"), "d90".into()],
            ops::rot(&img, ops::Angle::D90).unwrap(),
            0,
        ),
        (
            vec!["invert".into(), src.clone(), out("i.png")],
            ops::invert(&img).unwrap(),
            0,
        ),
        (
            vec!["gaussblur".into(), src.clone(), out("g.png"), "1.5".into()],
            ops::gaussblur(&img, 1.5).unwrap(),
            1,
        ),
        // A smaller canvas: (60 - 97) / 2 = -18.5 is placed at -18 (towards zero), not the floor.
        (
            vec![
                "gravity".into(),
                src.clone(),
                out("v.png"),
                "centre".into(),
                "60".into(),
                "40".into(),
            ],
            ops::gravity(&img, ops::CompassDirection::Centre, 60, 40).unwrap(),
            0,
        ),
        (
            vec![
                "gravity".into(),
                src.clone(),
                out("w.png"),
                "south-west".into(),
                "120".into(),
                "64".into(),
            ],
            ops::gravity(&img, ops::CompassDirection::SouthWest, 120, 64).unwrap(),
            0,
        ),
        (
            vec![
                "extract_area".into(),
                src.clone(),
                out("e.png"),
                "5".into(),
                "7".into(),
                "20".into(),
                "11".into(),
            ],
            ops::extract_area(&img, 5, 7, 20, 11).unwrap(),
            0,
        ),
    ];
    for (args, ours, tol) in cases {
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        vips(&argv).unwrap();
        let theirs = VipsImage::new_from_file(&args[2]).unwrap();
        let d = max_diff(&ours, &theirs);
        assert!(d <= tol, "vips {argv:?}: max difference {d} > {tol}");
    }
}
