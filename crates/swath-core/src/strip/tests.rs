//! Window and view behaviour; the chain-level equality tests are in tests/strip_chain.rs.
use alloc::sync::Arc;
use alloc::vec::Vec;

use super::*;
use crate::{Image, Interpretation, Pixels};

fn image(w: u32, h: u32, b: u32) -> Arc<Image> {
    let px: Vec<u8> = (0..w * h * b).map(|i| (i * 7 % 253) as u8).collect();
    Arc::new(Image::new(w, h, b, Interpretation::Multiband, Pixels::U8(px)).unwrap())
}

#[test]
fn window_keeps_overlap_and_fills_only_new_rows() {
    let mut win = Window::new(2);
    let mut filled = Vec::new();
    let fill = |first: usize, out: &mut [u8], log: &mut Vec<(usize, usize)>| {
        log.push((first, out.len() / 2));
        for (i, r) in out.chunks_exact_mut(2).enumerate() {
            r.fill((first + i) as u8);
        }
    };
    let rows = win.get(0, 4, |f, o| fill(f, o, &mut filled));
    assert_eq!(rows.row(3), &[3, 3]);
    let rows = win.get(2, 7, |f, o| fill(f, o, &mut filled));
    assert_eq!((rows.row(2), rows.row(6)), (&[2u8, 2][..], &[6u8, 6][..]));
    let rows = win.get(9, 10, |f, o| fill(f, o, &mut filled));
    assert_eq!(rows.row(9), &[9, 9]);
    assert_eq!(filled, [(0, 4), (4, 3), (9, 1)]);
}

#[test]
fn crop_view_reads_the_window_in_place() {
    let img = image(9, 7, 3);
    let src: Arc<dyn RowSource> = Arc::new(ImageRows::new(img.clone()).unwrap());
    let crop = CropRows::new(src, 2, 1, 5, 4);
    let got = materialise(&crop, &crate::Sequential);
    let want = crate::ops::extract_area(&img, 2, 1, 5, 4).unwrap();
    assert_eq!(Pixels::U8(got), *want.pixels());
}

#[test]
fn only_uchar_images_are_read_as_rows() {
    let f = Image::new(
        1,
        1,
        1,
        Interpretation::Multiband,
        Pixels::F32(alloc::vec![0.0]),
    )
    .unwrap();
    assert!(ImageRows::new(Arc::new(f)).is_err());
}

#[test]
fn crop_band_starts_inside_the_window() {
    // An in-place source hands out its whole image from row 0, above a window at top 3.
    let img = image(9, 7, 3);
    let src: Arc<dyn RowSource> = Arc::new(ImageRows::new(img.clone()).unwrap());
    let crop = CropRows::new(src, 2, 3, 5, 4);
    let want = crate::ops::extract_area(&img, 2, 3, 5, 4).unwrap();
    let Pixels::U8(want) = want.pixels() else {
        unreachable!()
    };
    let mut cursor = crop.cursor();
    for y0 in 0..4 {
        let rows = cursor.rows(y0, 4);
        assert!(
            rows.first() <= y0,
            "band starts at {} after {y0}",
            rows.first()
        );
        for y in y0..4 {
            assert_eq!(rows.row(y), &want[y * 15..(y + 1) * 15]);
        }
    }
}
