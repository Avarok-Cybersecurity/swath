//! Replays an oracle's `vips <op> in.v out.v ...` command line through the public API, the way
//! a `libvips` crate user would write the same call (plain form when no option is given,
//! `_with_opts` with `..Default::default()` otherwise).
use std::collections::HashMap;

use libvips::ops::*;
use libvips::VipsImage;
use swath as libvips;

/// A parsed command: operation, positional arguments after `in.v out.v`, and `--flag values`.
pub struct Command {
    pub op: String,
    pub args: Vec<String>,
    pub flags: HashMap<String, Vec<String>>,
}

pub fn parse(command: &str) -> Command {
    let tokens: Vec<&str> = command.split_whitespace().collect();
    assert_eq!(tokens[0], "vips", "{command}");
    let mut args = Vec::new();
    let mut flags: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for t in &tokens[2..] {
        if let Some(f) = t.strip_prefix("--") {
            current = Some(f.to_string());
            flags.entry(f.to_string()).or_default();
        } else if let Some(f) = &current {
            flags.get_mut(f).unwrap().push(t.to_string());
        } else {
            args.push(t.to_string());
        }
    }
    // Drop the in/out file names.
    let args = args.into_iter().filter(|a| !a.ends_with(".v")).collect();
    Command {
        op: tokens[1].to_string(),
        args,
        flags,
    }
}

pub fn num(s: &str) -> f64 {
    s.parse().unwrap_or_else(|_| panic!("number {s}"))
}

pub fn int(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| panic!("integer {s}"))
}

pub fn kernel(name: &str) -> Kernel {
    match name {
        "nearest" => Kernel::Nearest,
        "linear" => Kernel::Linear,
        "cubic" => Kernel::Cubic,
        "mitchell" => Kernel::Mitchell,
        "lanczos2" => Kernel::Lanczos2,
        "lanczos3" => Kernel::Lanczos3,
        "mks2013" => Kernel::Mks2013,
        "mks2021" => Kernel::Mks2021,
        other => panic!("kernel {other}"),
    }
}

pub fn interpretation(name: &str) -> Interpretation {
    match name {
        "b-w" => Interpretation::BW,
        "srgb" => Interpretation::Srgb,
        "scrgb" => Interpretation::Scrgb,
        "lab" => Interpretation::Lab,
        "labs" => Interpretation::Labs,
        "lch" => Interpretation::Lch,
        "xyz" => Interpretation::Xyz,
        "cmyk" => Interpretation::Cmyk,
        "hsv" => Interpretation::Hsv,
        "rgb16" => Interpretation::Rgb16,
        "grey16" => Interpretation::Grey16,
        "oklab" => Interpretation::Oklab,
        "oklch" => Interpretation::Oklch,
        "multiband" => Interpretation::Multiband,
        other => panic!("interpretation {other}"),
    }
}

pub fn extend(name: &str) -> Extend {
    match name {
        "black" => Extend::Black,
        "copy" => Extend::Copy,
        "repeat" => Extend::Repeat,
        "mirror" => Extend::Mirror,
        "white" => Extend::White,
        "background" => Extend::Background,
        other => panic!("extend {other}"),
    }
}

pub fn compass(name: &str) -> CompassDirection {
    match name {
        "centre" => CompassDirection::Centre,
        "north" => CompassDirection::North,
        "south" => CompassDirection::South,
        "east" => CompassDirection::East,
        "west" => CompassDirection::West,
        "north-east" => CompassDirection::NorthEast,
        "south-east" => CompassDirection::SouthEast,
        "south-west" => CompassDirection::SouthWest,
        "north-west" => CompassDirection::NorthWest,
        other => panic!("gravity {other}"),
    }
}

pub fn crop(name: &str) -> Interesting {
    match name {
        "none" => Interesting::None,
        "centre" => Interesting::Centre,
        "entropy" => Interesting::Entropy,
        "attention" => Interesting::Attention,
        "low" => Interesting::Low,
        "high" => Interesting::High,
        "all" => Interesting::All,
        other => panic!("crop {other}"),
    }
}

pub fn size(name: &str) -> Size {
    match name {
        "both" => Size::Both,
        "up" => Size::Up,
        "down" => Size::Down,
        "force" => Size::Force,
        other => panic!("size {other}"),
    }
}

pub fn precision(name: &str) -> Precision {
    match name {
        "integer" => Precision::Integer,
        "float" => Precision::Float,
        "approximate" => Precision::Approximate,
        other => panic!("precision {other}"),
    }
}

/// The 3x3 sharpening mask (scale 8) of the conv oracle cases, with the scale folded in: the
/// reference's `image_new_matrix_from_array` gives scale 1.
pub fn conv_mask() -> VipsImage {
    let m: Vec<f64> = [-1.0, -1.0, -1.0, -1.0, 16.0, -1.0, -1.0, -1.0, -1.0]
        .iter()
        .map(|v| v / 8.0)
        .collect();
    VipsImage::image_new_matrix_from_array(3, 3, &m).expect("mask")
}
