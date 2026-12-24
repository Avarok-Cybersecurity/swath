//! A JPEG saved as JPEG with nothing applied passes its Y/Cb/Cr planes to the encoder, with no
//! colour conversion either way (docs/design/08-pipeline.md): the same bytes at every worker
//! count, at least as close to the source as the RGB path. Anything applied first keeps the
//! RGB path, whose entropy-coded data is that of the `vips` CLI (a black-box oracle; the
//! segments before it differ by the CLI's own metadata, as in swath-jpeg's enc_vips_parity.rs).
use std::process::Command;

use libvips::ops::{self, BandFormat};
use libvips::{VipsApp, VipsImage};
use swath as libvips;

mod support;

/// The rounding allowance of swath-jpeg's tests/planes.rs (a few hundredths of a dB, either
/// way, between the two paths on small images).
const ROUNDING_DB: f64 = 0.05;

/// A `w × h` JPEG of `bands` bands whose chroma varies, saved with `opts`.
fn jpeg(w: i32, h: i32, bands: i32, opts: &str) -> Vec<u8> {
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
                ((x ^ y) * 5) as u8,
            ]
        })
        .collect::<Vec<u8>>()
        .chunks(3)
        .flat_map(|p| p[..bands as usize].to_vec())
        .collect();
    let img = VipsImage::new_from_memory(&px, w, h, bands, BandFormat::Uchar).unwrap();
    img.image_write_to_buffer(&format!(".jpg[{opts}]")).unwrap()
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let se: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| (*x as f64 - *y as f64).powi(2))
        .sum();
    10.0 * (255.0f64.powi(2) / (se / a.len() as f64)).log10()
}

fn pixels(jpeg: &[u8]) -> Vec<u8> {
    VipsImage::new_from_buffer(jpeg, "")
        .unwrap()
        .image_write_to_memory()
}

#[test]
fn untouched_jpegs_save_their_planes() {
    let _g = support::buffer_lock();
    let app = VipsApp::new("transcode", false).unwrap();
    for (w, h) in [(1, 1), (17, 33), (77, 45), (130, 9), (255, 257)] {
        for (bands, opts) in [
            (3, "Q=75"),
            (3, "Q=95"),
            (3, "Q=90,subsample-mode=off"),
            (1, "Q=80"),
        ] {
            let src = jpeg(w, h, bands, opts);
            let what = format!("{w}x{h}x{bands} {opts}");
            let mut outs = Vec::new();
            for workers in [1, 3, 8] {
                app.concurrency_set(workers);
                let img = VipsImage::new_from_buffer(&src, "").unwrap();
                outs.push(ops::jpegsave_buffer(&img).unwrap());
            }
            app.concurrency_set(0);
            assert!(outs.iter().all(|o| *o == outs[0]), "{what}: workers");
            let img = VipsImage::new_from_buffer(&src, "").unwrap();
            let computed = ops::cast(&img, BandFormat::Uchar).unwrap();
            let rgb = ops::jpegsave_buffer(&computed).unwrap();
            let source = img.image_write_to_memory();
            let (p, r) = (pixels(&outs[0]), pixels(&rgb));
            // A 4:2:0 source keeps its own chroma instead of a re-averaged copy of it.
            if bands == 3 && w > 8 && opts == "Q=75" {
                assert!(outs[0] != rgb, "{what}: the planes were not passed");
            }
            if p != r {
                let margin = psnr(&p, &source) - psnr(&r, &source);
                assert!(margin >= -ROUNDING_DB, "{what}: {margin:.3} dB");
            }
        }
    }
}

/// Runs the `vips` CLI; `None` when it is not installed.
fn vips(args: &[&str]) -> Option<()> {
    let o = Command::new("vips").args(args).output().ok()?;
    assert!(
        o.status.success(),
        "vips {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Some(())
}

/// The entropy-coded data after SOS, to EOI.
fn scan_data(jpeg: &[u8]) -> &[u8] {
    let mut i = 2;
    loop {
        let len = usize::from(u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]));
        if jpeg[i + 1] == 0xDA {
            return &jpeg[i + 2 + len..];
        }
        i += 2 + len;
    }
}

#[test]
fn touched_jpegs_keep_the_bytes_of_vips() {
    let _g = support::buffer_lock();
    let dir = support::scratch("transcode");
    let path = |n: &str| dir.join(n).to_string_lossy().into_owned();
    for (w, h, bands) in [(77, 45, 3), (130, 9, 3), (40, 31, 1)] {
        let src = jpeg(w, h, bands, "Q=90");
        std::fs::write(path("in.jpg"), &src).unwrap();
        let (cw, ch) = ((w - 1).to_string(), h.to_string());
        let args = [
            "extract_area",
            &path("in.jpg"),
            &path("out.jpg[keep=none]"),
            "1",
            "0",
            &cw,
            &ch,
        ];
        if vips(&args).is_none() {
            assert!(
                std::env::var_os("SWATH_REQUIRE_VIPS").is_none(),
                "vips is required"
            );
            eprintln!("NOTICE: `vips` not on PATH; skipping");
            return;
        }
        let img = VipsImage::new_from_buffer(&src, "").unwrap();
        let crop = ops::extract_area(&img, 1, 0, w - 1, h).unwrap();
        let ours = ops::jpegsave_buffer(&crop).unwrap();
        let theirs = std::fs::read(path("out.jpg")).unwrap();
        assert!(
            scan_data(&ours) == scan_data(&theirs),
            "{w}x{h}x{bands}: {} vs {} bytes",
            ours.len(),
            theirs.len()
        );
    }
}
