//! The plane pass-through (`encode_planar`, docs/design/08-pipeline.md): a decoded JPEG's own
//! Y/Cb/Cr planes encoded without colour conversion. It applies exactly to the samplings the
//! frame takes, gives the same bytes on every executor, raises `encode`'s errors, and its
//! output is at least as close to the source as the RGB path's (whose bytes are libvips').
mod common;
mod enc_support;

use common::threads::{Pretend, Threads};
use common::{cjpeg, have_cjpeg, opts};
use enc_support::{options, photo};
use swath_core::image::Metadata;
use swath_core::{Executor, Sequential};
use swath_jpeg::enc::{encode, encode_planar, EncodeInput, EncodeOptions, InputColour, Subsample};
use swath_jpeg::{decode, decode_planar};

const SIZES: [(usize, usize); 7] = [
    (1, 1),
    (7, 5),
    (17, 33),
    (64, 48),
    (77, 45),
    (130, 9),
    (255, 257),
];

/// A source JPEG and its chroma sampling (`rx`, `ry`; `None` for grey).
struct Source {
    name: String,
    jpeg: Vec<u8>,
    chroma: Option<(usize, usize)>,
}

fn own(px: &[u8], w: usize, h: usize, colour: InputColour, sub: Subsample, q: u32) -> Vec<u8> {
    let meta = Metadata::default();
    let i = EncodeInput {
        width: w as u32,
        height: h as u32,
        colour,
        pixels: px,
        meta: &meta,
    };
    encode(&i, &options(q, sub), &Sequential).expect("encode source")
}

fn sources(w: usize, h: usize) -> Vec<Source> {
    let (rgb, grey) = (
        photo(w, h, 3, (w * 7 + h) as u32),
        photo(w, h, 1, (w + h) as u32),
    );
    let mut out = Vec::new();
    let mut add = |name: String, jpeg, chroma| out.push(Source { name, jpeg, chroma });
    for q in [50, 75, 90, 95] {
        add(
            format!("own 4:2:0 q{q}"),
            own(&rgb, w, h, InputColour::Rgb, Subsample::On, q),
            Some((2, 2)),
        );
        add(
            format!("own 4:4:4 q{q}"),
            own(&rgb, w, h, InputColour::Rgb, Subsample::Off, q),
            Some((1, 1)),
        );
        add(
            format!("own grey q{q}"),
            own(&grey, w, h, InputColour::Grey, Subsample::Auto, q),
            None,
        );
        if !have_cjpeg() {
            continue;
        }
        let qs = q.to_string();
        let c = |args: &[&str]| cjpeg(&rgb, w, h, &[&["-quality", &qs][..], args].concat());
        add(
            format!("cjpeg 4:2:2 q{q}"),
            c(&["-sample", "2x1"]),
            Some((2, 1)),
        );
        add(
            format!("cjpeg 4:4:0 q{q}"),
            c(&["-sample", "1x2"]),
            Some((1, 2)),
        );
        add(
            format!("cjpeg 4:2:0 restart q{q}"),
            c(&["-sample", "2x2", "-restart", "1B"]),
            Some((2, 2)),
        );
        add(format!("cjpeg grey q{q}"), c(&["-grayscale"]), None);
    }
    out
}

/// The output options the pass-through is tested under.
fn outputs() -> Vec<(&'static str, EncodeOptions)> {
    let with = |sub, restart, optimize, q| {
        let mut o = options(q, sub);
        (o.restart_interval, o.optimize_coding) = (restart, optimize);
        o
    };
    vec![
        ("4:2:0", with(Subsample::On, 0, false, 75)),
        ("4:2:0 restart", with(Subsample::On, 2, false, 75)),
        ("4:2:0 optimised", with(Subsample::On, 0, true, 75)),
        ("4:4:4", with(Subsample::Off, 0, false, 75)),
        ("auto q92", with(Subsample::Auto, 0, false, 92)),
    ]
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    common::psnr(a, b)
}

#[test]
fn planes_pass_through_where_the_frame_takes_them_on_every_executor() {
    let execs: [&dyn Executor; 3] = [&Pretend(3), &Threads(4), &Pretend(16)];
    let (mut taken, mut declined) = (0, 0);
    for (w, h) in SIZES {
        for s in sources(w, h) {
            let p = decode_planar(&s.jpeg, &opts(1), &Sequential).expect("decode");
            for (oname, o) in outputs() {
                let what = format!("{w}x{h} {} -> {oname}", s.name);
                let fits = match (s.chroma, o.subsample, o.quality) {
                    (None, ..) => true,
                    (Some(r), Subsample::Off, _) | (Some(r), Subsample::Auto, 90..) => r == (1, 1),
                    (Some(_), ..) => true,
                };
                let got = encode_planar(&p, &p.meta, &o, &Sequential).expect("encode_planar");
                assert_eq!(got.is_some(), fits, "{what}");
                let Some(want) = got else {
                    declined += 1;
                    continue;
                };
                taken += 1;
                for e in execs {
                    let par = encode_planar(&p, &p.meta, &o, e).unwrap().unwrap();
                    assert!(par == want, "{what}: executor");
                }
                let d = decode(&want, &opts(1), &Sequential).expect("decodable");
                assert_eq!((d.width as usize, d.height as usize), (w, h), "{what}");
            }
        }
    }
    assert!(
        taken > 300 && declined > 50,
        "{taken} taken, {declined} declined"
    );
}

/// The RGB path's output for the decoded pixels of `jpeg` (libvips' bytes, enc_vips_parity.rs).
fn rgb_path(jpeg: &[u8], o: &EncodeOptions) -> (Vec<u8>, Vec<u8>) {
    let d = decode(jpeg, &opts(1), &Sequential).unwrap();
    let colour = if d.bands == 1 {
        InputColour::Grey
    } else {
        InputColour::Rgb
    };
    let meta = Metadata::default();
    let i = EncodeInput {
        width: d.width,
        height: d.height,
        colour,
        pixels: &d.pixels,
        meta: &meta,
    };
    (d.pixels.clone(), encode(&i, o, &Sequential).unwrap())
}

/// Rounding differs between the two paths by a few hundredths of a dB on small images, either
/// way (the RGB path re-derives YCbCr from exactly the pixels it is measured against): no case
/// may lose more than this, and no kind of source may lose on average.
const ROUNDING_DB: f64 = 0.05;

#[test]
fn planes_are_at_least_as_close_to_the_source_as_the_rgb_path() {
    let mut kinds: std::collections::BTreeMap<String, (f64, usize)> = Default::default();
    let mut worst = (f64::INFINITY, String::new());
    for (w, h) in [(64, 48), (77, 45), (255, 257), (130, 9)] {
        for s in sources(w, h) {
            let p = decode_planar(&s.jpeg, &opts(1), &Sequential).unwrap();
            for (oname, o) in outputs() {
                let Some(planes) = encode_planar(&p, &p.meta, &o, &Sequential).unwrap() else {
                    continue;
                };
                let (src, rgb) = rgb_path(&s.jpeg, &o);
                let dec = |j: &[u8]| decode(j, &opts(1), &Sequential).unwrap().pixels;
                let (a, b) = (dec(&planes), dec(&rgb));
                let margin = if a == b {
                    0.0
                } else {
                    psnr(&a, &src) - psnr(&b, &src)
                };
                let kind = s
                    .name
                    .rsplit_once(' ')
                    .map_or(&s.name[..], |k| k.0)
                    .to_string();
                let k = kinds.entry(kind).or_insert((0.0, 0));
                (k.0, k.1) = (k.0 + margin, k.1 + 1);
                if margin < worst.0 {
                    worst = (margin, format!("{w}x{h} {} -> {oname}", s.name));
                }
            }
        }
    }
    for (kind, (sum, n)) in &kinds {
        eprintln!("{kind}: mean margin {:+.3} dB over {n}", sum / *n as f64);
        assert!(*sum >= 0.0, "{kind}: planes lose on average");
    }
    eprintln!("worst margin {:+.3} dB at {}", worst.0, worst.1);
    assert!(
        worst.0 >= -ROUNDING_DB,
        "{:.3} dB below at {}",
        -worst.0,
        worst.1
    );
}

#[test]
fn planes_raise_the_errors_of_encode() {
    let (w, h) = (17, 9);
    let px = photo(w, h, 3, 1);
    let jpeg = own(&px, w, h, InputColour::Rgb, Subsample::On, 75);
    let p = decode_planar(&jpeg, &opts(1), &Sequential).unwrap();
    let meta = Metadata::default();
    let i = EncodeInput {
        width: w as u32,
        height: h as u32,
        colour: InputColour::Rgb,
        pixels: &px,
        meta: &meta,
    };
    let mut bad = options(75, Subsample::On);
    for set in [
        |o: &mut EncodeOptions| o.quality = 0,
        |o: &mut EncodeOptions| o.interlace = true,
    ] {
        set(&mut bad);
        let want = encode(&i, &bad, &Sequential).unwrap_err();
        assert_eq!(
            encode_planar(&p, &meta, &bad, &Sequential).unwrap_err(),
            want
        );
        bad = options(75, Subsample::On);
    }
}
