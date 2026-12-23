//! Shared helpers of the geometry tests: one-band uchar images and their samples.
#![allow(dead_code)]
use swath_core::{Image, Interpretation, Pixels};

pub fn grey(w: u32, h: u32, v: Vec<u8>) -> Image {
    Image::new(w, h, 1, Interpretation::BW, Pixels::U8(v)).unwrap()
}

pub fn px(img: &Image) -> Vec<u8> {
    match img.pixels() {
        Pixels::U8(v) => v.clone(),
        _ => panic!("not uchar"),
    }
}

pub fn small() -> Image {
    grey(3, 2, vec![1, 2, 3, 4, 5, 6])
}
