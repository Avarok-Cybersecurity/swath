//! Executors for tests and benchmarks (the library itself never spawns threads).
use std::sync::Mutex;

use swath_core::{Executor, Job};

/// Runs each batch on `n` scoped OS threads that take jobs from a shared queue in order, so
/// that a slow core (an efficiency core) does not hold up the batch.
pub struct Threads(pub usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }

    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        let n = self.0.max(1).min(jobs.len());
        let queue = Mutex::new(jobs.into_iter());
        let next = || queue.lock().ok().and_then(|mut q| q.next());
        std::thread::scope(|s| {
            for _ in 1..n {
                s.spawn(|| {
                    while let Some(job) = next() {
                        job();
                    }
                });
            }
            while let Some(job) = next() {
                job();
            }
        });
    }
}

/// Claims `n` workers but runs every job in order on the calling thread: drives the parallel
/// code paths deterministically.
pub struct Pretend(pub usize);

impl Executor for Pretend {
    fn workers(&self) -> usize {
        self.0
    }

    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        jobs.into_iter().for_each(|job| job());
    }
}
