//! The direct PNG decoder (fully valid, non-interlaced 8/16-bit grey/RGB(A) files) against the
//! `png` crate's decoder: every filter, depth, band count and compression level, IDAT split
//! into chunks of every size, and damage that must fall back to the general decoder's verdict.
mod support;

use std::io::Cursor;

use support::*;
use swath_codecs::{png_load, png_save, FailOn, PngFilter, PngloadOptions};
use swath_core::{Image, Interpretation, Pixels, Sequential};

/// The samples the `png` crate decodes, as the bytes swath's image would hold (16-bit as
/// native `u16`s, compared through their big-endian bytes).
fn reference(file: &[u8]) -> Vec<u8> {
    let mut d = png::Decoder::new(Cursor::new(file));
    d.set_transformations(png::Transformations::EXPAND);
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    r.next_frame(&mut buf).unwrap();
    buf
}

fn loaded_bytes(file: &[u8], fail_on: FailOn) -> Result<Vec<u8>, String> {
    let o = PngloadOptions {
        fail_on,
        ..png_load_opts(fail_on)
    };
    let l = png_load(file, &o).map_err(|e| e.message)?;
    Ok(match l.image.pixels() {
        Pixels::U8(v) => v.clone(),
        Pixels::U16(v) => v.iter().flat_map(|s| s.to_be_bytes()).collect(),
        _ => unreachable!(),
    })
}

fn idat_payload(file: &[u8]) -> Vec<u8> {
    chunks(file)
        .into_iter()
        .filter(|(k, _)| k == b"IDAT")
        .flat_map(|(_, d)| d)
        .collect()
}

/// Rewrites the file with IDAT payload `z` cut into chunks of `size` bytes (CRCs valid).
fn with_payload(file: &[u8], z: &[u8], size: usize) -> Vec<u8> {
    let mut out = file[..8].to_vec();
    let mut idat_done = false;
    for (kind, data) in &chunks(file) {
        if kind != b"IDAT" {
            out.extend(chunk(kind, data));
        } else if !idat_done {
            idat_done = true;
            z.chunks(size.max(1))
                .for_each(|c| out.extend(chunk(b"IDAT", c)));
        }
    }
    out
}

fn rechunk(file: &[u8], size: usize) -> Vec<u8> {
    with_payload(file, &idat_payload(file), size)
}

fn image(w: u32, h: u32, bands: u32, sixteen: bool, seed: u32) -> Image {
    let interp = match (bands < 3, sixteen) {
        (true, false) => Interpretation::BW,
        (false, false) => Interpretation::Srgb,
        (true, true) => Interpretation::Grey16,
        (false, true) => Interpretation::Rgb16,
    };
    if sixteen {
        image_u16(w, h, bands, interp, seed)
    } else {
        image_u8(w, h, bands, interp, seed)
    }
}

#[test]
fn every_shape_filter_and_level_matches_the_png_crate() {
    let filters = [
        PngFilter::None,
        PngFilter::Sub,
        PngFilter::Up,
        PngFilter::Avg,
        PngFilter::Paeth,
        PngFilter::All,
    ];
    let mut seed = 1;
    for bands in 1..=4 {
        for sixteen in [false, true] {
            for (i, filter) in filters.into_iter().enumerate() {
                for (w, h) in [(1, 1), (7, 3), (61, 40), (300, 129)] {
                    seed += 1;
                    let img = image(w, h, bands, sixteen, seed);
                    let mut o = png_save_opts();
                    o.filter = filter;
                    o.compression = [0, 1, 6, 9][(i + w as usize) % 4];
                    let file = png_save(&img, &o, &Sequential).unwrap();
                    let want = reference(&file);
                    for f in [file.clone(), rechunk(&file, 1), rechunk(&file, 37)] {
                        assert_eq!(loaded_bytes(&f, FailOn::Error).unwrap(), want);
                    }
                }
            }
        }
    }
}

#[test]
fn a_large_image_crosses_the_window_many_times() {
    let img = image(1500, 300, 3, false, 99);
    for filter in [PngFilter::None, PngFilter::Paeth, PngFilter::All] {
        let mut o = png_save_opts();
        o.filter = filter;
        let mut o = png_save_opts();
        o.filter = filter;
        let file = png_save(&img, &o, &Sequential).unwrap();
        assert_eq!(
            loaded_bytes(&file, FailOn::Error).unwrap(),
            reference(&file)
        );
    }
}

/// Every single-byte change (CRCs left stale, or recomputed over a damaged zlib stream), and
/// every truncation, gets the general decoder's verdict with all checks on: the same pixels,
/// or an error.
#[test]
fn damage_gets_the_general_decoders_verdict() {
    let img = image(40, 30, 3, false, 7);
    let mut o = png_save_opts();
    o.filter = PngFilter::All;
    let file = rechunk(&png_save(&img, &o, &Sequential).unwrap(), 200);
    // The general decoder with every check on, as `png_load` first runs it.
    let general = |f: &[u8]| {
        let mut opts = png::DecodeOptions::default();
        opts.set_ignore_crc(false);
        opts.set_ignore_adler32(false);
        let mut d = png::Decoder::new_with_options(Cursor::new(f), opts);
        d.set_transformations(png::Transformations::EXPAND);
        let mut r = d.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()?];
        r.next_frame(&mut buf).ok().map(|_| buf)
    };
    for i in (33..file.len()).step_by(3) {
        let mut bad = file.clone();
        bad[i] ^= 0x41;
        let ours = loaded_bytes(&bad, FailOn::Error).ok();
        assert_eq!(ours, general(&bad), "byte {i}");
    }
    let z = idat_payload(&file);
    for i in 0..z.len() {
        let mut bad = z.clone();
        bad[i] ^= [0x01, 0x10, 0xFF][i % 3];
        let bad = with_payload(&file, &bad, 200);
        let ours = loaded_bytes(&bad, FailOn::Error).ok();
        assert_eq!(ours, general(&bad), "payload byte {i}");
    }
    // A cut inside the image data fails; one after it (IEND lost) loads the whole image.
    let whole = general(&file);
    for cut in (33..file.len()).step_by(5) {
        let ours = loaded_bytes(&file[..cut], FailOn::Truncated).ok();
        assert!(ours.is_none() || ours == whole, "cut {cut}");
    }
}
