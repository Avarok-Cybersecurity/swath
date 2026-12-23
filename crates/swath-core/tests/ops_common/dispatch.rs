//! Runs a `vips <op> in.v out.v …` command line of the oracle with swath.
use swath_core::colour::colourspace;
use swath_core::ops::*;
use swath_core::{BandFormat, Error, Image, Sequential};

use super::interp;

/// The value after `--name`, if present.
fn opt<'a>(args: &'a [&'a str], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| *a == name)
        .and_then(|i| args.get(i + 1).copied())
}

fn num(s: &str) -> f64 {
    s.parse().unwrap_or_else(|_| panic!("number {s}"))
}

/// Numbers after `--name` up to the next option.
fn nums(args: &[&str], name: &str) -> Vec<f64> {
    match args.iter().position(|a| *a == name) {
        Some(i) => args[i + 1..]
            .iter()
            .take_while(|a| !a.starts_with("--"))
            .map(|a| num(a))
            .collect(),
        None => Vec::new(),
    }
}

/// Positional arguments after `in.v out.v`.
fn positional<'a>(args: &'a [&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with("--") {
            i += 1 + usize::from(!matches!(args[i], "--uchar" | "--shift"));
            if args[i - 1] == "--background" {
                while i < args.len() && !args[i].starts_with("--") {
                    i += 1;
                }
            }
        } else {
            out.push(args[i]);
            i += 1;
        }
    }
    out
}

/// The conv mask the oracle's notes describe.
fn note_mask(note: &str) -> Mask {
    assert!(
        note.contains("3x3, scale 8, offset 0"),
        "unexpected mask note {note}"
    );
    let c = vec![-1.0, -1.0, -1.0, -1.0, 16.0, -1.0, -1.0, -1.0, -1.0];
    Mask::new(3, 3, 8.0, 0.0, c).unwrap()
}

/// `Ok(None)` when the command is not swath's to run (resampling) or needs an unsupported
/// feature.
pub fn run(cmd: &str, note: &str, img: &Image) -> Result<Option<Image>, Error> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    let (op, args) = (words[1], &words[4..]);
    let p = positional(args);
    let ex = &Sequential;
    let prec = |default| match opt(args, "--precision") {
        Some("float") => Precision::Float,
        Some("integer") => Precision::Integer,
        _ => default,
    };
    Ok(Some(match op {
        "gaussblur" => gaussblur(img, num(p[0]), 0.2, prec(Precision::Integer), ex)?,
        "sharpen" => {
            let g = |n, d| opt(args, n).map_or(d, num);
            let s = Sharpen {
                sigma: g("--sigma", 0.5),
                x1: g("--x1", 2.0),
                y2: g("--y2", 10.0),
                y3: g("--y3", 20.0),
                m1: g("--m1", 0.0),
                m2: g("--m2", 3.0),
            };
            sharpen(img, &s, ex)?
        }
        "embed" => {
            let ext = match opt(args, "--extend") {
                Some("copy") => Extend::Copy,
                Some("repeat") => Extend::Repeat,
                Some("mirror") => Extend::Mirror,
                Some("white") => Extend::White,
                Some("background") => Extend::Background,
                _ => Extend::Black,
            };
            let n: Vec<i32> = p.iter().map(|s| s.parse().unwrap()).collect();
            embed(
                img,
                n[0],
                n[1],
                n[2],
                n[3],
                ext,
                &nums(args, "--background"),
            )?
        }
        "gravity" => {
            let d = match p[0] {
                "centre" => CompassDirection::Centre,
                "north" => CompassDirection::North,
                "south-east" => CompassDirection::SouthEast,
                "west" => CompassDirection::West,
                other => panic!("direction {other}"),
            };
            gravity(
                img,
                d,
                p[1].parse().unwrap(),
                p[2].parse().unwrap(),
                Extend::Black,
                &[],
            )?
        }
        "flip" => flip(
            img,
            if p[0] == "horizontal" {
                Direction::Horizontal
            } else {
                Direction::Vertical
            },
        )?,
        "rot" => rot(
            img,
            match p[0] {
                "d90" => Angle::D90,
                "d180" => Angle::D180,
                "d270" => Angle::D270,
                _ => Angle::D0,
            },
        )?,
        "invert" => invert(img)?,
        "linear" => linear(img, &[num(p[0])], &[num(p[1])], args.contains(&"--uchar"))?,
        "cast" => {
            let f = match p[0] {
                "uchar" => BandFormat::Uchar,
                "ushort" => BandFormat::Ushort,
                "float" => BandFormat::Float,
                "double" => BandFormat::Double,
                _ => return Ok(None),
            };
            cast(img, f, args.contains(&"--shift"))?
        }
        "colourspace" => match p[0] {
            "oklab" | "cmyk" => return Ok(None),
            "labs" => colourspace(img, interp("lab"), img.interpretation, ex)?,
            t => colourspace(img, interp(t), img.interpretation, ex)?,
        },
        "flatten" => {
            let bg = nums(args, "--background");
            flatten(
                img,
                if bg.is_empty() { &[0.0] } else { &bg },
                default_max_alpha(img.interpretation),
            )?
        }
        "extract_area" | "crop" => {
            let n: Vec<i32> = p.iter().map(|s| s.parse().unwrap()).collect();
            extract_area(img, n[0], n[1], n[2], n[3])?
        }
        "smartcrop" => {
            smartcrop(
                img,
                p[0].parse().unwrap(),
                p[1].parse().unwrap(),
                Interesting::Attention,
            )?
            .image
        }
        "conv" => conv(img, &note_mask(note), prec(Precision::Float), ex)?,
        _ => return Ok(None),
    }))
}
