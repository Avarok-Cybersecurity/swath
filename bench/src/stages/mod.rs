//! Per-stage timing: `swath-bench stages <contender> <workload> <input> <iterations> [stage]`.
//!
//! Every stage starts from a fully materialised in-memory image (or the encoded bytes) and ends
//! in one, so a lazy library (libvips) cannot overlap stages or skip work: each stage's result is
//! written to a fresh buffer with `image_write_to_memory`. That copy is part of every stage's
//! time, for both contenders, and is reported on its own as `materialise` (the full-size image)
//! so it can be subtracted. libvips' operation cache is switched off so no repetition can be
//! served from an earlier one (a control with it on gave the same times: buffer loads are not
//! cached). The `end-to-end` stage is the headline cell's code unchanged.
//!
//! Prints one JSON object per stage. With `[stage]` only that stage runs (for profiling).
mod flow;

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use swath_core::resample::thumbnail::{plan, Crop, Size, ThumbnailRequest};

use crate::contenders;
use crate::workloads::Input;

/// The timings of one stage.
struct Stage {
    name: &'static str,
    samples: Vec<f64>,
    out_bytes: usize,
}

/// Runs and times stages; `only` restricts the run to one of them.
pub struct Recorder<'a> {
    reps: usize,
    only: Option<&'a str>,
    stages: Vec<Stage>,
}

impl Recorder<'_> {
    /// Whether `name` is to run.
    pub fn wants(&self, name: &str) -> bool {
        self.only.is_none_or(|o| o == name)
    }

    /// One warm-up, then `reps` timed calls of `f`, which returns the size of what it made.
    pub fn stage(&mut self, name: &'static str, mut f: impl FnMut() -> usize) {
        if !self.wants(name) {
            return;
        }
        let mut out_bytes = f();
        let mut samples = Vec::with_capacity(self.reps);
        let start = epoch_ms();
        for _ in 0..self.reps {
            let t = Instant::now();
            out_bytes = f();
            samples.push(crate::ms_since(t));
        }
        if self.only.is_some() {
            // The timed window, for bench/split-profile.mjs to keep only these samples.
            eprintln!("{{\"window\":[{start:.3},{:.3}]}}", epoch_ms());
        }
        self.stages.push(Stage {
            name,
            samples,
            out_bytes,
        });
    }
}

fn epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs_f64()
        * 1e3
}

/// The JPEG shrink-on-load factor libvips' thumbnail picks for a `size`-pixel box, from the
/// planner both contenders' thumbnails follow (docs/spec/02-behaviour-thumbnail.md).
pub fn load_shrink(width: u32, height: u32, size: u32) -> u32 {
    let req = ThumbnailRequest {
        width,
        height,
        orientation: None,
        no_rotate: false,
        box_width: size,
        box_height: Some(size),
        size: Size::Both,
        crop: Crop::None,
        load_shrinks: &[1, 2, 4, 8],
        linear: false,
    };
    plan(&req).expect("thumbnail plan").load_shrink
}

/// Entry point of the `stages` subcommand.
pub fn main(args: &[String]) {
    if !(4..=5).contains(&args.len()) {
        eprintln!("usage: swath-bench stages <contender> <workload> <input> <iterations> [stage]");
        std::process::exit(2);
    }
    let (contender, workload) = (args[0].as_str(), args[1].as_str());
    let reps: usize = args[3].parse().expect("iterations must be a number");
    let (bytes, input) = crate::read_input(&args[2]);
    let job = crate::job(workload);
    let mut rec = Recorder {
        reps,
        only: args.get(4).map(String::as_str),
        stages: Vec::new(),
    };
    match contender {
        "swath" => flow::swath::run(&job, input, &bytes, &mut rec),
        "libvips" => flow::libvips::run(&job, input, &bytes, &mut rec),
        other => {
            eprintln!("stages: unknown contender {other} (swath or libvips)");
            std::process::exit(2)
        }
    }
    let run = contenders::pick(contender).expect("contender");
    rec.stage("end-to-end", || run(&job, input, &bytes).len());
    for s in &rec.stages {
        print_stage(contender, workload, input, s);
    }
}

fn print_stage(contender: &str, workload: &str, input: Input, s: &Stage) {
    let list: Vec<String> = s.samples.iter().map(|v| format!("{v:.3}")).collect();
    println!(
        "{{\"contender\":\"{contender}\",\"workload\":\"{workload}\",\"input\":\"{}\",\"stage\":\"{}\",\"samplesMs\":[{}],\"outBytes\":{}}}",
        input.name(),
        s.name,
        list.join(","),
        s.out_bytes
    );
}
