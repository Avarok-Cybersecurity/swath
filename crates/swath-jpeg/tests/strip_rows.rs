//! The row interfaces give the bytes of the whole-image ones: [`PlanarRows`] (any window, any
//! band sizes, any executor) equals [`decode`], and [`encode_rows`] equals [`encode`] over the
//! same samples, with the same errors (docs/design/08-pipeline.md).
mod enc_support;
mod strip_support;

use std::sync::Arc;

use enc_support::{options, photo, Threads};
use strip_support::{crop, dopts, image, jpegs, read_in_bands, Strict, EXECS};
use swath_core::image::Metadata;
use swath_core::strip::{materialise, CropRows, Cursor, ImageRows, RowSource};
use swath_core::Sequential;
use swath_jpeg::enc::{encode, encode_rows, EncodeInput, EncodeRows, InputColour, Subsample};
use swath_jpeg::{decode, decode_planar, DecodeOptions, FailOn, PlanarRows};

#[test]
fn planar_rows_equal_the_decoded_image_in_any_window_and_band() {
    for (name, jpeg) in jpegs() {
        for denom in [1, 2, 4, 8] {
            let Ok(d) = decode(&jpeg, &dopts(denom), &Sequential) else {
                continue;
            };
            let p = Arc::new(decode_planar(&jpeg, &dopts(denom), &Sequential).expect("planar"));
            let (w, h, b) = (d.width as usize, d.height as usize, d.bands as usize);
            let full = PlanarRows::new(Arc::clone(&p));
            for e in EXECS {
                assert_eq!(materialise(&full, e), d.pixels, "{name} 1/{denom}");
            }
            for sizes in [&[1usize][..], &[16], &[7, 33, 2], &[1000]] {
                let got = read_in_bands(&full, sizes, 2);
                assert_eq!(got, d.pixels, "{name} 1/{denom} bands {sizes:?}");
            }
            let windows = [
                (0, 0, w, h),
                (w / 3, h / 4, w - w / 3, h - h / 4),
                (w - 1, h - 1, 1, 1),
            ];
            for win in windows {
                let c = full.crop(win.0, win.1, win.2, win.3);
                let want = crop(&d.pixels, w, b, win);
                assert_eq!(
                    materialise(&c, &Threads(3)),
                    want,
                    "{name} 1/{denom} {win:?}"
                );
                assert_eq!(read_in_bands(&c, &[5, 16], 1), want, "{name} {win:?} bands");
            }
        }
    }
}

#[test]
fn planar_decoding_returns_the_errors_of_decode() {
    let (_, good) = &jpegs()[0];
    for bad in [
        &good[..good.len() / 3],
        &good[..2],
        b"not a jpeg".as_slice(),
    ] {
        let strict = DecodeOptions {
            fail_on: FailOn::Truncated,
            ..dopts(1)
        };
        let a = decode(bad, &strict, &Sequential).err();
        let b = decode_planar(bad, &strict, &Sequential).err();
        assert_eq!(a, b);
    }
    assert!(decode_planar(good, &dopts(3), &Sequential).is_err());
}

#[test]
fn encoding_rows_equals_encoding_the_slice() {
    let meta = Metadata::default();
    for (w, h) in [
        (1, 1),
        (7, 5),
        (17, 33),
        (64, 48),
        (77, 45),
        (130, 9),
        (255, 257),
    ] {
        for colour in [InputColour::Grey, InputColour::Rgb] {
            let b = colour.bands();
            // The rows come out of a window of a larger image: strided, offset rows.
            let big = photo(w + 5, h + 3, b, (w + h) as u32);
            let px = crop(&big, w + 5, b, (3, 2, w, h));
            let src: Arc<dyn RowSource> =
                Arc::new(ImageRows::new(image(big, w + 5, h + 3, b)).unwrap());
            let rows = Strict(Arc::new(CropRows::new(src, 3, 2, w, h)));
            let slice = EncodeInput {
                width: w as u32,
                height: h as u32,
                colour,
                pixels: &px,
                meta: &meta,
            };
            let input = EncodeRows {
                colour,
                source: &rows,
                meta: &meta,
            };
            for (sub, restart, optimize) in [
                (Subsample::On, 0, false),
                (Subsample::Off, 0, false),
                (Subsample::On, 3, false),
                (Subsample::On, 0, true),
            ] {
                let mut o = options(75, sub);
                (o.restart_interval, o.optimize_coding) = (restart, optimize);
                let want = encode(&slice, &o, &Sequential).expect("encode");
                for e in EXECS {
                    let got = encode_rows(&input, &o, e).expect("encode_rows");
                    assert!(
                        got == want,
                        "{w}x{h} {colour:?} {sub:?} r{restart} o{optimize}"
                    );
                }
            }
        }
    }
}

/// A source of any claimed size whose rows are never read (the checks come first).
#[derive(Debug)]
struct Claims(usize, usize, usize);

impl RowSource for Claims {
    fn width(&self) -> usize {
        self.0
    }
    fn height(&self) -> usize {
        self.1
    }
    fn bands(&self) -> usize {
        self.2
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        unreachable!("the encoder must reject the input before reading rows")
    }
}

#[test]
fn encoding_rows_raises_the_errors_of_encoding_the_slice() {
    let meta = Metadata::default();
    let o = options(75, Subsample::On);
    let rows = |colour, s: &Claims| {
        encode_rows(
            &EncodeRows {
                colour,
                source: s,
                meta: &meta,
            },
            &o,
            &Sequential,
        )
    };
    let slice = |colour, w: u32, h: u32, px: &[u8]| {
        encode(
            &EncodeInput {
                width: w,
                height: h,
                colour,
                pixels: px,
                meta: &meta,
            },
            &o,
            &Sequential,
        )
    };
    let wide = rows(InputColour::Rgb, &Claims(70_000, 2, 3)).unwrap_err();
    assert_eq!(wide, slice(InputColour::Rgb, 70_000, 2, &[]).unwrap_err());
    let cmyk = rows(InputColour::Cmyk, &Claims(2, 2, 4)).unwrap_err();
    assert_eq!(cmyk, slice(InputColour::Cmyk, 2, 2, &[0; 16]).unwrap_err());
    let bands = rows(InputColour::Rgb, &Claims(2, 2, 1)).unwrap_err();
    assert_eq!(bands, slice(InputColour::Rgb, 2, 2, &[0; 4]).unwrap_err());
    let mut bad = o;
    bad.quality = 0;
    let q = encode_rows(
        &EncodeRows {
            colour: InputColour::Grey,
            source: &Claims(2, 2, 1),
            meta: &meta,
        },
        &bad,
        &Sequential,
    );
    assert_eq!(
        q.unwrap_err(),
        encode(
            &EncodeInput {
                width: 2,
                height: 2,
                colour: InputColour::Grey,
                pixels: &[0; 4],
                meta: &meta
            },
            &bad,
            &Sequential
        )
        .unwrap_err()
    );
}
