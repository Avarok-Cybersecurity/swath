//! Concurrency is injected (SBIO): pure code splits work into independent jobs, and an
//! [`Executor`] decides whether they run in order or on threads. Jobs own disjoint borrows, so
//! the result cannot depend on the executor.
use alloc::boxed::Box;
use alloc::vec::Vec;

/// One unit of work. It may borrow from the caller's stack for `'a`.
pub type Job<'a> = Box<dyn FnOnce() + Send + 'a>;

/// Runs batches of jobs.
pub trait Executor: Sync {
    /// How many jobs can usefully run at once. Pure code uses it to choose how finely to split.
    fn workers(&self) -> usize;
    /// Runs every job and returns once all have finished.
    fn run<'a>(&self, jobs: Vec<Job<'a>>);
}

/// Runs jobs one after another on the calling thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sequential;

impl Executor for Sequential {
    fn workers(&self) -> usize {
        1
    }

    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        for job in jobs {
            job();
        }
    }
}

/// Splits `data` into at most `parts` runs of whole rows (`row_len` elements each) and calls
/// `f(first_row, rows)` for each run as one job. The standard way to parallelise an operation
/// over output rows.
pub fn for_each_band<T: Send, E: Executor + ?Sized>(
    exec: &E,
    data: &mut [T],
    row_len: usize,
    parts: usize,
    f: &(dyn Fn(usize, &mut [T]) + Sync),
) {
    if row_len == 0 || data.is_empty() {
        return;
    }
    let rows = data.len() / row_len;
    let parts = parts.clamp(1, rows.max(1));
    let per = rows.div_ceil(parts);
    let jobs: Vec<Job<'_>> = data
        .chunks_mut(per * row_len)
        .enumerate()
        .map(|(i, chunk)| Box::new(move || f(i * per, chunk)) as Job<'_>)
        .collect();
    exec.run(jobs);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_once() {
        let mut data = alloc::vec![0u32; 7 * 3];
        for_each_band(&Sequential, &mut data, 3, 4, &|first, rows| {
            for (r, row) in rows.chunks_mut(3).enumerate() {
                for v in row {
                    *v += (first + r) as u32 + 1;
                }
            }
        });
        let expect: Vec<u32> = (0..7).flat_map(|r| [r + 1; 3]).collect();
        assert_eq!(data, expect);
    }
}
