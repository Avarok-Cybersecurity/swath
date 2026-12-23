//! `fail_on` grading of damaged PNGs. The expectations are the oracle's exit codes for the same
//! damage applied to a 64x48 RGB PNG: `vips copy "f.png[fail_on=L]" o.v` for L in none,
//! truncated, error, warning (0 = loads).
mod support;

use support::*;
use swath_codecs::{png_load, png_save, FailOn};
use swath_core::{Interpretation, Pixels, Sequential};

const LEVELS: [FailOn; 4] = [
    FailOn::None,
    FailOn::Truncated,
    FailOn::Error,
    FailOn::Warning,
];

fn source() -> (swath_core::Image, Vec<u8>) {
    let img = image_u8(64, 48, 3, Interpretation::Srgb, 9);
    let mut o = png_save_opts();
    o.keep = KEEP_NONE;
    let file = png_save(&img, &o, &Sequential).unwrap();
    (img, file)
}

fn idat_offset(file: &[u8]) -> usize {
    file.windows(4).position(|w| w == b"IDAT").unwrap() + 4
}

fn idat_len(file: &[u8]) -> usize {
    let at = idat_offset(file) - 8;
    u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize
}

fn outcomes(file: &[u8]) -> [bool; 4] {
    LEVELS.map(|l| png_load(file, &png_load_opts(l)).is_ok())
}

#[test]
fn intact_file_loads_at_every_level() {
    let (img, file) = source();
    assert_eq!(outcomes(&file), [true; 4]);
    let l = png_load(&file, &png_load_opts(FailOn::Warning)).unwrap();
    assert_eq!((l.image.pixels(), l.warning), (img.pixels(), None));
}

#[test]
fn truncated_data_loads_only_with_fail_on_none() {
    let (_, file) = source();
    let cut = &file[..file.len() / 2];
    assert_eq!(outcomes(cut), [true, false, false, false]);
    let l = png_load(cut, &png_load_opts(FailOn::None)).unwrap();
    assert!(l.warning.is_some());
    assert_eq!((l.image.width(), l.image.height()), (64, 48));
}

#[test]
fn partial_rows_are_kept_and_the_rest_is_zero() {
    let (img, file) = source();
    let cut = &file[..idat_offset(&file) + idat_len(&file) / 2];
    let l = png_load(cut, &png_load_opts(FailOn::None)).unwrap();
    let (Pixels::U8(got), Pixels::U8(want)) = (l.image.pixels(), img.pixels()) else {
        panic!()
    };
    let row = 64 * 3;
    let good = got
        .chunks(row)
        .zip(want.chunks(row))
        .take_while(|(g, w)| g == w)
        .count();
    assert!(good > 0 && good < 48, "{good} intact rows");
    assert!(got[(good + 1) * row..].iter().all(|&v| v == 0));
}

#[test]
fn corrupt_deflate_data_grades_like_truncation() {
    let (_, file) = source();
    let mut bad = file.clone();
    bad[idat_offset(&file) + 20] ^= 0xFF;
    assert_eq!(outcomes(&bad), [true, false, false, false]);
}

#[test]
fn bad_adler_near_the_end_grades_like_truncation() {
    let (_, file) = source();
    let mut bad = file.clone();
    bad[idat_offset(&file) + idat_len(&file) - 2] ^= 0x55;
    assert_eq!(outcomes(&bad), [true, false, false, false]);
}

#[test]
fn chunk_crc_error_alone_fails_from_error_up() {
    let (img, file) = source();
    let mut bad = file.clone();
    bad[idat_offset(&file) + idat_len(&file)] ^= 0x55;
    assert_eq!(outcomes(&bad), [true, true, false, false]);
    let l = png_load(&bad, &png_load_opts(FailOn::Truncated)).unwrap();
    assert_eq!(l.image.pixels(), img.pixels());
    assert!(l.warning.unwrap().contains("CRC"));
}

#[test]
fn header_damage_always_fails() {
    let (_, file) = source();
    assert_eq!(outcomes(&file[..40]), [false; 4]);
    assert_eq!(outcomes(&file[..10]), [false; 4]);
    assert_eq!(outcomes(b"not a png at all"), [false; 4]);
    assert_eq!(outcomes(&[]), [false; 4]);
}

#[test]
fn missing_iend_is_fine() {
    let (_, file) = source();
    assert_eq!(outcomes(&file[..file.len() - 12]), [true; 4]);
}
