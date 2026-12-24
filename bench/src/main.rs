//! One benchmark process: `swath-bench <contender> <workload> <input> <iterations>`.
//! Runs one warm-up, then `iterations` timed runs, and prints one JSON object with every
//! sample in milliseconds and the output size. bench/drive.mjs runs it as a cold process five
//! times per cell and writes the JSON Lines results.
//!
//! `swath-bench stages <contender> <workload> <input> <iterations> [stage]` times each stage of
//! a workload on its own instead (see `stages`); bench/stages.mjs drives it.
mod contenders;
mod stages;
mod workloads;

use std::time::Instant;

use workloads::Input;

/// Reads the input file and sniffs its format; exits with status 2 on anything else.
pub fn read_input(path: &str) -> (Vec<u8>, Input) {
    let bytes = std::fs::read(path).expect("cannot read input");
    let input = Input::sniff(&bytes).unwrap_or_else(|| {
        eprintln!("{path}: neither JPEG nor PNG");
        std::process::exit(2)
    });
    (bytes, input)
}

/// Parses a workload name; exits with status 2 on an unknown one.
pub fn job(name: &str) -> workloads::Job {
    workloads::parse(name).unwrap_or_else(|| {
        eprintln!("unknown workload {name}");
        std::process::exit(2)
    })
}

/// Milliseconds since `t`.
pub fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("stages") {
        stages::main(&args[2..]);
        return;
    }
    if args.len() != 5 {
        eprintln!("usage: swath-bench <contender> <workload> <input> <iterations>");
        std::process::exit(2);
    }
    let (contender, workload) = (&args[1], &args[2]);
    let iterations: usize = args[4].parse().expect("iterations must be a number");
    let (bytes, input) = read_input(&args[3]);
    let run = contenders::pick(contender).unwrap_or_else(|| {
        eprintln!("unknown contender {contender}");
        std::process::exit(2)
    });
    let job = job(workload);
    let warm = run(&job, input, &bytes);
    let mut samples = Vec::with_capacity(iterations);
    let mut out_len = warm.len();
    for _ in 0..iterations {
        let t = Instant::now();
        let out = run(&job, input, &bytes);
        samples.push(ms_since(t));
        out_len = out.len();
    }
    let list: Vec<String> = samples.iter().map(|s| format!("{s:.3}")).collect();
    println!(
        "{{\"contender\":\"{contender}\",\"workload\":\"{workload}\",\"input\":\"{}\",\"samplesMs\":[{}],\"outBytes\":{out_len}}}",
        input.name(),
        list.join(",")
    );
}
