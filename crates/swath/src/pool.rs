//! The thread pool behind every operation, and the process-wide worker count.
//!
//! [`ThreadPool`] implements [`swath_core::Executor`] with `std::thread::scope`: jobs borrow
//! from the caller's stack, so scoped threads take them without boxing to `'static`, and a
//! fresh scope per batch lets `concurrency_set` take effect on the next call (a global rayon
//! pool cannot be resized once built). The spawn cost is microseconds against operations that
//! take milliseconds; batches of one job run inline.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use swath_core::{Executor, Job};

/// Upper bound on workers, whatever is asked for: a guard against a typo spawning millions of
/// threads.
pub const MAX_WORKERS: usize = 1024;

/// 0 means "not set by `concurrency_set`": use the environment or the host default.
static SET: AtomicUsize = AtomicUsize::new(0);

/// Parses a worker count the way the reference treats `VIPS_CONCURRENCY`: a positive integer is
/// used (capped at [`MAX_WORKERS`]); anything else (absent, `0`, negative, not a number) means
/// the host default.
pub fn parse_workers(value: Option<&str>) -> Option<usize> {
    let n: i64 = value?.trim().parse().ok()?;
    (n > 0).then(|| (n as u64).min(MAX_WORKERS as u64) as usize)
}

/// One worker per available hardware thread, as the reference documents its default.
fn host_default() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// `SWATH_CONCURRENCY`, else `VIPS_CONCURRENCY`, else the host default; read once.
fn from_environment() -> usize {
    static ENV: OnceLock<usize> = OnceLock::new();
    *ENV.get_or_init(|| {
        let var = |k: &str| std::env::var(k).ok();
        parse_workers(var("SWATH_CONCURRENCY").as_deref())
            .or_else(|| parse_workers(var("VIPS_CONCURRENCY").as_deref()))
            .unwrap_or_else(host_default)
    })
}

/// Sets the worker count; `max < 1` restores the environment/host default.
pub(crate) fn set_workers(max: i32) {
    let n = if max < 1 {
        0
    } else {
        (max as usize).min(MAX_WORKERS)
    };
    SET.store(n, Ordering::Relaxed);
}

/// The worker count in effect.
pub(crate) fn workers() -> usize {
    match SET.load(Ordering::Relaxed) {
        0 => from_environment(),
        n => n,
    }
}

/// Runs job batches on up to `workers` scoped threads.
#[derive(Clone, Copy, Debug)]
pub struct ThreadPool {
    workers: usize,
}

impl ThreadPool {
    /// A pool of `workers` threads (at least one).
    pub fn new(workers: usize) -> Self {
        Self {
            workers: workers.clamp(1, MAX_WORKERS),
        }
    }

    /// A pool sized by the current process-wide setting.
    pub fn current() -> Self {
        Self::new(workers())
    }
}

impl Executor for ThreadPool {
    fn workers(&self) -> usize {
        self.workers
    }

    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        let threads = self.workers.min(jobs.len());
        if threads <= 1 {
            jobs.into_iter().for_each(|job| job());
            return;
        }
        let queue = Mutex::new(jobs.into_iter());
        let next = || queue.lock().unwrap_or_else(PoisonError::into_inner).next();
        std::thread::scope(|s| {
            for _ in 1..threads {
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

#[cfg(test)]
mod tests {
    use super::*;
    use swath_core::{exec::for_each_band, Sequential};

    #[test]
    fn env_values_parse_like_the_reference() {
        assert_eq!(parse_workers(Some("3")), Some(3));
        assert_eq!(parse_workers(Some(" 7 ")), Some(7));
        for bad in [None, Some(""), Some("0"), Some("-2"), Some("abc")] {
            assert_eq!(parse_workers(bad), None, "{bad:?}");
        }
        assert_eq!(parse_workers(Some("99999")), Some(MAX_WORKERS));
    }

    #[test]
    fn pool_and_sequential_give_identical_results() {
        let fill = |exec: &dyn Executor| {
            let mut data = vec![0u64; 1000 * 7];
            for_each_band(exec, &mut data, 7, 13, &|first, rows| {
                for (r, row) in rows.chunks_mut(7).enumerate() {
                    for (i, v) in row.iter_mut().enumerate() {
                        *v = ((first + r) * 31 + i) as u64;
                    }
                }
            });
            data
        };
        assert_eq!(fill(&ThreadPool::new(8)), fill(&Sequential));
    }
}
