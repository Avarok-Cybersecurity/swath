//! The integer encoder's entropy-coded data equals the reference library's, byte for byte, at
//! its save defaults (baseline, Annex K tables, no restarts): same colour conversion, chroma
//! downsampling and padding, accurate-integer DCT, quantiser rounding and edge blocks.
//!
//! Oracle: `vips copy in.ppm|in.pgm 'out.jpg[Q=q,keep=none]'` on the same pixels (when `vips`
//! is on PATH). Sizes cover whole MCUs, partial ones, an odd number of blocks across and down
//! (blocks outside the component) and an even height whose chroma padding rows are copies.
mod common;
mod enc_support;

use common::{have_vips, synthetic, vips_jpeg};
use enc_support::{input, options, Threads};
use swath_core::image::Metadata;
use swath_core::Sequential;
use swath_jpeg::enc::{encode, InputColour, Subsample};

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
fn scan_data_is_the_reference_encoders_byte_for_byte() {
    if !have_vips() {
        return;
    }
    let meta = Metadata::default();
    let sizes = [
        (64, 48),
        (40, 40),
        (33, 37),
        (77, 45),
        (8, 130),
        (130, 9),
        (1, 1),
    ];
    for (i, &(w, h)) in sizes.iter().enumerate() {
        for (colour, bands) in [(InputColour::Rgb, 3), (InputColour::Grey, 1)] {
            let px = synthetic(w, h, bands, 7 + i as u64);
            for q in [30, 75, 95] {
                let theirs = vips_jpeg(&px, w, h, bands, &format!("Q={q},keep=none"));
                let inp = input(w, h, colour, &px, &meta);
                let opts = options(q, Subsample::Auto);
                let ours = encode(&inp, &opts, &Sequential).unwrap();
                assert!(
                    scan_data(&ours) == scan_data(&theirs),
                    "{w}x{h} {bands} band(s) Q{q}: {} vs {} bytes",
                    ours.len(),
                    theirs.len()
                );
                assert_eq!(encode(&inp, &opts, &Threads(5)).unwrap(), ours);
            }
        }
    }
}
