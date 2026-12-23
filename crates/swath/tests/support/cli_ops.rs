//! The per-operation part of the command replay.
use libvips::ops::{self, *};
use libvips::{Result, VipsImage};
use swath as libvips;

use super::cli::{
    compass, conv_mask, crop, extend, int, interpretation, kernel, num, precision, size, Command,
};

fn format(name: &str) -> BandFormat {
    super::oracle::format_named(name)
}

fn angle(name: &str) -> Angle {
    match name {
        "d0" => Angle::D0,
        "d90" => Angle::D90,
        "d180" => Angle::D180,
        "d270" => Angle::D270,
        other => panic!("angle {other}"),
    }
}

pub fn run(c: &Command, inp: &VipsImage) -> Result<VipsImage> {
    let a = &c.args;
    let f = |k: &str| c.flags.get(k).and_then(|v| v.first()).map(String::as_str);
    let has = |k: &str| c.flags.contains_key(k);
    let none = c.flags.is_empty();
    match c.op.as_str() {
        "resize" if none => ops::resize(inp, num(&a[0])),
        "resize" => {
            let scale = num(&a[0]);
            let d = ResizeOptions::default();
            let o = ResizeOptions {
                kernel: f("kernel").map_or(d.kernel, kernel),
                gap: f("gap").map_or(d.gap, num),
                vscale: f("vscale").map_or(scale, num),
            };
            ops::resize_with_opts(inp, scale, &o)
        }
        "reduce" => ops::reduce(inp, num(&a[0]), num(&a[1])),
        "shrink" => ops::shrink(inp, num(&a[0]), num(&a[1])),
        "cast" if has("shift") => {
            ops::cast_with_opts(inp, format(&a[0]), &CastOptions { shift: true })
        }
        "cast" => ops::cast(inp, format(&a[0])),
        "colourspace" => ops::colourspace(inp, interpretation(&a[0])),
        "conv" => {
            let o = ConvOptions {
                precision: precision(f("precision").unwrap()),
                ..Default::default()
            };
            ops::conv_with_opts(inp, &conv_mask(), &o)
        }
        "crop" | "extract_area" => {
            ops::extract_area(inp, int(&a[0]), int(&a[1]), int(&a[2]), int(&a[3]))
        }
        "embed" => {
            let background = c
                .flags
                .get("background")
                .map_or(vec![], |v| v.iter().map(|s| num(s)).collect());
            let o = EmbedOptions {
                extend: f("extend").map_or(Extend::Black, extend),
                background,
            };
            ops::embed_with_opts(inp, int(&a[0]), int(&a[1]), int(&a[2]), int(&a[3]), &o)
        }
        "flatten" if none => ops::flatten(inp),
        "flatten" => {
            let background = c.flags["background"].iter().map(|s| num(s)).collect();
            ops::flatten_with_opts(
                inp,
                &FlattenOptions {
                    background,
                    ..Default::default()
                },
            )
        }
        "flip" if a[0] == "horizontal" => ops::flip(inp, Direction::Horizontal),
        "flip" => ops::flip(inp, Direction::Vertical),
        "gaussblur" if none => ops::gaussblur(inp, num(&a[0])),
        "gaussblur" => {
            let o = GaussblurOptions {
                precision: precision(f("precision").unwrap()),
                ..Default::default()
            };
            ops::gaussblur_with_opts(inp, num(&a[0]), &o)
        }
        "gravity" => ops::gravity(inp, compass(&a[0]), int(&a[1]), int(&a[2])),
        "invert" => ops::invert(inp),
        "linear" => {
            let (mut x, mut y) = (vec![num(&a[0])], vec![num(&a[1])]);
            if has("uchar") {
                ops::linear_with_opts(inp, &mut x, &mut y, &LinearOptions { uchar: true })
            } else {
                ops::linear(inp, &mut x, &mut y)
            }
        }
        "rot" => ops::rot(inp, angle(&a[0])),
        "sharpen" if none => ops::sharpen(inp),
        "sharpen" => {
            let d = SharpenOptions::default();
            let g = |k: &str, dv: f64| f(k).map_or(dv, num);
            let o = SharpenOptions {
                sigma: g("sigma", d.sigma),
                x1: g("x1", d.x1),
                y2: g("y2", d.y2),
                y3: g("y3", d.y3),
                m1: g("m1", d.m1),
                m2: g("m2", d.m2),
            };
            ops::sharpen_with_opts(inp, &o)
        }
        "smartcrop" => ops::smartcrop(inp, int(&a[0]), int(&a[1])),
        "thumbnail" | "thumbnail_image" if none => ops::thumbnail_image(inp, int(&a[0])),
        "thumbnail" | "thumbnail_image" => {
            let width = int(&a[0]);
            let o = ThumbnailImageOptions {
                height: f("height").map_or(width, int),
                size: f("size").map_or(Size::Both, size),
                crop: f("crop").map_or(Interesting::None, crop),
                linear: has("linear"),
                ..Default::default()
            };
            ops::thumbnail_image_with_opts(inp, width, &o)
        }
        other => panic!("no replay for `{other}`"),
    }
}
