//! Black-box differential tests of shrink and the uchar enlarge against the installed reference
//! binary (`vips`, 8.19), run on synthetic inputs written as raw samples and loaded with
//! `vips rawload`. Skipped with a notice when `vips` is not on PATH.
mod resample_common;
use resample_common::differential::{check, formats, report, skip};
use resample_common::{mod_pattern, vips};
use swath_core::resample::{resize, shrink, shrinkh, shrinkv, Kernel, Resize};
use swath_core::{BandFormat, Sequential};

#[test]
fn shrink_matches_vips() {
    if skip() {
        return;
    }
    let mut t = Vec::new();
    for (_, fname, img) in
        formats()
            .into_iter()
            .chain([(BandFormat::Uchar, "u8mod", mod_pattern(97, 61, 3))])
    {
        for k in [2u32, 3, 5, 7] {
            for ceil in [false, true] {
                let c = if ceil { vec!["--ceil"] } else { vec![] };
                let ks = k.to_string();
                let mut a = vec![ks.as_str()];
                a.extend(&c);
                let ours = shrinkh(&img, k, ceil, &Sequential).unwrap();
                t.push(check(
                    format!("shrinkh {fname} {k} ceil {ceil}"),
                    &ours,
                    &vips(&img, "shrinkh", &a, "sh").unwrap(),
                ));
                let ours = shrinkv(&img, k, ceil, &Sequential).unwrap();
                t.push(check(
                    format!("shrinkv {fname} {k} ceil {ceil}"),
                    &ours,
                    &vips(&img, "shrinkv", &a, "sv").unwrap(),
                ));
            }
        }
        for (h, v) in [(3.0, 2.0), (2.5, 2.5), (4.0, 1.5), (1.0, 3.7)] {
            let ours = shrink(&img, h, v, false, &Sequential).unwrap();
            let (hs, vs) = (h.to_string(), v.to_string());
            t.push(check(
                format!("shrink {fname} {h} {v}"),
                &ours,
                &vips(&img, "shrink", &[&hs, &vs], "s2").unwrap(),
            ));
        }
    }
    report(&t);
}

/// Two enlarging rules that ±1 cannot see, pinned by exactness: the uchar linear enlarge is
/// one joint 2D step (joint: 99.6 % exact at 1.3×, separable: 79 %), and the bicubic stage runs
/// horizontal before vertical (100 % exact; the other order: 93 %).
#[test]
fn uchar_enlarge_is_nearly_exact() {
    if skip() {
        return;
    }
    let img = formats().into_iter().find(|(_, f, _)| *f == "u8");
    let Some((_, _, img)) = img else { return };
    for (s, vs, kernel, kname) in [
        (1.3, 1.3, Kernel::Linear, "linear"),
        (1.7, 0.4, Kernel::Linear, "linear"),
        (1.3, 1.3, Kernel::Cubic, "cubic"),
    ] {
        let opts = Resize {
            scale: s,
            vscale: vs,
            kernel,
            gap: 2.0,
            max_pixels: 1 << 24,
        };
        let ours = resize(&img, &opts, &Sequential).unwrap();
        let args = [
            s.to_string(),
            "--vscale".into(),
            vs.to_string(),
            "--kernel".into(),
            kname.into(),
        ];
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let theirs = vips(&img, "resize", &args, "joint").unwrap();
        let t = check(format!("resize u8 {kname} {s} {vs}"), &ours, &theirs);
        eprintln!("{}: exact {}/{}", t.name, t.exact, t.total);
        assert!(
            t.exact * 100 >= t.total * 99,
            "{}: exact {}/{}",
            t.name,
            t.exact,
            t.total
        );
    }
}
