//! One benchmark process: `swath-bench <contender> <workload> <input> <iterations>`.
//! Runs one warm-up, then `iterations` timed runs, and prints one JSON object with every
//! sample in milliseconds and the output size. bench/drive.mjs runs it as a cold process five
//! times per cell and writes the JSON Lines results.
mod contenders;
mod workloads;

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 5 {
        eprintln!("usage: swath-bench <contender> <workload> <input> <iterations>");
        std::process::exit(2);
    }
    let (contender, workload, input) = (&args[1], &args[2], &args[3]);
    let iterations: usize = args[4].parse().expect("iterations must be a number");
    let bytes = std::fs::read(input).expect("cannot read input");
    let run = contenders::pick(contender).unwrap_or_else(|| {
        eprintln!("unknown contender {contender}");
        std::process::exit(2)
    });
    let job = workloads::parse(workload).unwrap_or_else(|| {
        eprintln!("unknown workload {workload}");
        std::process::exit(2)
    });
    let warm = run(&job, &bytes);
    let mut samples = Vec::with_capacity(iterations);
    let mut out_len = warm.len();
    for _ in 0..iterations {
        let t = Instant::now();
        let out = run(&job, &bytes);
        samples.push(t.elapsed().as_secs_f64() * 1e3);
        out_len = out.len();
    }
    let list: Vec<String> = samples.iter().map(|s| format!("{s:.3}")).collect();
    println!(
        "{{\"contender\":\"{contender}\",\"workload\":\"{workload}\",\"samplesMs\":[{}],\"outBytes\":{out_len}}}",
        list.join(",")
    );
}
