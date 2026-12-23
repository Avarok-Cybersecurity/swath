//! Matrix images: `image_new_matrix*`, the matrix text format through `new_from_file`
//! (docs/spec/04 "conv"; header and error texts measured with `vips matrixprint` and
//! `vipsheader -f scale` 8.19), and `conv` with the mask's scale and offset. The last test is the
//! vips-bench sharpen, compared with `vips conv in.png out.png mask.con --precision integer`.
use std::process::Command;

use libvips::error::Error;
use libvips::ops::{self, BandFormat, ConvOptions, Interpretation, Precision};
use libvips::{VipsApp, VipsImage};
use swath as libvips;

mod support;

const BENCH_MASK: &str = "3 3 8 0\n-1 -1 -1\n-1 16 -1\n-1 -1 -1\n";

fn file(name: &str, text: &str) -> String {
    let path = support::scratch("matrix").join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

fn ramp() -> VipsImage {
    let (w, h) = (23, 17);
    let px: Vec<u8> = (0..w * h).map(|i| ((i * 37) % 256) as u8).collect();
    VipsImage::new_from_memory(&px, w, h, 1, BandFormat::Uchar).unwrap()
}

#[test]
fn built_matrices_have_scale_one_and_offset_zero() {
    let m = VipsImage::image_new_matrix_from_array(3, 1, &[1.0, 2.0, 1.0]).unwrap();
    assert_eq!((m.get_scale(), m.get_offset()), (1.0, 0.0));
    let z = VipsImage::image_new_matrix(2, 2).unwrap();
    assert_eq!((z.get_scale(), z.get_offset()), (1.0, 0.0));
}

#[test]
fn matrix_files_load_with_their_scale_and_offset() {
    let m = VipsImage::new_from_file(&file("mask.con", BENCH_MASK)).unwrap();
    assert_eq!((m.get_width(), m.get_height(), m.get_bands()), (3, 3, 1));
    assert_eq!(m.get_format().unwrap(), BandFormat::Double);
    assert_eq!(m.get_interpretation().unwrap(), Interpretation::BW);
    assert_eq!((m.get_scale(), m.get_offset()), (8.0, 0.0));
    let want: Vec<u8> = [-1.0f64, -1.0, -1.0, -1.0, 16.0, -1.0, -1.0, -1.0, -1.0]
        .iter()
        .flat_map(|v| v.to_ne_bytes())
        .collect();
    assert_eq!(m.image_write_to_memory(), want);
    let m = VipsImage::new_from_file(&file("d.mat", "2 1 4 3\n1\t2\n")).unwrap();
    assert_eq!((m.get_scale(), m.get_offset()), (4.0, 3.0));
    let m = VipsImage::new_from_file(&file("plain.txt", "2 1\r\n1 2")).unwrap();
    assert_eq!(
        (m.get_scale(), m.get_offset(), m.get_width()),
        (1.0, 0.0, 2)
    );
}

#[test]
fn bad_matrix_files_report_the_reference_texts() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("matrix", false).unwrap();
    let init =
        Error::InitializationError("VipsImage:new_from_file - Could not initialise VipsImage");
    let short = file("short.con", "2 2 1 0\n1 2\n3\n");
    let bad = file("bad.con", "2 1 1 0\n1 x\n");
    let comment = file("comment.con", "# c\n2 1\n1 2\n");
    let zero = file("zero.con", "2 1 0 0\n1 2\n");
    let opts = format!("{}[shrink=2]", file("opts.con", BENCH_MASK));
    for (name, text) in [
        (short, "matrixload: line 1 too short\n".to_string()),
        (bad, "matrixload: bad number \"x\"\n".to_string()),
        (
            comment.clone(),
            format!("VipsForeignLoad: \"{comment}\" is not a known file format\n"),
        ),
        (
            zero.clone(),
            format!("VipsForeignLoad: \"{zero}\" is not a known file format\n"),
        ),
        (opts, "matrixload: no property named `shrink'\n".to_string()),
    ] {
        app.error_clear();
        assert_eq!(VipsImage::new_from_file(&name).unwrap_err(), init, "{name}");
        assert_eq!(app.error_buffer().unwrap(), text, "{name}");
    }
    app.error_clear();
}

#[test]
fn conv_divides_by_the_mask_scale_and_adds_its_offset() {
    let img = ramp();
    let o = ConvOptions {
        precision: Precision::Float,
        ..ConvOptions::default()
    };
    let unit = VipsImage::image_new_matrix_from_array(1, 1, &[1.0]).unwrap();
    let scaled = VipsImage::new_from_file(&file("s.con", "1 1 4 10\n1\n")).unwrap();
    let a = ops::conv_with_opts(&img, &unit, &o)
        .unwrap()
        .image_write_to_memory();
    let b = ops::conv_with_opts(&img, &scaled, &o)
        .unwrap()
        .image_write_to_memory();
    let f = |v: &[u8]| {
        v.chunks_exact(4)
            .map(|c| f32::from_ne_bytes(c.try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    for (x, y) in f(&a).into_iter().zip(f(&b)) {
        assert_eq!(y, x / 4.0 + 10.0);
    }
}

#[test]
fn the_bench_sharpen_matches_vips_conv() {
    let mask_path = file("sharpen-mask.con", BENCH_MASK);
    let img = ramp();
    let mask = VipsImage::new_from_file(&mask_path).unwrap();
    let ours = ops::conv_with_opts(
        &img,
        &mask,
        &ConvOptions {
            precision: Precision::Integer,
            ..ConvOptions::default()
        },
    )
    .unwrap();
    assert_eq!(ours.get_format().unwrap(), BandFormat::Uchar);
    let dir = support::scratch("matrix");
    let (src, out) = (dir.join("ramp.png"), dir.join("vips-conv.png"));
    img.image_write_to_file(src.to_str().unwrap()).unwrap();
    let run = Command::new("vips")
        .args([
            "conv",
            src.to_str().unwrap(),
            out.to_str().unwrap(),
            &mask_path,
            "--precision",
            "integer",
        ])
        .output();
    let Ok(run) = run else {
        println!("NOTICE: `vips` is not on PATH; the comparison with vips conv is skipped");
        return;
    };
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let theirs = VipsImage::new_from_file(out.to_str().unwrap()).unwrap();
    assert_eq!(ours.image_write_to_memory(), theirs.image_write_to_memory());
}
