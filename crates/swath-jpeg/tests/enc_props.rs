//! Property tests: the segment-parallel encoder writes exactly the sequential bytes, and every
//! file decodes (with the independent `jpeg-decoder` crate) to the right size and quality.
mod enc_support;

use enc_support::*;
use proptest::prelude::*;
use swath_core::Sequential;
use swath_jpeg::enc::{encode, EncodeOptions, InputColour, Subsample};

fn subsample() -> impl Strategy<Value = Subsample> {
    prop_oneof![
        Just(Subsample::Auto),
        Just(Subsample::On),
        Just(Subsample::Off)
    ]
}

fn colour() -> impl Strategy<Value = InputColour> {
    prop_oneof![Just(InputColour::Grey), Just(InputColour::Rgb)]
}

/// A sanity floor on PSNR at quality `q` for [`photo`] images (passes 4000 random cases; the
/// tightest it can be raised to without failures is about 1 dB higher).
fn floor(q: u32) -> f64 {
    12.0 + 0.18 * q as f64
}

#[derive(Debug, Clone)]
struct Case {
    w: usize,
    h: usize,
    colour: InputColour,
    noisy: bool,
    seed: u32,
    opts: EncodeOptions,
}

fn case() -> impl Strategy<Value = Case> {
    (
        1usize..90,
        1usize..90,
        colour(),
        any::<bool>(),
        any::<u32>(),
        1u32..=100,
        subsample(),
    )
        .prop_flat_map(|(w, h, colour, noisy, seed, q, sub)| {
            let restart = prop_oneof![3 => Just(0u32), 2 => 1u32..12, 1 => Just(65535u32)];
            (restart, any::<bool>()).prop_map(move |(restart_interval, optimize_coding)| {
                let mut opts = options(q, sub);
                opts.restart_interval = restart_interval;
                opts.optimize_coding = optimize_coding;
                Case {
                    w,
                    h,
                    colour,
                    noisy,
                    seed,
                    opts,
                }
            })
        })
}

fn pixels(c: &Case) -> Vec<u8> {
    let bands = c.colour.bands();
    if c.noisy {
        noise(c.w * c.h * bands, c.seed)
    } else {
        photo(c.w, c.h, bands, c.seed)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn parallel_bytes_equal_sequential_bytes(c in case(), workers in 2usize..12) {
        let px = pixels(&c);
        let meta = meta_72dpi();
        let inp = input(c.w, c.h, c.colour, &px, &meta);
        let seq = encode(&inp, &c.opts, &Sequential).unwrap();
        let par = encode(&inp, &c.opts, &Threads(workers)).unwrap();
        prop_assert_eq!(&seq, &par);
        let rev = encode(&inp, &c.opts, &Reversed(workers)).unwrap();
        prop_assert_eq!(&seq, &rev);
    }

    #[test]
    fn decodes_to_the_right_size_above_the_quality_floor(c in case()) {
        let px = pixels(&c);
        let meta = meta_72dpi();
        let jpeg = encode(&input(c.w, c.h, c.colour, &px, &meta), &c.opts, &Threads(4)).unwrap();
        let (w, h, out) = decode(&jpeg);
        prop_assert_eq!((w, h), (c.w, c.h));
        prop_assert_eq!(out.len(), px.len());
        if !c.noisy {
            let p = psnr(&px, &out);
            prop_assert!(p >= floor(c.opts.quality), "PSNR {} below {}", p, floor(c.opts.quality));
        }
    }
}

/// Wide and tall images where many segments cut MCU rows in odd places.
#[test]
fn parallel_matches_sequential_on_larger_images() {
    let meta = meta_72dpi();
    for &(w, h, sub, restart, opt) in &[
        (1001usize, 67usize, Subsample::On, 0u32, false),
        (333, 517, Subsample::Off, 0, true),
        (640, 480, Subsample::On, 7, true),
        (257, 255, Subsample::Auto, 40, false),
    ] {
        for colour in [InputColour::Rgb, InputColour::Grey] {
            let px = noise(w * h * colour.bands(), (w * h) as u32);
            let mut opts = options(75, sub);
            opts.restart_interval = restart;
            opts.optimize_coding = opt;
            let inp = input(w, h, colour, &px, &meta);
            let seq = encode(&inp, &opts, &Sequential).unwrap();
            for workers in [2, 3, 8, 64] {
                assert_eq!(
                    seq,
                    encode(&inp, &opts, &Threads(workers)).unwrap(),
                    "{w}x{h} {colour:?} {workers}"
                );
            }
        }
    }
}

/// Quality yardstick: at equal Q and subsampling, PSNR is at least that of the `jpeg-encoder`
/// crate minus 0.25 dB.
#[test]
fn psnr_is_no_worse_than_the_jpeg_encoder_crate() {
    let (w, h) = (200, 130);
    let px = photo(w, h, 3, 5);
    let meta = meta_72dpi();
    for q in [10u32, 50, 75, 90, 100] {
        for (sub, theirs_sub) in [
            (Subsample::On, jpeg_encoder::SamplingFactor::R_4_2_0),
            (Subsample::Off, jpeg_encoder::SamplingFactor::R_4_4_4),
        ] {
            let ours = encode(
                &input(w, h, InputColour::Rgb, &px, &meta),
                &options(q, sub),
                &Sequential,
            )
            .unwrap();
            let mut buf = Vec::new();
            let mut e = jpeg_encoder::Encoder::new(&mut buf, q as u8);
            e.set_sampling_factor(theirs_sub);
            e.encode(&px, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
                .unwrap();
            let (a, b) = (psnr(&px, &decode(&ours).2), psnr(&px, &decode(&buf).2));
            assert!(
                a >= b - 0.25,
                "Q{q} {sub:?}: ours {a:.2} dB, jpeg-encoder {b:.2} dB"
            );
        }
    }
}
