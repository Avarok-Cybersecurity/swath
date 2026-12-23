//! Black-box differential tests against the installed reference binary (`vips`, 8.19), run on
//! synthetic inputs written as raw samples and loaded with `vips rawload`. Skipped with a
//! notice when `vips` is not on PATH. Command per case: `vips <op> in.v out.v <args>`.
mod resample_common;
use resample_common::differential::{check, formats, report, skip, KERNELS};
use resample_common::vips;
use swath_core::resample::{reduce, reduceh, reducev, resize, Kernel, Resize};
use swath_core::Sequential;

#[test]
fn reduce_matches_vips() {
    if skip() {
        return;
    }
    let mut t = Vec::new();
    for (_, fname, img) in formats() {
        for (k, kname) in KERNELS {
            for (h, v) in [(1.3, 1.0), (2.0, 2.0), (2.7, 1.9), (5.1, 3.3)] {
                let ours = reduce(&img, h, v, k, 0.0, &Sequential).unwrap();
                let (hs, vs) = (h.to_string(), v.to_string());
                let theirs =
                    vips(&img, "reduce", &[&hs, &vs, "--kernel", kname], "reduce").unwrap();
                t.push(check(
                    format!("reduce {fname} {kname} {h} {v}"),
                    &ours,
                    &theirs,
                ));
            }
        }
        let ours = reduceh(&img, 1.7, Kernel::Lanczos3, 0.0, &Sequential).unwrap();
        t.push(check(
            format!("reduceh {fname} 1.7"),
            &ours,
            &vips(&img, "reduceh", &["1.7"], "rh").unwrap(),
        ));
        let ours = reducev(&img, 2.3, Kernel::Cubic, 0.0, &Sequential).unwrap();
        let theirs = vips(&img, "reducev", &["2.3", "--kernel", "cubic"], "rv").unwrap();
        t.push(check(format!("reducev {fname} 2.3 cubic"), &ours, &theirs));
    }
    report(&t);
}

#[test]
fn resize_matches_vips() {
    if skip() {
        return;
    }
    let mut t = Vec::new();
    for (_, fname, img) in formats() {
        for (k, kname) in KERNELS {
            for (s, vs, gap) in [
                (0.1, 0.1, 2.0),
                (0.27, 0.27, 2.0),
                (0.5, 0.5, 2.0),
                (0.9, 0.9, 2.0),
                (1.3, 1.3, 2.0),
                (2.0, 2.0, 2.0),
                (0.2, 0.2, 0.0),
                (0.3, 0.3, 1.2),
                (0.5, 1.5, 2.0),
                (1.7, 0.4, 2.0),
            ] {
                let opts = Resize {
                    scale: s,
                    vscale: vs,
                    kernel: k,
                    gap,
                    max_pixels: 1 << 24,
                };
                let ours = resize(&img, &opts, &Sequential).unwrap();
                let (ss, vss, gs) = (s.to_string(), vs.to_string(), gap.to_string());
                let args = [
                    ss.as_str(),
                    "--vscale",
                    &vss,
                    "--kernel",
                    kname,
                    "--gap",
                    &gs,
                ];
                let theirs = vips(&img, "resize", &args, "resize").unwrap();
                t.push(check(
                    format!("resize {fname} {kname} {s} {vs} gap {gap}"),
                    &ours,
                    &theirs,
                ));
            }
        }
    }
    report(&t);
}
